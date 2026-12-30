// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

//! USD taker buys and sells from Flow's closed minutes, with one column per
//! market and side. Missing markets remain NaN. The recorder imports every
//! market in the CVD set that Flow actually recorded, including BTC and ETH.
//! A committed watermark gates archiving and lets an interrupted import resume
//! even after the rolling overlap has passed.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::{TryStreamExt, pin_mut};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use crate::api::{ApiError, ApiResult, AppState};
use crate::archive::{self, HOUR, MINUTE};
use crate::liquidations::now_ms;
use crate::open_interest::{self as oi, Coin};

struct Market {
    id: &'static str,
    venue: &'static str,
    quote: &'static str,
}

// Stored column order. Additions go at the end.
const MARKETS: [Market; 9] = [
    Market {
        id: "binance-usdt",
        venue: "binance-perp",
        quote: "USDT",
    },
    Market {
        id: "bybit-usdt",
        venue: "bybit-perp",
        quote: "USDT",
    },
    Market {
        id: "okx-usdt",
        venue: "okx-perp",
        quote: "USDT",
    },
    Market {
        id: "deribit-usd",
        venue: "deribit-perp",
        quote: "USD",
    },
    Market {
        id: "hyperliquid-usd",
        venue: "hyperliquid-perp",
        quote: "USD",
    },
    Market {
        id: "binance-spot",
        venue: "binance-spot",
        quote: "USDT",
    },
    Market {
        id: "coinbase-spot",
        venue: "coinbase-spot",
        quote: "USD",
    },
    Market {
        id: "bybit-spot",
        venue: "bybit-spot",
        quote: "USDT",
    },
    Market {
        id: "okx-spot",
        venue: "okx-spot",
        quote: "USDT",
    },
];

const N: usize = MARKETS.len();
pub(crate) const WIDTH: usize = 2 * N;
pub(crate) const SCALES: [u8; WIDTH] = [tradoor_codec::series::LOSSLESS; WIDTH];
pub(crate) type Row = [f64; WIDTH];

fn valid_coin(coin: &str) -> bool {
    !coin.is_empty()
        && coin.len() <= 20
        && coin
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

fn flow_market(market: &str) -> Option<(usize, &str)> {
    let (venue, symbol) = market.split_once(':')?;
    let (col, market) = MARKETS
        .iter()
        .enumerate()
        .find(|(_, market)| market.venue == venue)?;
    let coin = symbol
        .strip_suffix(market.quote)
        .filter(|coin| valid_coin(coin))?;
    Some((col, coin))
}

fn flow_coins(coin: &str) -> impl Iterator<Item = &str> {
    // Flow accepts an explicit ticker such as 1000PEPE, and may also follow
    // that market for PEPE if the usual spelling is unavailable there.
    let bare = coin
        .strip_prefix("1000")
        .filter(|bare| valid_coin(bare) && !bare.starts_with("1000"));
    std::iter::once(coin).chain(bare)
}

fn add_market(row: &mut Row, col: usize, buy: f64, sell: f64) {
    let add = |old: f64, value| if old.is_nan() { value } else { old + value };
    row[col] = add(row[col], buy);
    row[col + N] = add(row[col + N], sell);
}

fn markets(venues: &str) -> ApiResult<Vec<usize>> {
    let mut cols = Vec::new();
    for id in venues.split(',').filter(|s| !s.is_empty()) {
        cols.push(
            MARKETS
                .iter()
                .position(|m| m.id == id)
                .ok_or_else(|| ApiError::bad_request(format!("unknown market: {id}")))?,
        );
    }
    cols.sort_unstable();
    cols.dedup();
    if cols.is_empty() {
        return Err(ApiError::bad_request("venues names at least one market"));
    }
    Ok(cols)
}

pub(crate) fn stored_row(buy: Vec<f64>, sell: Vec<f64>) -> Option<Row> {
    if buy.len() != N || sell.len() != N {
        return None;
    }
    let mut row = [f64::NAN; WIDTH];
    row[..N].copy_from_slice(&buy);
    row[N..].copy_from_slice(&sell);
    Some(row)
}

// The fork's tables are created by archive::create_fork_tables before serving.
pub(crate) const TABLE: &str = "CREATE TABLE IF NOT EXISTS cvd_minute (
    coin TEXT NOT NULL CHECK (coin ~ '^[A-Z0-9]{1,20}$'),
    time BIGINT NOT NULL,
    buy_usd DOUBLE PRECISION[] NOT NULL,
    sell_usd DOUBLE PRECISION[] NOT NULL,
    PRIMARY KEY (coin, time)
);
CREATE INDEX IF NOT EXISTS cvd_minute_time_idx ON cvd_minute (time);
CREATE TABLE IF NOT EXISTS cvd_import (
    singleton BOOLEAN PRIMARY KEY CHECK (singleton),
    imported_until BIGINT NOT NULL
);";

