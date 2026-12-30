// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

//! Deribit's BTC and ETH implied-volatility index, recorded as closed candles.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    Json,
    extract::{Query, State},
};
use deadpool_postgres::GenericClient;
use serde::Deserialize;
use serde_json::{Value, json};
use tradoor_codec::series::Series;

use crate::{
    api::{ApiError, ApiResult, AppState},
    archive::{self, DAY, DVOL, HOUR, MINUTE},
    liquidations::now_ms,
    open_interest::{self as oi, Http},
};

const COINS: [&str; 2] = ["BTC", "ETH"];
const MINUTE_HISTORY: i64 = 30 * DAY;
const HOURLY_HISTORY: i64 = 365 * DAY;

pub(crate) const TABLE: &str = "CREATE TABLE IF NOT EXISTS dvol_minute (
    coin text NOT NULL, time bigint NOT NULL, open float8 NOT NULL,
    high float8 NOT NULL, low float8 NOT NULL, close float8 NOT NULL,
    PRIMARY KEY (coin, time)
);
CREATE INDEX IF NOT EXISTS dvol_minute_time ON dvol_minute (time)";

pub const DAY_QUERY: &str = "SELECT coin, time, open, high, low, close FROM dvol_minute
    WHERE time >= $1 AND time < $2 ORDER BY coin, time";

type Candle = (i64, [f64; 4]);

pub fn parse_dvol(v: &Value) -> Vec<Candle> {
    let mut rows: Vec<_> = v
        .pointer("/result/data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let [t, o, h, l, c] = row.as_array()?.as_slice() else {
                return None;
            };
            let t = t.as_i64()?;
            let prices = [o.as_f64()?, h.as_f64()?, l.as_f64()?, c.as_f64()?];
            (t >= 0 && prices.iter().all(|p| p.is_finite() && *p > 0.0) && prices[1] >= prices[2])
                .then_some((t, prices))
        })
        .collect();
    rows.sort_unstable_by_key(|r| r.0);
    rows.dedup_by_key(|r| r.0);
    rows
}

async fn write_minutes(
    client: &impl GenericClient,
    coin: &str,
    rows: &[Candle],
    live: bool,
) -> anyhow::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut t = Vec::with_capacity(rows.len());
    let [mut o, mut h, mut l, mut c] = std::array::from_fn(|_| Vec::with_capacity(rows.len()));
    for (time, [open, high, low, close]) in rows {
        t.push(*time);
        for (col, value) in [
            (&mut o, open),
            (&mut h, high),
            (&mut l, low),
            (&mut c, close),
        ] {
            // Same precision as the archive.
            col.push((value * 100.0).round() / 100.0);
        }
    }
    let conflict = if live {
        "DO UPDATE SET open = EXCLUDED.open, high = EXCLUDED.high, low = EXCLUDED.low, close = EXCLUDED.close"
    } else {
        "DO NOTHING"
    };
    let sql = format!("INSERT INTO dvol_minute (coin, time, open, high, low, close)
        SELECT $1, * FROM UNNEST($2::bigint[], $3::float8[], $4::float8[], $5::float8[], $6::float8[])
        ON CONFLICT (coin, time) {conflict}");
    client.execute(&sql, &[&coin, &t, &o, &h, &l, &c]).await?;
    Ok(())
}

async fn fetch(
    http: &Http,
    coin: &str,
    step: i64,
    from: i64,
    to: i64,
) -> anyhow::Result<Vec<Candle>> {
    let url = format!(
        "{}/api/v2/public/get_volatility_index_data?currency={coin}&resolution={}&start_timestamp={from}&end_timestamp={}",
        oi::DERIBIT,
        step / 1000,
        to - 1
    );
    let body = http.get(&url).await.map_err(anyhow::Error::msg)?;
    anyhow::ensure!(
        body.pointer("/result/data").is_some_and(Value::is_array),
        "Deribit DVOL response has no data array"
    );
    // History pages contain at most 720 minute candles, below Deribit's 1000-row cap.
    anyhow::ensure!(
        body.pointer("/result/continuation")
            .is_none_or(Value::is_null),
        "Deribit truncated a DVOL page"
    );
    let mut rows = parse_dvol(&body);
    rows.retain(|&(t, _)| t >= from && t < to && t % step == 0);
    Ok(rows)
}

