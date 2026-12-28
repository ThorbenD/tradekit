//! Cumulative volume delta, spot and perpetual apart: what the takers bought
//! less what they sold, a minute at a time, on Velo's five linear perpetuals
//! and its four spot markets.
//!
//! The trades are already counted: flow.rs keeps each market's minute of taker
//! buys and sells in `flow_minute`, for two days. Here, just after each minute
//! closes, the last few minutes are read back from there and kept as one row
//! per coin and minute, every market's buys and sells in `MARKETS` order, NaN
//! where a market had no minute (not streamed, or not one trade). The rows are
//! the flow minutes as they are, so the pane and the Flow panel never disagree.
//! At a start the two days flow.rs still has are read in, so a restart leaves no
//! hole it could have filled. Closed days go to the metric files (archive.rs);
//! the table holds the open ones. Before the first minute kept there is no
//! history to be had: trades are not to be asked for again.
//!
//! The table is the fork's own and is made here, not in `migrations/`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::api::{ApiError, ApiResult, AppState};
use crate::archive::{self, DAY, MINUTE};
use crate::liquidations::now_ms;
use crate::open_interest::{self as oi, Coin};

/// One market: its id (as open interest names the perpetuals), and where flow.rs
/// records it, `venue:` before the coin and the quote after.
pub struct Market {
    pub id: &'static str,
    venue: &'static str,
    quote: &'static str,
}

/// In the order of the stored columns: never reordered, only added to at the end.
pub const MARKETS: [Market; 9] = [
    Market { id: "binance-usdt", venue: "binance-perp", quote: "USDT" },
    Market { id: "bybit-usdt", venue: "bybit-perp", quote: "USDT" },
    Market { id: "okx-usdt", venue: "okx-perp", quote: "USDT" },
    Market { id: "deribit-usd", venue: "deribit-perp", quote: "USD" },
    Market { id: "hyperliquid-usd", venue: "hyperliquid-perp", quote: "USD" },
    Market { id: "binance-spot", venue: "binance-spot", quote: "USDT" },
    Market { id: "coinbase-spot", venue: "coinbase-spot", quote: "USD" },
    Market { id: "bybit-spot", venue: "bybit-spot", quote: "USDT" },
    Market { id: "okx-spot", venue: "okx-spot", quote: "USDT" },
];

const N: usize = MARKETS.len();
/// Columns kept per minute: each market's dollars bought, then each one's dollars sold.
pub const WIDTH: usize = 2 * N;
/// Whole dollars.
pub const SCALES: [u8; WIDTH] = [0; WIDTH];

/// A minute's buys then sells per market, NaN where the market had no minute.
pub type Row = [f64; WIDTH];

/// The column of a flow market for `coin`: `binance-perp:BTCUSDT` is the first,
/// as is a venue's thousand of a small coin (`1000PEPEUSDT`), which is the same dollars.
pub fn column(market: &str, coin: &str) -> Option<usize> {
    let (venue, symbol) = market.split_once(':')?;
    let bare = symbol.strip_prefix("1000").filter(|s| s.starts_with(coin) && !coin.starts_with("1000")).unwrap_or(symbol);
    let quote = bare.strip_prefix(coin)?;
    MARKETS.iter().position(|m| m.venue == venue && m.quote == quote)
}

/// The flow markets a coin's row is read from, each venue's both spellings.
pub fn flow_markets(coin: &str) -> Vec<String> {
    MARKETS.iter().flat_map(|m| [format!("{}:{coin}{}", m.venue, m.quote), format!("{}:1000{coin}{}", m.venue, m.quote)]).collect()
}

/// One minute's flow, `(market, buy, sell)` as flow.rs keeps it, as a row of
/// `coin`; markets not among `MARKETS` are left out. None when none of them is.
pub fn minute_row(flow: &[(String, f64, f64)], coin: &str) -> Option<Row> {
    let mut row = [f64::NAN; WIDTH];
    let mut any = false;
    for (market, buy, sell) in flow {
        let Some(c) = column(market, coin) else { continue };
        // A venue's two spellings are one market: the second adds to the first.
        let add = |v: f64, old: f64| if old.is_nan() { v } else { old + v };
        row[c] = add(*buy, row[c]);
        row[c + N] = add(*sell, row[c + N]);
        any = true;
    }
    any.then_some(row)
}