const UPSERT: &str = "INSERT INTO cvd_minute (coin, time, buy_usd, sell_usd)
     SELECT $1, t.time, ($3::float8[])[((t.i - 1) * $5 + 1):(t.i * $5)], ($4::float8[])[((t.i - 1) * $5 + 1):(t.i * $5)]
     FROM UNNEST($2::bigint[]) WITH ORDINALITY AS t(time, i)
     ON CONFLICT (coin, time) DO UPDATE SET buy_usd = EXCLUDED.buy_usd, sell_usd = EXCLUDED.sell_usd
     WHERE (cvd_minute.buy_usd, cvd_minute.sell_usd) IS DISTINCT FROM (EXCLUDED.buy_usd, EXCLUDED.sell_usd)";

pub(crate) const DAY_QUERY: &str = "SELECT coin, time, buy_usd, sell_usd
    FROM cvd_minute WHERE time >= $1 AND time < $2 ORDER BY coin, time";

/// Flow flushes every ten seconds. Re-read the last few closed minutes to
/// include late trades, and give the last minute time to flush once.
pub(crate) const REPLAY_MS: i64 = 3 * MINUTE;
const SETTLE: Duration = Duration::from_secs(15);
const HISTORY_READS: usize = 2;
const HISTORY_ADMITTED: usize = HISTORY_READS + 4;
const HISTORY_WAIT: Duration = Duration::from_secs(5);

pub struct Recorder {
    pool: deadpool_postgres::Pool,
    archive: Arc<archive::Archive>,
    reads: Arc<Semaphore>,
    admitted: Semaphore,
    cache: Mutex<Cache>,
}

impl Recorder {
    fn new(pool: deadpool_postgres::Pool, archive: Arc<archive::Archive>) -> Self {
        Self {
            pool,
            archive,
            reads: Arc::new(Semaphore::new(HISTORY_READS)),
            admitted: Semaphore::new(HISTORY_ADMITTED),
            cache: Mutex::default(),
        }
    }

    pub fn start(pool: deadpool_postgres::Pool, archive: Arc<archive::Archive>) -> Arc<Self> {
        let holding = archive.hold_while(&[&archive::CVD]);
        let recorder = Arc::new(Self::new(pool, archive));
        tokio::spawn(recorder.clone().run(holding));
        recorder
    }

    async fn run(self: Arc<Self>, holding: archive::Holding<'_>) {
        let mut holding = Some(holding);
        loop {
            let time = now_ms() - SETTLE.as_millis() as i64;
            let until = time - time.rem_euclid(MINUTE);
            match self.catch_up(until).await {
                Ok(()) => drop(holding.take()),
                Err(error) => tracing::warn!(%error, "importing closed Flow minutes into CVD"),
            }
            let time = now_ms() - SETTLE.as_millis() as i64;
            tokio::time::sleep(Duration::from_millis(
                (MINUTE - time.rem_euclid(MINUTE)) as u64,
            ))
            .await;
        }
    }