pub fn start(
    pool: deadpool_postgres::Pool,
    archive: Arc<archive::Archive>,
    doh: &Arc<crate::dns::Doh>,
) -> anyhow::Result<()> {
    let http = Arc::new(Http::new(doh)?);
    let history = Arc::new(Http::history(doh)?);
    let started = floor(now_ms(), MINUTE);
    let closed_at_start = archive.closed(&DVOL);
    for coin in COINS {
        tokio::spawn(poll(pool.clone(), http.clone(), history.clone(), archive.clone(), coin, started));
        let (pool, history, archive) = (pool.clone(), history.clone(), archive.clone());
        tokio::spawn(async move {
            archive::maintain_history(&archive, &DVOL, coin, || {
                backfill(&pool, &history, &archive, coin, started, closed_at_start)
            })
            .await;
        });
    }
    Ok(())
}

async fn poll(
    pool: deadpool_postgres::Pool,
    http: Arc<Http>,
    history: Arc<Http>,
    archive: Arc<archive::Archive>,
    coin: &'static str,
    mut recorded_until: i64,
) {
    loop {
        next_minute().await;
        let to = floor(now_ms(), MINUTE);
        let from = (recorded_until - 2 * MINUTE).max(to - MINUTE_HISTORY);
        let result = async {
            if from >= to - 3 * MINUTE {
                let rows = fetch(&http, coin, MINUTE, from, to).await?;
                write_minutes(&pool.get().await?, coin, &rows, true).await
            } else {
                let _lane = archive::HISTORY_LANE.lock().await;
                archive
                    .repair_history(&DVOL, async {
                        let open_day = archive.closed(&DVOL).unwrap_or(0);
                        fill_minutes(&pool, &history, &archive, coin, from, to, open_day).await
                    })
                    .await
            }
        }
        .await;
        match result {
            Ok(()) => recorded_until = to,
            Err(error) => tracing::warn!(coin, %error, "recording Deribit DVOL"),
        }
    }
}

pub(crate) fn floor(time: i64, step: i64) -> i64 {
    time - time.rem_euclid(step)
}

pub(crate) async fn next_minute() {
    let wait = MINUTE - now_ms().rem_euclid(MINUTE) + 5_000;
    tokio::time::sleep(Duration::from_millis(wait as u64)).await;
}

async fn backfill(
    pool: &deadpool_postgres::Pool,
    http: &Http,
    archive: &archive::Archive,
    coin: &str,
    started: i64,
    closed_at_start: Option<i64>,
) -> anyhow::Result<()> {
    let today = floor(started, DAY);
    let first_minute = today - MINUTE_HISTORY;
    let open_day = if let Some(closed) = archive.closed(&DVOL) {
        closed
    } else {
        let first: Option<i64> = pool.get().await?
            .query_one("SELECT MIN(time) FROM dvol_minute", &[]).await?.get(0);
        floor(first.unwrap_or(started), DAY)
    };
    let min_filled = archive.filled(&DVOL, coin, MINUTE);
    // Retry the days that were open at startup even if some have since closed.
    let from = if min_filled {
        closed_at_start.unwrap_or(first_minute).max(first_minute)
    } else {
        first_minute
    };
    fill_minutes(pool, http, archive, coin, from, started, open_day).await?;
    if !min_filled {
        archive.mark_filled(&DVOL, coin, MINUTE)?;
    }
    if !archive.filled(&DVOL, coin, HOUR) {
        // Disjoint, day-aligned ranges keep hourly history from replacing a minute rollup.
        for from in (today - HOURLY_HISTORY..first_minute).step_by((14 * DAY) as usize) {
            let to = (from + 14 * DAY).min(first_minute);
            file(archive, coin, HOUR, history_page(http, coin, HOUR, from, to).await?)?;
        }
        archive.mark_filled(&DVOL, coin, HOUR)?;
    }
    Ok(())
}