/// Markets from an id list, each once, in column order; an unknown id is refused.
pub fn markets(venues: &str) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    for id in venues.split(',').filter(|s| !s.is_empty()) {
        out.push(MARKETS.iter().position(|m| m.id == id).ok_or_else(|| format!("unknown market: {id}"))?);
    }
    out.sort_unstable();
    out.dedup();
    if out.is_empty() {
        return Err("venues names at least one market".into());
    }
    Ok(out)
}

/// Each step's buys less sells summed over `markets` (column indices), and the
/// fewest of them present in any minute of it. A minute none of them traded in
/// adds nothing, and a step without any is left out: the chart shows no bar there
/// rather than a delta of nothing.
pub fn sums(rows: &[(i64, Vec<f64>)], step: i64, markets: &[usize]) -> Vec<(i64, f64, u32)> {
    let mut out: Vec<(i64, f64, u32)> = Vec::new();
    for (t, row) in rows {
        let (mut delta, mut n) = (0.0, 0);
        for &c in markets {
            let (b, s) = (row.get(c).copied().unwrap_or(f64::NAN), row.get(c + N).copied().unwrap_or(f64::NAN));
            if b.is_finite() && s.is_finite() {
                delta += b - s;
                n += 1;
            }
        }
        if n == 0 {
            continue;
        }
        let at = t - t.rem_euclid(step);
        match out.last_mut() {
            Some(last) if last.0 == at => {
                last.1 += delta;
                last.2 = last.2.min(n);
            }
            _ => out.push((at, delta, n)),
        }
    }
    out
}

pub(crate) const TABLE: &str = "CREATE TABLE IF NOT EXISTS cvd_minute (
    coin     TEXT               NOT NULL CHECK (coin ~ '^[A-Z0-9]{1,20}$'),
    time     BIGINT             NOT NULL,
    buy_usd  DOUBLE PRECISION[] NOT NULL,
    sell_usd DOUBLE PRECISION[] NOT NULL,
    PRIMARY KEY (coin, time)
);
CREATE INDEX IF NOT EXISTS cvd_minute_time_idx ON cvd_minute (time);";

/// The flow minutes are the record: a row read again replaces the one kept.
const UPSERT: &str = "INSERT INTO cvd_minute (coin, time, buy_usd, sell_usd)
     SELECT $1, t.time, ($3::float8[])[((t.i - 1) * $5 + 1):(t.i * $5)], ($4::float8[])[((t.i - 1) * $5 + 1):(t.i * $5)]
     FROM UNNEST($2::bigint[]) WITH ORDINALITY AS t(time, i)
     ON CONFLICT (coin, time) DO UPDATE SET buy_usd = EXCLUDED.buy_usd, sell_usd = EXCLUDED.sell_usd";

/// The day of rows archive.rs closes into the files: each market's buys, then its sells.
pub const DAY_QUERY: &str = "SELECT coin, time, buy_usd[1], buy_usd[2], buy_usd[3], buy_usd[4], buy_usd[5], buy_usd[6], buy_usd[7], buy_usd[8], buy_usd[9], sell_usd[1], sell_usd[2], sell_usd[3], sell_usd[4], sell_usd[5], sell_usd[6], sell_usd[7], sell_usd[8], sell_usd[9] FROM cvd_minute WHERE time >= $1 AND time < $2 ORDER BY coin, time";

/// How many closed minutes are read again each minute: flow.rs writes every ten
/// seconds, so the one just closed may lack its last trades the first time.
const AGAIN: i64 = 3;
/// Past each minute's end before it is read: flow.rs's next write is in by then.
const SETTLE: Duration = Duration::from_secs(15);
/// What flow.rs keeps, read in at a start.
const FLOW_KEPT_MS: i64 = 48 * 3_600_000;

pub struct Recorder {
    pool: deadpool_postgres::Pool,
    /// The coins kept: the server's configured list, those flow.rs follows among them.
    coins: Vec<String>,
    archive: Arc<archive::Archive>,
}