    async fn catch_up(&self, until: i64) -> anyhow::Result<()> {
        let mut client = self.pool.get().await?;
        let imported = imported_until(&client).await?;
        if imported.is_some_and(|last| last >= until) {
            return Ok(());
        }
        let oldest: Option<i64> = client
            .query_one("SELECT MIN(minute) FROM flow_minute", &[])
            .await?
            .get(0);
        let closed = self.archive.cvd_closed().await?.unwrap_or(0);
        let oldest = oldest.unwrap_or(until).max(closed);
        let mut from = imported
            .map_or(oldest, |last| (last - REPLAY_MS).max(oldest))
            .min(until);
        loop {
            // Commit the rows and the watermark together. A long catch-up
            // can fail between hours without starting the entire import over.
            let end = (from + HOUR).min(until);
            let tx = client.transaction().await?;
            let venues: Vec<_> = MARKETS.iter().map(|m| m.venue).collect();
            let flow = tx
                .query(
                    "SELECT minute, market, buy_usd, sell_usd FROM flow_minute
                 WHERE minute >= $1 AND minute < $2 AND split_part(market, ':', 1) = ANY($3)
                 ORDER BY minute, market",
                    &[&from, &end, &venues],
                )
                .await?;
            let mut by_coin: HashMap<String, Vec<(i64, Row)>> = HashMap::new();
            for trade in &flow {
                let Some((col, coin)) = flow_market(trade.get(1)) else {
                    continue;
                };
                let (time, buy, sell) = (trade.get(0), trade.get(2), trade.get(3));
                for coin in flow_coins(coin) {
                    let rows = by_coin.entry(coin.to_owned()).or_default();
                    if rows.last().is_none_or(|(t, _)| *t != time) {
                        rows.push((time, [f64::NAN; WIDTH]));
                    }
                    add_market(
                        &mut rows.last_mut().expect("minute just inserted").1,
                        col,
                        buy,
                        sell,
                    );
                }
            }
            for (coin, rows) in by_coin {
                write_rows(&*tx, &coin, &rows).await?;
            }
            tx.execute(
                "INSERT INTO cvd_import (singleton, imported_until) VALUES (true, $1)
                 ON CONFLICT (singleton) DO UPDATE SET imported_until = GREATEST(cvd_import.imported_until, EXCLUDED.imported_until)",
                &[&end],
            ).await?;
            tx.commit().await?;
            if end == until {
                return Ok(());
            }
            from = end;
        }
    }
}

pub(crate) async fn imported_until(client: &tokio_postgres::Client) -> anyhow::Result<Option<i64>> {
    Ok(client
        .query_opt("SELECT imported_until FROM cvd_import WHERE singleton", &[])
        .await?
        .map(|row| row.get(0)))
}