async fn fill_minutes(
    pool: &deadpool_postgres::Pool,
    http: &Http,
    archive: &archive::Archive,
    coin: &str,
    from: i64,
    to: i64,
    open_day: i64,
) -> anyhow::Result<()> {
    for day in (floor(from, DAY)..to).step_by(DAY as usize) {
        let end = (day + DAY).min(to);
        let mut rows = Vec::new();
        for start in (day.max(from)..end).step_by((12 * HOUR) as usize) {
            rows.extend(history_page(http, coin, MINUTE, start, (start + 12 * HOUR).min(end)).await?);
        }
        if day < open_day {
            file(archive, coin, MINUTE, rows)?;
        } else {
            write_minutes(&pool.get().await?, coin, &rows, false).await?;
        }
    }
    Ok(())
}

async fn history_page(
    http: &Http,
    coin: &str,
    step: i64,
    from: i64,
    to: i64,
) -> anyhow::Result<Vec<Candle>> {
    for attempt in 1..=archive::CATCH_UP_ROUNDS {
        tokio::time::sleep(Duration::from_millis(250)).await;
        match fetch(http, coin, step, from, to).await {
            Ok(rows) => return Ok(rows),
            Err(error) if attempt == archive::CATCH_UP_ROUNDS => return Err(error),
            Err(_) => tokio::time::sleep(Duration::from_secs(5)).await,
        }
    }
    unreachable!()
}

fn file(
    archive: &archive::Archive,
    coin: &str,
    step: i64,
    rows: Vec<Candle>,
) -> anyhow::Result<()> {
    let mut series = Series::empty(step, DVOL.scales);
    for (t, ohlc) in rows {
        series.push(t, &ohlc);
    }
    archive.add(&DVOL, coin, step, &series)
}

#[derive(Deserialize)]
pub struct Params {
    pub coin: String,
    pub step: i64,
    pub from: i64,
    pub to: Option<i64>,
}

impl Params {
    pub(crate) fn range(&self, now: i64) -> ApiResult<(i64, i64)> {
        if !oi::STEPS.contains(&self.step) || self.from < 0 {
            return Err(ApiError::bad_request(
                "from must be non-negative and step one of 60000, 300000, 900000, 1800000, 3600000 or 86400000 ms",
            ));
        }
        let from = floor(self.from, self.step);
        let to = self.to.unwrap_or(now).min(now);
        if to <= from || to - from > oi::MAX_BUCKETS * self.step {
            return Err(ApiError::bad_request(format!(
                "from..to must span 1 to {} steps",
                oi::MAX_BUCKETS
            )));
        }
        Ok((from, to))
    }
}

type Key = (String, i64, i64, Option<i64>);
type Cached = (Key, Instant, Value);
pub(crate) struct HistoryCache(Mutex<VecDeque<Cached>>);

impl HistoryCache {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(VecDeque::new()))
    }

    pub(crate) fn get(&self, key: &Key) -> Option<Value> {
        self.0
            .lock()
            .ok()?
            .iter()
            .find(|(k, time, _)| k == key && time.elapsed() < Duration::from_secs(15))
            .map(|(_, _, v)| v.clone())
    }

    pub(crate) fn put(&self, key: Key, answer: Value) -> Json<Value> {
        if let Ok(mut cache) = self.0.lock() {
            cache.retain(|(k, time, _)| k != &key && time.elapsed() < Duration::from_secs(15));
            if cache.len() >= 4 {
                cache.pop_front();
            }
            cache.push_back((key, Instant::now(), answer.clone()));
        }
        Json(answer)
    }
}