impl Recorder {
    /// Before the archive starts: it holds the kind's days open until the start's read is in.
    pub async fn start(pool: deadpool_postgres::Pool, coins: Vec<String>, archive: Arc<archive::Archive>) -> anyhow::Result<Arc<Self>> {
        pool.get().await?.batch_execute(TABLE).await?;
        let holding = archive.hold_while(&[&archive::CVD]);
        let recorder = Arc::new(Self { pool, coins, archive });
        tokio::spawn(recorder.clone().run(holding));
        Ok(recorder)
    }

    pub fn coins(&self) -> Vec<String> {
        self.coins.clone()
    }

    async fn run(self: Arc<Self>, holding: archive::Holding) {
        let now = now_ms();
        let minute = now - now.rem_euclid(MINUTE);
        // The open days flow.rs still has, so a restart leaves no hole.
        let from = (minute - FLOW_KEPT_MS).max(self.open_day());
        if let Err(e) = self.read_in(from, minute).await {
            tracing::warn!(error = %e, "reading the kept flow into cvd");
        }
        drop(holding);
        loop {
            let now = now_ms();
            tokio::time::sleep(Duration::from_millis((MINUTE - now.rem_euclid(MINUTE)) as u64) + SETTLE).await;
            let minute = now_ms() - now_ms().rem_euclid(MINUTE);
            if let Err(e) = self.read_in(minute - AGAIN * MINUTE, minute).await {
                tracing::warn!(error = %e, "writing cvd minutes");
            }
        }
    }

    /// The flow minutes from `from` until `until` (the minute in hand), as rows.
    async fn read_in(&self, from: i64, until: i64) -> anyhow::Result<()> {
        let client = self.pool.get().await?;
        for coin in &self.coins {
            let wanted = flow_markets(coin);
            let got = client
                .query("SELECT minute, market, buy_usd, sell_usd FROM flow_minute WHERE minute >= $1 AND minute < $2 AND market = ANY($3) ORDER BY minute", &[&from, &until, &wanted])
                .await?;
            let mut rows: Vec<(i64, Row)> = Vec::new();
            let mut flow: Vec<(String, f64, f64)> = Vec::new();
            let mut at: Option<i64> = None;
            let mut close = |at: Option<i64>, flow: &mut Vec<(String, f64, f64)>| {
                if let Some(row) = at.and_then(|t| minute_row(flow, coin).map(|r| (t, r))) {
                    rows.push(row);
                }
                flow.clear();
            };
            for r in &got {
                let t: i64 = r.get(0);
                if at != Some(t) {
                    close(at, &mut flow);
                    at = Some(t);
                }
                flow.push((r.get(1), r.get(2), r.get(3)));
            }
            close(at, &mut flow);
            write_rows(&self.pool, coin, &rows).await?;
        }
        Ok(())
    }

    /// The day not yet closed into the files starts here.
    fn open_day(&self) -> i64 {
        self.archive.closed(&archive::CVD).unwrap_or_else(|| {
            let now = now_ms();
            now - now.rem_euclid(DAY)
        })
    }
}