async fn write_rows(
    client: &impl tokio_postgres::GenericClient,
    coin: &str,
    rows: &[(i64, Row)],
) -> anyhow::Result<()> {
    for chunk in rows.chunks(1_000) {
        let times: Vec<i64> = chunk.iter().map(|r| r.0).collect();
        let buys: Vec<f64> = chunk
            .iter()
            .flat_map(|r| r.1[..N].iter().copied())
            .collect();
        let sells: Vec<f64> = chunk
            .iter()
            .flat_map(|r| r.1[N..].iter().copied())
            .collect();
        client
            .execute(UPSERT, &[&coin, &times, &buys, &sells, &(N as i64)])
            .await?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct Params {
    coin: String,
    step: i64,
    from: i64,
    to: Option<i64>,
    venues: String,
}

struct Window {
    from: i64,
    to: i64,
    step: i64,
}

impl Window {
    fn new(from: i64, to: i64, step: i64) -> ApiResult<Self> {
        if !oi::STEPS.contains(&step) {
            return Err(ApiError::bad_request(
                "step is one of 60000, 300000, 900000, 1800000, 3600000 or 86400000 ms",
            ));
        }
        let range_error =
            || ApiError::bad_request(format!("from..to must span 1 to {} steps", oi::MAX_BUCKETS));
        let from = from
            .checked_sub(from.rem_euclid(step))
            .ok_or_else(range_error)?;
        let span = to
            .checked_sub(from)
            .filter(|&len| len > 0)
            .ok_or_else(range_error)?;
        // A nonempty partial bucket also counts toward the limit.
        if (span - 1) / step >= oi::MAX_BUCKETS {
            return Err(range_error());
        }
        Ok(Self { from, to, step })
    }
}

/// Each bar reports the least coverage among minutes with any selected
/// market. A minute with none of the selected markets contributes no bar.
#[derive(Debug, Default, Serialize)]
struct Buckets {
    time: Vec<i64>,
    buy: Vec<f64>,
    sell: Vec<f64>,
    venues: Vec<u8>,
}

impl Buckets {
    fn minute(&mut self, time: i64, step: i64, cols: &[usize], value: impl Fn(usize) -> f64) {
        let (mut buy, mut sell, mut venues) = (0.0, 0.0, 0);
        for &col in cols {
            let (b, s) = (value(col), value(col + N));
            if b.is_finite() && s.is_finite() {
                buy += b;
                sell += s;
                venues += 1;
            }
        }
        if venues == 0 {
            return;
        }
        let at = time - time.rem_euclid(step);
        if self.time.last() == Some(&at) {
            *self.buy.last_mut().unwrap() += buy;
            *self.sell.last_mut().unwrap() += sell;
            let coverage = self.venues.last_mut().unwrap();
            *coverage = (*coverage).min(venues);
        } else {
            self.time.push(at);
            self.buy.push(buy);
            self.sell.push(sell);
            self.venues.push(venues);
        }
    }

    fn append(&mut self, mut other: Self) {
        self.time.append(&mut other.time);
        self.buy.append(&mut other.buy);
        self.sell.append(&mut other.sell);
        self.venues.append(&mut other.venues);
    }
}

#[derive(Serialize)]
struct Answer {
    coin: String,
    step: i64,
    since: Option<i64>,
    backfill: i64,
    delta: Vec<f64>,
    #[serde(flatten)]
    buckets: Buckets,
}

/// `GET /api/cvd?coin=BTC&step=900000&from=…&venues=binance-spot,coinbase-spot`.
/// The start is rounded down to a bucket. The end is an exclusive minute
/// timestamp cutoff, including any earlier minutes in its final bucket.
pub async fn candles(
    State(state): State<AppState>,
    Query(p): Query<Params>,
) -> ApiResult<Response> {
    let recorder = state
        .cvd
        .as_ref()
        .ok_or_else(|| ApiError::not_found("cvd is not being kept on this server"))?;
    answer(recorder, &state.pool, p).await
}

async fn answer(
    recorder: &Recorder,
    pool: &deadpool_postgres::Pool,
    p: Params,
) -> ApiResult<Response> {
    let coin = Coin::parse(&p.coin)
        .ok_or_else(|| {
            ApiError::bad_request("a coin is capital letters and digits, like BTC or 1000PEPE")
        })?
        .name;
    let window = Window::new(p.from, p.to.unwrap_or_else(now_ms), p.step)?;
    let cols = markets(&p.venues)?;
    let key = p.to.is_none().then(|| CacheKey {
        coin: coin.clone(),
        step: p.step,
        from: window.from,
        venues: cols.iter().fold(0, |mask, &i| mask | (1 << i)),
    });
    let json_response =
        |bytes: Bytes| ([(header::CONTENT_TYPE, "application/json")], bytes).into_response();
    let cached = || {
        key.as_ref()
            .and_then(|key| recorder.cache.lock().ok()?.get(key))
    };
    if let Some(bytes) = cached() {
        return Ok(json_response(bytes));
    }

    // Let a small burst of pane requests wait for a read slot. Cache hits
    // bypass the queue, including other requests for a just-completed read.
    let busy = || {
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "CVD history is busy".into(),
        )
    };
    let _admitted = recorder.admitted.try_acquire().map_err(|_| busy())?;
    let permit = tokio::time::timeout(HISTORY_WAIT, recorder.reads.clone().acquire_owned())
        .await
        .map_err(|_| busy())?
        .map_err(|_| busy())?;
    if let Some(bytes) = cached() {
        return Ok(json_response(bytes));
    }

    // One permit covers the DB stream, blocking file work and encoding. The
    // blocking task owns it even if its HTTP client disconnects.
    let backfill = recorder.archive.history_revision(&archive::CVD);
    let (closed, first, live) =
        read_open_minutes(&recorder.archive, pool, &coin, &window, &cols).await?;
    let archive = recorder.archive.clone();
    let (bytes, _permit) = tokio::task::spawn_blocking(move || {
        let mut buckets = Buckets::default();
        let archived_first = closed
            .map(|closed| {
                archive.visit_cvd_minutes(&coin, window.from, window.to, closed, |series, range| {
                    for row in range {
                        buckets.minute(series.time[row], window.step, &cols, |col| {
                            series.cols[col][row]
                        });
                    }
                })
            })
            .transpose()
            .map_err(ApiError::from)?
            .flatten();
        let since = first.into_iter().chain(archived_first).min();
        if since.is_none() && coin != "BTC" && coin != "ETH" {
            return Err(ApiError::not_found(format!(
                "no CVD has been recorded for {coin}"
            )));
        }
        // The archive cutoff is UTC midnight, a boundary for every supported step.
        buckets.append(live);
        let delta = buckets
            .buy
            .iter()
            .zip(&buckets.sell)
            .map(|(buy, sell)| buy - sell)
            .collect();
        let bytes = serde_json::to_vec(&Answer {
            coin,
            step: window.step,
            since,
            backfill,
            delta,
            buckets,
        })
        .map_err(anyhow::Error::from)?;
        Ok::<_, ApiError>((Bytes::from(bytes), permit))
    })
    .await
    .map_err(anyhow::Error::from)??;
    if let Some(key) = key
        && let Ok(mut cache) = recorder.cache.lock()
    {
        cache.keep(key, bytes.clone());
    }
    Ok(json_response(bytes))
}

async fn read_open_minutes(
    archive: &archive::Archive,
    pool: &deadpool_postgres::Pool,
    coin: &str,
    window: &Window,
    cols: &[usize],
) -> ApiResult<(Option<i64>, Option<i64>, Buckets)> {
    let mut client = pool.get().await?;
    let tx = client
        .build_transaction()
        .isolation_level(tokio_postgres::IsolationLevel::RepeatableRead)
        .read_only(true)
        .start()
        .await?;
    let publication = archive.cvd_publication.read().await;
    let closed = archive.cvd_closed().await?;
    let from = window.from.max(closed.unwrap_or(0));
    let first = tx
        .query_one(
            "SELECT MIN(time) FROM cvd_minute WHERE coin = $1 AND time >= $2",
            &[&coin, &closed.unwrap_or(0)],
        )
        .await?
        .get(0);
    // The first SELECT fixed the transaction's view. Publication, and then
    // deletion, can proceed while this reader streams from the old snapshot.
    drop(publication);
    let mut buckets = Buckets::default();
    if from < window.to {
        let args: [&(dyn tokio_postgres::types::ToSql + Sync); 3] = [&coin, &from, &window.to];
        let rows = tx.query_raw(
            "SELECT time, buy_usd, sell_usd FROM cvd_minute WHERE coin = $1 AND time >= $2 AND time < $3 ORDER BY time",
            args,
        ).await?;
        pin_mut!(rows);
        while let Some(row) = rows.try_next().await? {
            if let Some(values) = stored_row(row.get(1), row.get(2)) {
                buckets.minute(row.get(0), window.step, cols, |col| values[col]);
            }
        }
    }
    tx.commit().await?;
    Ok((closed, first, buckets))
}

const ANSWER_FOR: Duration = Duration::from_secs(15);
const CACHE_BYTES: usize = 4 * 1024 * 1024;
const CACHE_ENTRIES: usize = 32;

#[derive(PartialEq, Eq)]
struct CacheKey {
    coin: String,
    step: i64,
    from: i64,
    venues: u16,
}

#[derive(Default)]
struct Cache(VecDeque<(CacheKey, Instant, Bytes)>);

impl Cache {
    fn get(&self, key: &CacheKey) -> Option<Bytes> {
        let (_, _, bytes) = self
            .0
            .iter()
            .find(|(k, at, _)| k == key && at.elapsed() < ANSWER_FOR)?;
        Some(bytes.clone())
    }

    fn keep(&mut self, key: CacheKey, bytes: Bytes) {
        if bytes.len() > CACHE_BYTES {
            return;
        }
        self.0
            .retain(|(k, at, _)| *k != key && at.elapsed() < ANSWER_FOR);
        let mut size = self
            .0
            .iter()
            .map(|(_, _, bytes)| bytes.len())
            .sum::<usize>()
            + bytes.len();
        while size > CACHE_BYTES || self.0.len() >= CACHE_ENTRIES {
            if let Some((_, _, dropped)) = self.0.pop_front() {
                size -= dropped.len();
            }
        }
        self.0.push_back((key, Instant::now(), bytes));
    }
}

#[cfg(test)]
mod regression;