static ANSWERS: HistoryCache = HistoryCache::new();
pub(crate) static HISTORY_READS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

/// GET /api/dvol. Read the DB before checking the marker: archive files are
/// written before a day is marked closed, and closed rows are deleted last.
pub async fn candles(
    State(state): State<AppState>,
    Query(p): Query<Params>,
) -> ApiResult<Json<Value>> {
    if !COINS.contains(&p.coin.as_str()) {
        return Err(ApiError::not_found("DVOL is kept for BTC and ETH"));
    }
    let (from, to) = p.range(now_ms())?;
    let key = (p.coin.clone(), p.step, from, p.to);
    let to = floor(to, MINUTE);
    if let Some(answer) = ANSWERS.get(&key) {
        return Ok(Json(answer));
    }
    let _read = HISTORY_READS
        .acquire()
        .await
        .expect("history semaphore stays open");
    if let Some(answer) = ANSWERS.get(&key) {
        return Ok(Json(answer));
    }
    let backfill = state.archive.history_revision(&DVOL);
    let rows = state
        .pool
        .get()
        .await?
        .query(
            "SELECT time, open, high, low, close FROM dvol_minute
        WHERE coin = $1 AND time >= $2 AND time < $3 ORDER BY time",
            &[&p.coin, &from, &to],
        )
        .await?;
    let values = tokio::task::spawn_blocking(move || {
        let closed = state.archive.closed(&DVOL).unwrap_or(i64::MAX);
        // Before the first marker, earlier backfill files and today's DB rows
        // have disjoint days. Once there is a marker, prefer the closed files.
        let archived_to = to.min(closed);
        let mut values = state
            .archive
            .read_buckets(&DVOL, &p.coin, p.step, from, archived_to);
        let mut live = Series::empty(MINUTE, DVOL.scales);
        for r in rows {
            let time = r.get(0);
            if closed == i64::MAX || time >= closed {
                live.push(time, &[r.get(1), r.get(2), r.get(3), r.get(4)]);
            }
        }
        let live = archive::fold(&live, p.step, DVOL.fold);
        // If a backfill file precedes today's first DB candle within the same
        // bucket, preserve both pieces of the candle.
        for i in 0..live.len() {
            values.push(live.time[i], &live.row(i));
        }
        archive::fold(&values, p.step, DVOL.fold)
    })
    .await
    .map_err(anyhow::Error::from)?;
    Ok(ANSWERS.put(
        key,
        json!({
            "time": values.time, "open": values.cols[0], "high": values.cols[1],
            "low": values.cols[2], "close": values.cols[3],
            "backfill": backfill,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_deribit_volatility_index_rows() {
        let payload = serde_json::from_str(include_str!(
            "../../../.claude/docs/market-boards/fixtures/deribit-dvol-btc.json"
        ))
        .unwrap();
        let rows = parse_dvol(&payload);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0], (1798453800000, [64.75, 64.77, 64.75, 64.77]));
        assert_eq!(rows[4], (1798454040000, [64.8, 64.81, 64.8, 64.81]));
    }

    #[test]
    fn archive_rollups_preserve_ohlc_in_full_and_partial_buckets() {
        let dir = std::env::temp_dir().join(format!("tradoor-dvol-{}", std::process::id()));
        let archive = archive::Archive::new(&dir);
        let mut rows = Series::empty(MINUTE, DVOL.scales);
        rows.push(DAY + MINUTE, &[51.0, 57.0, 50.0, 55.0]);
        rows.push(DAY + 2 * MINUTE, &[55.0, 56.0, 51.0, 54.0]);
        rows.push(DAY + HOUR + MINUTE, &[54.0, 58.0, 49.0, 57.0]);
        rows.push(DAY + HOUR + 2 * MINUTE, &[57.0, 59.0, 48.0, 58.0]);
        archive.close_day(&DVOL, "BTC", DAY, &rows).unwrap();
        file(&archive, "BTC", MINUTE, vec![(DAY + MINUTE, [40.0; 4])]).unwrap();
        let day = archive.read_buckets(&DVOL, "BTC", DAY, DAY, 2 * DAY);
        assert_eq!(day.row(0), [51.0, 59.0, 48.0, 58.0]);
        let partial = archive.read_buckets(&DVOL, "BTC", DAY, DAY, DAY + HOUR + 2 * MINUTE);
        assert_eq!(partial.row(0), [51.0, 58.0, 49.0, 57.0]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn archive_rollups_include_recovered_dvol_minutes() {
        let dir = std::env::temp_dir().join(format!("tradoor-dvol-recovered-{}", std::process::id()));
        let archive = archive::Archive::new(&dir);
        let mut recorded = Series::empty(MINUTE, DVOL.scales);
        recorded.push(DAY + MINUTE, &[51.0; 4]);
        recorded.push(DAY + 2 * MINUTE, &[52.0; 4]);
        archive.close_day(&DVOL, "BTC", DAY, &recorded).unwrap();
        file(&archive, "BTC", MINUTE, vec![(DAY + 2 * MINUTE, [40.0; 4]), (DAY + 3 * MINUTE, [80.0; 4])]).unwrap();
        let daily = archive.read_buckets(&DVOL, "BTC", DAY, DAY, 2 * DAY);
        let hourly = archive.read_buckets(&DVOL, "BTC", HOUR, DAY, DAY + HOUR);
        let minutes = archive.read_buckets(&DVOL, "BTC", MINUTE, DAY, DAY + HOUR);
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(minutes.cols[3], [51.0, 52.0, 80.0]);
        assert_eq!(daily.row(0), [51.0, 80.0, 51.0, 80.0]);
        assert_eq!(hourly.row(0), daily.row(0));
    }

    #[test]
    fn request_range_rejects_overflow_and_partial_extra_buckets() {
        let mut p = Params {
            coin: "BTC".into(),
            step: MINUTE,
            from: i64::MIN,
            to: Some(i64::MAX),
        };
        assert!(p.range(i64::MAX).is_err());
        p.from = 0;
        p.to = Some(MINUTE * oi::MAX_BUCKETS + 1);
        assert!(p.range(i64::MAX).is_err());
        assert!(p.range(MINUTE * oi::MAX_BUCKETS).is_ok());
    }

    #[tokio::test]
    #[ignore = "needs a Postgres at DATABASE_URL"]
    async fn backfill_never_overwrites_recorded_minutes() {
        let url = std::env::var("DATABASE_URL").unwrap();
        let pool = deadpool_postgres::Config {
            url: Some(url),
            ..Default::default()
        }
        .create_pool(
            Some(deadpool_postgres::Runtime::Tokio1),
            tokio_postgres::NoTls,
        )
        .unwrap();
        let mut client = pool.get().await.unwrap();
        client.batch_execute(TABLE).await.unwrap();
        let tx = client.transaction().await.unwrap();
        write_minutes(&tx, "ZZDVOL", &[(60_000, [55.0; 4])], true)
            .await
            .unwrap();
        write_minutes(
            &tx,
            "ZZDVOL",
            &[(60_000, [45.0; 4]), (120_000, [42.0; 4])],
            false,
        )
        .await
        .unwrap();
        let rows = tx
            .query(
                "SELECT close FROM dvol_minute WHERE coin = 'ZZDVOL' ORDER BY time",
                &[],
            )
            .await
            .unwrap();
        assert_eq!(
            rows.iter().map(|r| r.get::<_, f64>(0)).collect::<Vec<_>>(),
            [55.0, 42.0]
        );
        tx.rollback().await.unwrap();
    }
}