async fn write_rows(pool: &deadpool_postgres::Pool, coin: &str, rows: &[(i64, Row)]) -> anyhow::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let client = pool.get().await?;
    for chunk in rows.chunks(1_000) {
        let times: Vec<i64> = chunk.iter().map(|r| r.0).collect();
        let buys: Vec<f64> = chunk.iter().flat_map(|r| r.1[..N].iter().copied()).collect();
        let sells: Vec<f64> = chunk.iter().flat_map(|r| r.1[N..].iter().copied()).collect();
        client.execute(UPSERT, &[&coin, &times, &buys, &sells, &(N as i64)]).await?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct Params {
    coin: String,
    step: i64,
    from: i64,
    to: Option<i64>,
    /// Market ids, comma separated.
    venues: String,
}

/// `GET /api/cvd?coin=BTC&step=900000&from=…&venues=binance-spot,coinbase-spot`: the
/// takers' buys less sells on those markets in dollars, summed in steps, oldest
/// first, with how many of them were counted in each. `since` is the first minute kept.
pub async fn candles(State(state): State<AppState>, Query(p): Query<Params>) -> ApiResult<Json<Value>> {
    let recorder = state.cvd.as_ref().ok_or_else(|| ApiError::not_found("cvd is not being kept on this server"))?;
    let coin = Coin::parse(&p.coin).ok_or_else(|| ApiError::bad_request("a coin is capital letters and digits, like BTC or 1000PEPE"))?;
    if !recorder.coins().contains(&coin.name) {
        return Err(ApiError::not_found(format!("cvd is kept for {} only", recorder.coins().join(", "))));
    }
    if !oi::STEPS.contains(&p.step) {
        return Err(ApiError::bad_request("step is one of 60000, 300000, 900000, 1800000, 3600000 or 86400000 ms"));
    }
    let columns = markets(&p.venues).map_err(ApiError::bad_request)?;
    let to = p.to.unwrap_or_else(now_ms);
    let from = p.from - p.from.rem_euclid(p.step);
    if to <= from || (to - from) / p.step > oi::MAX_BUCKETS {
        return Err(ApiError::bad_request(format!("from..to must span 1 to {} steps", oi::MAX_BUCKETS)));
    }
    let ids: Vec<&str> = columns.iter().map(|&c| MARKETS[c].id).collect();
    let key = format!("{}|{}|{from}|{}", coin.name, p.step, ids.join(","));
    if let Some(answer) = p.to.is_none().then(|| recent(&key)).flatten() {
        return Ok(Json(answer));
    }
    let open = recorder.open_day();
    let mut out: Vec<(i64, Vec<f64>)> = Vec::new();
    if from < open {
        let kept = state.archive.read(&archive::CVD, &coin.name, from, to.min(open), p.step);
        out = crate::volume::rows_for(&kept, p.step);
    }
    let client = state.pool.get().await?;
    if to > open {
        let rows = client.query("SELECT time, buy_usd, sell_usd FROM cvd_minute WHERE coin = $1 AND time >= $2 AND time < $3 ORDER BY time", &[&coin.name, &from.max(open), &to]).await?;
        for r in &rows {
            let (buy, sell): (Vec<f64>, Vec<f64>) = (r.get(1), r.get(2));
            let row: Vec<f64> = buy.into_iter().chain(sell).collect();
            if row.len() == WIDTH {
                out.push((r.get(0), row));
            }
        }
    }
    let summed = sums(&out, p.step, &columns);
    let first: Option<i64> = client.query_one("SELECT MIN(time) FROM cvd_minute WHERE coin = $1", &[&coin.name]).await?.get(0);
    let since = [state.archive.since(&archive::CVD, &coin.name), first].into_iter().flatten().min();
    let answer = json!({
        "coin": coin.name,
        "step": p.step,
        "since": since,
        "time": summed.iter().map(|s| s.0).collect::<Vec<_>>(),
        "delta": summed.iter().map(|s| s.1).collect::<Vec<_>>(),
        "venues": summed.iter().map(|s| s.2).collect::<Vec<_>>(),
    });
    if p.to.is_none() {
        keep(key, answer.clone());
    }
    Ok(Json(answer))
}

/// How long an answer to "from … until now" is handed out again, to every chart that asks.
const ANSWER_FOR: Duration = Duration::from_secs(15);
static ANSWERS: Mutex<Option<std::collections::HashMap<String, (std::time::Instant, Value)>>> = Mutex::new(None);

fn recent(key: &str) -> Option<Value> {
    let answers = ANSWERS.lock().ok()?;
    let (at, v) = answers.as_ref()?.get(key)?;
    (at.elapsed() < ANSWER_FOR).then(|| v.clone())
}

fn keep(key: String, answer: Value) {
    if let Ok(mut answers) = ANSWERS.lock() {
        let map = answers.get_or_insert_with(Default::default);
        map.retain(|_, (at, _)| at.elapsed() < ANSWER_FOR);
        map.insert(key, (std::time::Instant::now(), answer));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(m: &str, b: f64, s: f64) -> (String, f64, f64) {
        (m.to_string(), b, s)
    }

    #[test]
    fn minute_row_maps_flow_markets_to_cvd_order() {
        let row = minute_row(&[f("binance-perp:BTCUSDT", 10.0, 4.0), f("coinbase-spot:BTCUSD", 3.0, 5.0), f("kraken-spot:BTCUSD", 99.0, 1.0), f("binance-perp:ETHUSDT", 7.0, 7.0)], "BTC").unwrap();
        assert_eq!((row[0], row[N]), (10.0, 4.0));
        assert_eq!((row[6], row[6 + N]), (3.0, 5.0));
        assert_eq!(row.iter().filter(|v| v.is_finite()).count(), 4, "Kraken and ETH left out");
        assert!(minute_row(&[f("kraken-spot:BTCUSD", 1.0, 1.0)], "BTC").is_none());
        assert_eq!(column("bybit-perp:1000PEPEUSDT", "PEPE"), Some(1), "a venue's thousand is the same dollars");
        assert_eq!(column("binance-perp:BTCDOMUSDT", "BTC"), None, "another coin starting the same");
    }

    #[test]
    fn missing_market_is_nan_not_zero() {
        let row = minute_row(&[f("okx-spot:BTCUSDT", 1.0, 2.0)], "BTC").unwrap();
        assert!(row[0].is_nan() && row[N].is_nan());
        let summed = sums(&[(60_000, row.to_vec())], 60_000, &[0, 1]);
        assert!(summed.is_empty(), "a minute none of the markets had is no bar, not a delta of 0");
    }

    #[test]
    fn delta_counts_only_present_venues() {
        let mut row = [f64::NAN; WIDTH];
        for (c, (b, s)) in [(0, (10.0, 4.0)), (2, (1.0, 3.0)), (4, (5.0, 5.0))] {
            row[c] = b;
            row[c + N] = s;
        }
        let perps = markets("binance-usdt,bybit-usdt,okx-usdt,deribit-usd,hyperliquid-usd").unwrap();
        assert_eq!(sums(&[(0, row.to_vec())], MINUTE, &perps), vec![(0, 4.0, 3)], "3 of 5 perps present");
        // Two minutes into one quarter: summed, and the fewer present counted.
        let mut thin = [f64::NAN; WIDTH];
        (thin[0], thin[N]) = (2.0, 1.0);
        assert_eq!(sums(&[(0, row.to_vec()), (MINUTE, thin.to_vec())], 15 * MINUTE, &perps), vec![(0, 5.0, 1)]);
    }

    #[test]
    fn an_unknown_market_is_refused_and_a_list_is_put_in_order() {
        assert!(markets("binance-spot,kraken-spot").unwrap_err().contains("kraken-spot"));
        assert!(markets("").is_err());
        assert_eq!(markets("okx-spot,binance-usdt,okx-spot").unwrap(), vec![0, 8]);
    }

    #[test]
    fn an_answer_is_handed_out_again_for_fifteen_seconds() {
        let key = "ZZCVD|60000|0|binance-spot".to_string();
        assert!(recent(&key).is_none());
        keep(key.clone(), json!({ "time": [1] }));
        assert_eq!(recent(&key), Some(json!({ "time": [1] })), "the second request within 15 s comes from the cache");
    }

    #[test]
    fn the_day_query_reads_every_column() {
        assert_eq!(DAY_QUERY.matches("buy_usd[").count() + DAY_QUERY.matches("sell_usd[").count(), WIDTH);
        assert_eq!(SCALES.len(), WIDTH);
    }

    #[tokio::test]
    #[ignore = "needs a Postgres at DATABASE_URL"]
    async fn a_minute_read_again_replaces_the_one_kept() {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let pool = deadpool_postgres::Config { url: Some(url), ..Default::default() }.create_pool(Some(deadpool_postgres::Runtime::Tokio1), tokio_postgres::NoTls).unwrap();
        let client = pool.get().await.unwrap();
        client.batch_execute(TABLE).await.unwrap();
        const C: &str = "ZZCVDW";
        client.execute("DELETE FROM cvd_minute WHERE coin = $1", &[&C]).await.unwrap();
        let row = |b: f64| {
            let mut r = [f64::NAN; WIDTH];
            (r[0], r[N]) = (b, 1.0);
            r
        };
        write_rows(&pool, C, &[(60_000, row(1.0)), (120_000, row(2.0))]).await.unwrap();
        write_rows(&pool, C, &[(120_000, row(5.0))]).await.unwrap();
        let got: Vec<(i64, Vec<f64>)> = client.query("SELECT time, buy_usd FROM cvd_minute WHERE coin = $1 ORDER BY time", &[&C]).await.unwrap().iter().map(|r| (r.get(0), r.get(1))).collect();
        client.execute("DELETE FROM cvd_minute WHERE coin = $1", &[&C]).await.unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].1[0], got[1].1[0], got[1].1.len()), (1.0, 5.0, N));
    }
}
