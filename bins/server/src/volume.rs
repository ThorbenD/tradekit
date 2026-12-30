// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

//! Aggregated volume, as Velo adds it up: one coin's traded volume on Velo's
//! eight perpetuals and its four spot markets, a minute at a time, in coins of
//! the chart's base and in dollars.
//!
//! The exchanges keep their one-minute bars for years, so nothing here is
//! measured from trades: every minute the server reads the last three bars of
//! each market (the closed ones as the exchange settled them, the forming one
//! overwritten) and keeps one row per coin and minute. A chart then asks for
//! the sum over the markets it wants in steps of a minute to a day, and gets
//! one small answer instead of loading a dozen markets of its own.
//!
//! Dollars are the exchange's own quote volume, or contracts times their face
//! value; Coinbase and Hyperliquid report coins only, and their dollars are the
//! coins at each bar's typical price. The coins the open interest recorder
//! follows are the coins kept. Closed days go to the metric files (archive.rs);
//! the table holds the open ones. The table is the fork's own and is made here,
//! not in `migrations/`, so upstream's migrations stay in their order.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::task::JoinSet;

use tradoor_codec::Series;

use crate::api::{ApiError, ApiResult, AppState};
use crate::archive::{self, DAY, HOUR, MINUTE};
use crate::liquidations::now_ms;
use crate::open_interest::{self as oi, Coin, Http};

/// Velo's eight perpetuals (named as open interest names them), then its four spot markets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Market {
    BinanceUsdt,
    BybitUsdt,
    OkxUsdt,
    DeribitUsd,
    HyperliquidUsd,
    BinanceUsd,
    BybitUsd,
    OkxUsd,
    BinanceSpot,
    CoinbaseSpot,
    BybitSpot,
    OkxSpot,
}

impl Market {
    /// In the order of the stored columns: never reordered, only added to at the end.
    pub const ALL: [Market; 12] = [Self::BinanceUsdt, Self::BybitUsdt, Self::OkxUsdt, Self::DeribitUsd, Self::HyperliquidUsd, Self::BinanceUsd, Self::BybitUsd, Self::OkxUsd, Self::BinanceSpot, Self::CoinbaseSpot, Self::BybitSpot, Self::OkxSpot];

    pub fn id(self) -> &'static str {
        match self {
            Self::BinanceUsdt => "binance-usdt",
            Self::BybitUsdt => "bybit-usdt",
            Self::OkxUsdt => "okx-usdt",
            Self::DeribitUsd => "deribit-usd",
            Self::HyperliquidUsd => "hyperliquid-usd",
            Self::BinanceUsd => "binance-usd",
            Self::BybitUsd => "bybit-usd",
            Self::OkxUsd => "okx-usd",
            Self::BinanceSpot => "binance-spot",
            Self::CoinbaseSpot => "coinbase-spot",
            Self::BybitSpot => "bybit-spot",
            Self::OkxSpot => "okx-spot",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == id)
    }

    fn column(self) -> usize {
        Self::ALL.iter().position(|&m| m == self).expect("every market is in ALL")
    }

    /// The most bars one request returns.
    fn page(self) -> i64 {
        match self {
            Self::BinanceUsdt | Self::BinanceUsd => 1500,
            Self::BinanceSpot | Self::BybitUsdt | Self::BybitUsd | Self::BybitSpot => 1000,
            Self::OkxUsdt | Self::OkxUsd | Self::OkxSpot => 100,
            Self::CoinbaseSpot => 300,
            Self::DeribitUsd | Self::HyperliquidUsd => 5000,
        }
    }
}

const BINANCE_SPOT: &str = "https://api.binance.com";
const BINANCE_COIN: &str = "https://dapi.binance.com";
const COINBASE: &str = "https://api.exchange.coinbase.com";

/// Columns kept per minute: each market's coins, then each market's dollars.
pub const WIDTH: usize = 2 * Market::ALL.len();
/// Four decimals of a coin, whole dollars.
pub const SCALES: [u8; WIDTH] = [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// One market's bar: its open time, coins and dollars traded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub time: i64,
    pub base: f64,
    pub quote: f64,
}

/// One request: a GET, or Hyperliquid's POST.
#[derive(Debug, PartialEq)]
pub enum Ask {
    Get(String),
    Post(Value),
}

/// The bars of `step` (a minute or an hour) from `from` until `until`, at most
/// a page of them; None where the market does not list the coin. Only the bars
/// wanted are asked for: Binance weighs a request by its limit, Hyperliquid by
/// its span.
pub fn ask(market: Market, coin: &Coin, step: i64, from: i64, until: i64) -> Option<Ask> {
    let (name, bare) = (&coin.name, &coin.bare);
    let hourly = step == HOUR;
    let n = (until.saturating_sub(from).saturating_add(step - 1) / step).clamp(1, market.page());
    let end = from + n * step - 1;
    let coin_margined = coin.mult == 1.0;
    Some(Ask::Get(match market {
        Market::BinanceUsdt => format!("{}/fapi/v1/klines?symbol={name}USDT&interval={}&startTime={from}&endTime={end}&limit={n}", oi::BINANCE, if hourly { "1h" } else { "1m" }),
        Market::BinanceUsd if coin_margined => format!("{BINANCE_COIN}/dapi/v1/klines?symbol={bare}USD_PERP&interval={}&startTime={from}&endTime={end}&limit={n}", if hourly { "1h" } else { "1m" }),
        Market::BinanceSpot => format!("{BINANCE_SPOT}/api/v3/klines?symbol={bare}USDT&interval={}&startTime={from}&endTime={end}&limit={n}", if hourly { "1h" } else { "1m" }),
        Market::BybitUsdt => format!("{}/v5/market/kline?category=linear&symbol={name}USDT&interval={}&start={from}&end={end}&limit={n}", oi::BYBIT, if hourly { "60" } else { "1" }),
        Market::BybitUsd if coin_margined => format!("{}/v5/market/kline?category=inverse&symbol={bare}USD&interval={}&start={from}&end={end}&limit={n}", oi::BYBIT, if hourly { "60" } else { "1" }),
        Market::BybitSpot => format!("{}/v5/market/kline?category=spot&symbol={bare}USDT&interval={}&start={from}&end={end}&limit={n}", oi::BYBIT, if hourly { "60" } else { "1" }),
        // OKX answers bars older than `after` and newer than `before`.
        Market::OkxUsdt => format!("{}/api/v5/market/history-candles?instId={bare}-USDT-SWAP&bar={}&after={}&before={}&limit={n}", oi::OKX, if hourly { "1H" } else { "1m" }, end + 1, from - 1),
        Market::OkxUsd if coin_margined => format!("{}/api/v5/market/history-candles?instId={bare}-USD-SWAP&bar={}&after={}&before={}&limit={n}", oi::OKX, if hourly { "1H" } else { "1m" }, end + 1, from - 1),
        Market::OkxSpot => format!("{}/api/v5/market/history-candles?instId={bare}-USDT&bar={}&after={}&before={}&limit={n}", oi::OKX, if hourly { "1H" } else { "1m" }, end + 1, from - 1),
        Market::DeribitUsd if coin_margined && matches!(bare.as_str(), "BTC" | "ETH") => {
            format!("{}/api/v2/public/get_tradingview_chart_data?instrument_name={bare}-PERPETUAL&resolution={}&start_timestamp={from}&end_timestamp={end}", oi::DERIBIT, if hourly { "60" } else { "1" })
        }
        Market::CoinbaseSpot if coin_margined => format!("{COINBASE}/products/{bare}-USD/candles?granularity={}&start={}&end={}", step / 1000, from / 1000, end / 1000),
        Market::HyperliquidUsd => {
            let hl = coin.hyperliquid()?;
            return Some(Ask::Post(json!({ "type": "candleSnapshot", "req": { "coin": hl, "interval": if hourly { "1h" } else { "1m" }, "startTime": from, "endTime": end } })));
        }
        _ => return None,
    }))
}

fn num(v: &Value) -> f64 {
    v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_f64()).filter(|n: &f64| n.is_finite()).unwrap_or(f64::NAN)
}

fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}

/// A coin-margined Binance contract's face value in dollars.
fn binance_face(bare: &str) -> f64 {
    if bare == "BTC" { 100.0 } else { 10.0 }
}

/// One answer's bars, oldest first, in coins of `coin` (a `1000PEPE` chart
/// counts thousands) and dollars.
pub fn parse(market: Market, coin: &Coin, v: &Value) -> Vec<Bar> {
    let rows = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let typical = |h: f64, l: f64, c: f64| (h + l + c) / 3.0;
    let mut out: Vec<Bar> = match market {
        // [open time, o, h, l, c, base, close time, quote, …]
        Market::BinanceUsdt | Market::BinanceSpot => rows(v).iter().filter_map(|r| Some(Bar { time: int(&r[0])?, base: num(&r[5]), quote: num(&r[7]) })).collect(),
        // [open time, o, h, l, c, contracts, close time, base, …]
        Market::BinanceUsd => rows(v).iter().filter_map(|r| Some(Bar { time: int(&r[0])?, base: num(&r[7]), quote: num(&r[5]) * binance_face(&coin.bare) })).collect(),
        // [start, o, h, l, c, volume, turnover], newest first: linear and spot count
        // coins then the quote, inverse dollars then coins.
        Market::BybitUsdt | Market::BybitSpot | Market::BybitUsd => {
            if v["retCode"] != 0 {
                return Vec::new();
            }
            let (b, q) = if market == Market::BybitUsd { (6, 5) } else { (5, 6) };
            rows(&v["result"]["list"]).iter().filter_map(|r| Some(Bar { time: int(&r[0])?, base: num(&r[b]), quote: num(&r[q]) })).collect()
        }
        // [ts, o, h, l, c, vol, volCcy, volCcyQuote, confirm]: swaps count contracts,
        // their coins and their quote; spot its coins, then its quote twice.
        Market::OkxUsdt | Market::OkxUsd | Market::OkxSpot => {
            let b = if market == Market::OkxSpot { 5 } else { 6 };
            rows(&v["data"]).iter().filter_map(|r| Some(Bar { time: int(&r[0])?, base: num(&r[b]), quote: num(&r[7]) })).collect()
        }
        Market::DeribitUsd => {
            let r = &v["result"];
            let ticks = rows(&r["ticks"]);
            ticks.iter().enumerate().filter_map(|(i, t)| Some(Bar { time: int(t)?, base: num(&r["volume"][i]), quote: num(&r["cost"][i]) })).collect()
        }
        Market::HyperliquidUsd => rows(v)
            .iter()
            .filter_map(|r| {
                let base = num(&r["v"]);
                Some(Bar { time: int(&r["t"])?, base, quote: base * typical(num(&r["h"]), num(&r["l"]), num(&r["c"])) })
            })
            .collect(),
        // [time in seconds, low, high, open, close, volume], newest first.
        Market::CoinbaseSpot => rows(v)
            .iter()
            .filter_map(|r| {
                let base = num(&r[5]);
                Some(Bar { time: int(&r[0])? * 1000, base, quote: base * typical(num(&r[2]), num(&r[1]), num(&r[4])) })
            })
            .collect(),
    };
    // Markets spelling the bare coin count single coins: a thousand-coin chart counts thousands.
    let per_coin = matches!(market, Market::OkxUsdt | Market::BinanceSpot | Market::BybitSpot | Market::OkxSpot | Market::CoinbaseSpot);
    if per_coin && coin.mult != 1.0 {
        for bar in &mut out {
            bar.base /= coin.mult;
        }
    }
    out.retain(|b| b.base.is_finite() && b.quote.is_finite() && b.base >= 0.0 && b.quote >= 0.0);
    out.sort_by_key(|b| b.time);
    out.dedup_by_key(|b| b.time);
    out
}

/// A market that leaves out a minute without trades (Hyperliquid, Coinbase):
/// each closed step from `known` (else its first bar: before it lies what it
/// no longer keeps) until `until` that it answered without a bar is a step of
/// nothing traded. The step `until` lies in is still forming and left open.
pub fn sparse(market: Market, mut bars: Vec<Bar>, step: i64, known: Option<i64>, until: i64) -> Vec<Bar> {
    if !matches!(market, Market::HyperliquidUsd | Market::CoinbaseSpot) {
        return bars;
    }
    let Some(mut t) = known.or_else(|| bars.first().map(|b| b.time)) else { return bars };
    t -= t.rem_euclid(step);
    let end = until - until.rem_euclid(step);
    let have: HashSet<i64> = bars.iter().map(|b| b.time).collect();
    while t < end {
        if !have.contains(&t) {
            bars.push(Bar { time: t, base: 0.0, quote: 0.0 });
        }
        t += step;
    }
    bars.sort_by_key(|b| b.time);
    bars
}

/// Markets' bars as rows of every column, NaN where a market had none, oldest first.
pub fn rows(bars: &[(Market, Vec<Bar>)]) -> Vec<(i64, [f64; WIDTH])> {
    let mut out: std::collections::BTreeMap<i64, [f64; WIDTH]> = Default::default();
    for (market, list) in bars {
        let c = market.column();
        for bar in list {
            let row = out.entry(bar.time).or_insert([f64::NAN; WIDTH]);
            row[c] = bar.base;
            row[c + Market::ALL.len()] = bar.quote;
        }
    }
    out.into_iter().collect()
}

/// Each step's coins and dollars summed over `markets` from the rows in it (a
/// minute's, or an hour's where only hours are kept), and the fewest of them that
/// had a bar in any one of those rows: a market missing for ten minutes of a
/// quarter counts it short, so the chart can mark the quarter. A step none of
/// them traded in is left out.
pub fn sums(rows: &[(i64, Vec<f64>)], step: i64, markets: &[Market]) -> Vec<(i64, f64, f64, u32)> {
    let mut out: Vec<(i64, f64, f64, u32)> = Vec::new();
    for (t, row) in rows {
        let (mut base, mut quote, mut n) = (0.0, 0.0, 0);
        for m in markets {
            let (b, q) = (row[m.column()], row[m.column() + Market::ALL.len()]);
            if b.is_finite() && q.is_finite() {
                base += b;
                quote += q;
                n += 1;
            }
        }
        if n == 0 {
            continue;
        }
        let at = t - t.rem_euclid(step);
        match out.last_mut() {
            Some(last) if last.0 == at => {
                last.1 += base;
                last.2 += quote;
                last.3 = last.3.min(n);
            }
            _ => out.push((at, base, quote, n)),
        }
    }
    out
}

/// The kept rows a chart of `step` is summed from. A row longer than the step (an
/// hour filed where only hours are kept) is left out: its sum in one of four
/// quarters would show a fourfold spike, so the chart shows a gap instead.
pub fn rows_for(kept: &[(i64, i64, Vec<f64>)], step: i64) -> Vec<(i64, Vec<f64>)> {
    kept.iter().filter(|r| r.1 <= step).map(|r| (r.0, r.2.clone())).collect()
}

/// How far back a coin is filled at a minute, and at an hour.
const BACKFILL_MINUTES_MS: i64 = 16 * DAY;
const BACKFILL_HOURS_MS: i64 = 400 * DAY;
/// Between the pages of a backfill, to stay well under every exchange's rate.
const PAGE_PAUSE: Duration = Duration::from_millis(250);
/// A page refused is asked again this often, this long apart unless the limits say how long.
const PAGE_TRIES: u32 = 5;
const PAGE_RETRY: Duration = Duration::from_secs(5);

/// Whether an exchange's refusal says it does not list the coin (Binance's 400,
/// Coinbase's 404, Hyperliquid's 500 with nothing in it), rather than that it
/// is busy or away: such a market has no bars, and its history is whole.
fn not_listed(error: &str) -> bool {
    error.starts_with("400 ") || error.starts_with("404 ") || error == "500 Internal Server Error: null"
}

/// Unlisted only on a history's first page: later, the same answer is a read
/// broken off, tried again like any other failed page.
fn unlisted(error: &str, pages: usize) -> bool {
    pages == 0 && not_listed(error)
}

/// How long the server's own limits held a request back, from their error.
fn held_for(error: &str) -> Option<Duration> {
    let secs: u64 = error.split(" held back for ").nth(1)?.split(' ').next()?.parse().ok()?;
    Some(Duration::from_secs(secs + 1))
}

/// Between one coin's reads of a minute and the next: up to two seconds, all within
/// forty of the minute (the next read takes the last three minutes in again anyway).
fn coin_spacing(coins: usize) -> Duration {
    Duration::from_secs(2).min(Duration::from_secs(40) / coins.max(1) as u32)
}

/// A minute's bars are read this long after it starts, so the exchange has closed it.
const SETTLE: Duration = Duration::from_secs(5);
/// Minutes read each time: the forming one and the two before, corrected as the exchange settles them.
const RECENT: i64 = 3;

/// Rows of every market a minute, flat ($3, $4: `$5` figures a row), each market's
/// figure over the kept one, the kept one where it has none.
const UPSERT: &str = "INSERT INTO volume_minute (coin, time, base, quote)
     SELECT $1, t.time, ($3::float8[])[((t.i - 1) * $5 + 1):(t.i * $5)], ($4::float8[])[((t.i - 1) * $5 + 1):(t.i * $5)]
     FROM UNNEST($2::bigint[]) WITH ORDINALITY AS t(time, i)
     ON CONFLICT (coin, time) DO UPDATE SET
       base = ARRAY(SELECT CASE WHEN n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.base, volume_minute.base) AS x(n, o)),
       quote = ARRAY(SELECT CASE WHEN n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.quote, volume_minute.quote) AS x(n, o))";

pub(crate) const TABLE: &str = "CREATE TABLE IF NOT EXISTS volume_minute (
    coin  TEXT             NOT NULL CHECK (coin ~ '^[A-Z0-9]{1,20}$'),
    time  BIGINT           NOT NULL,
    base  DOUBLE PRECISION[] NOT NULL,
    quote DOUBLE PRECISION[] NOT NULL,
    PRIMARY KEY (coin, time)
);
CREATE INDEX IF NOT EXISTS volume_minute_time_idx ON volume_minute (time);";

/// The day of rows archive.rs closes into the files: each market's coins, then its dollars.
pub const DAY_QUERY: &str = "SELECT coin, time, base[1], base[2], base[3], base[4], base[5], base[6], base[7], base[8], base[9], base[10], base[11], base[12], quote[1], quote[2], quote[3], quote[4], quote[5], quote[6], quote[7], quote[8], quote[9], quote[10], quote[11], quote[12] FROM volume_minute WHERE time >= $1 AND time < $2 ORDER BY coin, time";

pub struct Recorder {
    pool: deadpool_postgres::Pool,
    http: Http,
    /// Catch-ups and backfills: within a backfill's share of each exchange.
    history: Http,
    /// The coins recorded: the server's configured list, not every coin a chart asked for,
    /// so the load on the exchanges is what that list makes it.
    coins: Vec<String>,
    archive: Arc<archive::Archive>,
    /// Markets found not to list a coin, and when: not asked again every minute.
    unlisted: crate::unlisted::Unlisted<(String, Market)>,
}

/// How long a market found not to list a coin is left unasked.
const UNLISTED_FOR: Duration = Duration::from_secs(6 * 3600);

impl Recorder {
    /// Before the archive starts: it holds the kind's days open until the catch-up is in.
    pub async fn start(pool: deadpool_postgres::Pool, coins: Vec<String>, archive: Arc<archive::Archive>, doh: &Arc<crate::dns::Doh>) -> anyhow::Result<Arc<Self>> {
        pool.get().await?.batch_execute(TABLE).await?;
        let holding = archive.hold_while(&[&archive::VOLUME]);
        let recorder = Arc::new(Self { pool, http: Http::new(doh)?, history: Http::history(doh)?, coins, archive, unlisted: crate::unlisted::Unlisted::new(UNLISTED_FOR) });
        tokio::spawn(recorder.clone().poll());
        tokio::spawn(recorder.clone().fill(holding));
        Ok(recorder)
    }

    pub fn coins(&self) -> Vec<String> {
        self.coins.clone()
    }

    async fn fetch(&self, market: Market, coin: &Coin, step: i64, from: i64, until: i64) -> Result<Vec<Bar>, String> {
        Self::fetch_on(&self.http, market, coin, step, from, until).await
    }

    async fn fetch_on(http: &Http, market: Market, coin: &Coin, step: i64, from: i64, until: i64) -> Result<Vec<Bar>, String> {
        let Some(ask) = ask(market, coin, step, from, until) else { return Ok(Vec::new()) };
        let v = match ask {
            Ask::Get(url) => http.get(&url).await?,
            Ask::Post(body) => http.post(oi::HYPERLIQUID, &body).await?,
        };
        Ok(parse(market, coin, &v))
    }

    async fn poll(self: Arc<Self>) {
        loop {
            // Just past each minute, once the exchanges have closed the one before.
            let now = now_ms();
            let wait = MINUTE - now.rem_euclid(MINUTE);
            tokio::time::sleep(Duration::from_millis(wait as u64) + SETTLE).await;
            let minute = now_ms() - now_ms().rem_euclid(MINUTE);
            let coins = self.coins();
            for (i, name) in coins.iter().cloned().enumerate() {
                let Some(coin) = Coin::parse(&name) else { continue };
                // OKX counts twenty a two seconds an endpoint: the coins spread over the minute.
                if i > 0 {
                    tokio::time::sleep(coin_spacing(coins.len())).await;
                }
                let mut reads = JoinSet::new();
                for market in Market::ALL {
                    if self.unlisted.skipped(&(name.clone(), market)) {
                        continue;
                    }
                    let (me, coin) = (self.clone(), coin.clone());
                    let from = minute - (RECENT - 1) * MINUTE;
                    reads.spawn(async move {
                        // Held back by the limits: once more within the minute, so a busy
                        // moment leaves no hole the next read would no longer cover.
                        let mut read = me.fetch(market, &coin, MINUTE, from, minute + MINUTE).await;
                        if let Some(wait) = read.as_ref().err().and_then(|e| held_for(e)).filter(|w| *w < Duration::from_secs(30)) {
                            tokio::time::sleep(wait).await;
                            read = me.fetch(market, &coin, MINUTE, from, minute + MINUTE).await;
                        }
                        (market, read.map(|bars| sparse(market, bars, MINUTE, Some(from), now_ms())))
                    });
                }
                let mut bars = Vec::new();
                while let Some(Ok((market, read))) = reads.join_next().await {
                    match read {
                        Ok(list) => {
                            self.unlisted.answered(&(name.clone(), market));
                            bars.push((market, list));
                        }
                        Err(e) if not_listed(&e) => self.unlisted.refused((name.clone(), market)),
                        Err(e) => tracing::debug!(coin = %name, market = market.id(), error = %e, "volume read failed"),
                    }
                }
                if let Err(e) = self.write(&name, &rows(&bars)).await {
                    tracing::error!(coin = %name, error = %e, "writing volume");
                }
            }
        }
    }

    /// Rows into the table, each market's figure over what was kept, kept where it has none.
    async fn write(&self, coin: &str, rows: &[(i64, [f64; WIDTH])]) -> Result<(), String> {
        write_rows(&self.pool, coin, rows).await
    }

    /// The day not yet closed into the files starts here.
    fn open_day(&self) -> i64 {
        self.archive.closed(&archive::VOLUME).unwrap_or_else(|| {
            let now = now_ms();
            now - now.rem_euclid(DAY)
        })
    }

    /// The history at each start, one read at a time with perp_metrics.rs's: first
    /// every coin's minutes of the days not yet filed (the ones the server was away
    /// for among them) into the table, so today's chart is whole and no such day is
    /// filed with a hole; then, once per level, the hours and minutes before into the files.
    async fn fill(self: Arc<Self>, holding: archive::Holding<'_>) {
        let coins: Vec<Coin> = self.coins.iter().filter_map(|c| Coin::parse(c)).collect();
        // A coin some exchange broke off is caught up again a little later, then let go.
        let mut left = coins.clone();
        for _ in 0..archive::CATCH_UP_ROUNDS {
            tokio::time::sleep(archive::HISTORY_WAIT).await;
            let _lane = archive::HISTORY_LANE.lock().await;
            let mut again = Vec::new();
            for coin in left {
                if !self.catch_up(&coin).await {
                    again.push(coin);
                }
            }
            left = again;
            if left.is_empty() {
                break;
            }
        }
        if !left.is_empty() {
            tracing::warn!(coins = ?left.iter().map(|c| &c.name).collect::<Vec<_>>(), "volume catch-up incomplete: the open days close with what was read");
        }
        drop(holding);
        for coin in &coins {
            let _lane = archive::HISTORY_LANE.lock().await;
            let (now, open) = (now_ms(), self.open_day());
            if !self.archive.filled(&archive::VOLUME, &coin.name, HOUR) {
                let hours_from = now - BACKFILL_HOURS_MS;
                self.backfill(coin, HOUR, hours_from - hours_from.rem_euclid(HOUR), open).await;
            }
            if !self.archive.filled(&archive::VOLUME, &coin.name, MINUTE) {
                self.backfill(coin, MINUTE, (now - BACKFILL_MINUTES_MS).max(0) / DAY * DAY, open).await;
            }
        }
    }

    /// The whole open stretch, not from the newest row: the poll has written the
    /// last minutes already, and the hole lies before them. Rows already kept are
    /// only overwritten where a market answered.
    /// Whether every market answered every page and the rows went in.
    async fn catch_up(&self, coin: &Coin) -> bool {
        let open = self.open_day();
        let mut per_market = Vec::new();
        let mut whole = true;
        for market in Market::ALL {
            let (bars, complete) = self.range(market, coin, MINUTE, open, now_ms()).await;
            whole &= complete;
            per_market.push((market, bars));
        }
        if let Err(e) = self.write(&coin.name, &rows(&per_market)).await {
            tracing::error!(coin = %coin.name, error = %e, "catching up volume");
            whole = false;
        }
        tracing::info!(coin = %coin.name, from = open, whole, "volume caught up");
        whole
    }

    /// `step` bars before `until` into the files, under anything kept there.
    async fn backfill(&self, coin: &Coin, step: i64, from: i64, until: i64) {
        let mut per_market = Vec::new();
        let mut whole = true;
        for market in Market::ALL {
            let (bars, complete) = self.range(market, coin, step, from, until).await;
            whole &= complete;
            per_market.push((market, bars));
        }
        let mut series = Series::empty(step, &SCALES);
        for (time, row) in rows(&per_market) {
            if time < until {
                series.push(time, &row);
            }
        }
        let points = series.len();
        match self.archive.add(&archive::VOLUME, &coin.name, step, &series) {
            Ok(()) if whole => {
                if let Err(e) = self.archive.mark_filled(&archive::VOLUME, &coin.name, step) {
                    tracing::error!(coin = %coin.name, error = %e, "marking the volume backfill");
                }
            }
            Ok(()) => tracing::warn!(coin = %coin.name, step, "volume backfill incomplete: done again at the next start"),
            Err(e) => tracing::error!(coin = %coin.name, error = %e, "volume backfill into the files"),
        }
        tracing::info!(coin = %coin.name, step, points, whole, "volume backfilled");
    }

    /// Every bar of `step` from `from` until `until`, a page at a time, and
    /// whether every page was answered.
    async fn range(&self, market: Market, coin: &Coin, step: i64, from: i64, until: i64) -> (Vec<Bar>, bool) {
        let mut out = Vec::new();
        let mut at = from;
        let mut tries = 0;
        let mut pages = 0;
        while at < until {
            match Self::fetch_on(&self.history, market, coin, step, at, until).await {
                Ok(page) => {
                    pages += 1;
                    let end = (at + market.page() * step).min(until);
                    // Past its first bar a quiet step is zero; before it, unknown.
                    let known = (!out.is_empty()).then_some(at);
                    out.extend(sparse(market, page, step, known, end.min(now_ms())).into_iter().filter(|b| b.time >= at && b.time < until));
                }
                Err(e) if unlisted(&e, pages) => return (out, true),
                // Held back by the server's own limits, or refused once: the same page
                // again a little later, so a busy exchange leaves no hole in the history.
                Err(e) if tries < PAGE_TRIES => {
                    tries += 1;
                    tracing::debug!(coin = %coin.name, market = market.id(), error = %e, "volume history page again");
                    tokio::time::sleep(held_for(&e).unwrap_or(PAGE_RETRY)).await;
                    continue;
                }
                Err(e) => {
                    tracing::warn!(coin = %coin.name, market = market.id(), error = %e, "volume history page failed");
                    return (out, false);
                }
            }
            tries = 0;
            at += market.page() * step;
            tokio::time::sleep(PAGE_PAUSE).await;
        }
        (out, true)
    }
}

/// Rows into the table in one statement a thousand (spec §5.7a: a catch-up writes a day of
/// them), each market's figure over what was kept, kept where it has none.
async fn write_rows(pool: &deadpool_postgres::Pool, coin: &str, rows: &[(i64, [f64; WIDTH])]) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    let client = pool.get().await.map_err(|e| e.to_string())?;
    let n = Market::ALL.len();
    for chunk in rows.chunks(1_000) {
        let times: Vec<i64> = chunk.iter().map(|r| r.0).collect();
        let base: Vec<f64> = chunk.iter().flat_map(|r| r.1[..n].iter().copied()).collect();
        let quote: Vec<f64> = chunk.iter().flat_map(|r| r.1[n..].iter().copied()).collect();
        client.execute(UPSERT, &[&coin, &times, &base, &quote, &(n as i64)]).await.map_err(|e| e.to_string())?;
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

/// `GET /api/volume?coin=BTC&step=900000&from=…&venues=binance-usdt,…`: the coins
/// and dollars traded on those markets, summed in steps, oldest first, with how
/// many of them had a bar in each step. `since` is when the kept history begins.
pub async fn candles(State(state): State<AppState>, Query(p): Query<Params>) -> ApiResult<Json<Value>> {
    let recorder = state.volume.as_ref().ok_or_else(|| ApiError::not_found("volume is not being kept on this server"))?;
    let coin = Coin::parse(&p.coin).ok_or_else(|| ApiError::bad_request("a coin is capital letters and digits, like BTC or 1000PEPE"))?;
    if !recorder.coins().contains(&coin.name) {
        return Err(ApiError::not_found(format!("volume is kept for {} only", recorder.coins().join(", "))));
    }
    if !oi::STEPS.contains(&p.step) {
        return Err(ApiError::bad_request("step is one of 60000, 300000, 900000, 1800000, 3600000 or 86400000 ms"));
    }
    let mut markets: Vec<Market> = p.venues.split(',').filter(|s| !s.is_empty()).map(|s| Market::parse(s).ok_or_else(|| ApiError::bad_request(format!("unknown market: {s}")))).collect::<Result<_, _>>()?;
    if markets.is_empty() {
        return Err(ApiError::bad_request("venues names at least one market"));
    }
    let to = p.to.unwrap_or_else(now_ms);
    let from = p.from - p.from.rem_euclid(p.step);
    if to <= from || (to - from) / p.step > oi::MAX_BUCKETS {
        return Err(ApiError::bad_request(format!("from..to must span 1 to {} steps", oi::MAX_BUCKETS)));
    }
    // Each market once, however listed: summed once, and one answer kept for the same set.
    markets.sort_by_key(|m| m.column());
    markets.dedup_by_key(|m| m.column());
    let ids: Vec<&str> = markets.iter().map(|m| m.id()).collect();
    let key = format!("{}|{}|{from}|{}|{}", coin.name, p.step, ids.join(","), p.to.is_some());
    if let Some(answer) = p.to.is_none().then(|| recent(&key)).flatten() {
        return Ok(Json(answer));
    }
    let open = recorder.open_day();
    let mut out: Vec<(i64, Vec<f64>)> = Vec::new();
    if from < open {
        let kept = state.archive.read(&archive::VOLUME, &coin.name, from, to.min(open), p.step);
        out = rows_for(&kept, p.step);
    }
    if to > open {
        let client = state.pool.get().await?;
        let rows = client.query("SELECT time, base, quote FROM volume_minute WHERE coin = $1 AND time >= $2 AND time < $3 ORDER BY time", &[&coin.name, &from.max(open), &to]).await?;
        for r in &rows {
            let (base, quote): (Vec<f64>, Vec<f64>) = (r.get(1), r.get(2));
            let row: Vec<f64> = base.into_iter().chain(quote).collect();
            if row.len() == WIDTH {
                out.push((r.get(0), row));
            }
        }
    }
    let summed = sums(&out, p.step, &markets);
    // Kept since the files' first row, or the table's while no day is filed yet.
    let first: Option<i64> = state.pool.get().await?.query_one("SELECT MIN(time) FROM volume_minute WHERE coin = $1", &[&coin.name]).await?.get(0);
    let since = [state.archive.since(&archive::VOLUME, &coin.name), first].into_iter().flatten().min();
    let answer = json!({
        "coin": coin.name,
        "step": p.step,
        "since": since,
        "time": summed.iter().map(|s| s.0).collect::<Vec<_>>(),
        "base": summed.iter().map(|s| s.1).collect::<Vec<_>>(),
        "quote": summed.iter().map(|s| s.2).collect::<Vec<_>>(),
        "venues": summed.iter().map(|s| s.3).collect::<Vec<_>>(),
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

    #[test]
    fn a_minutes_reads_are_spread_over_it_never_past_it() {
        assert_eq!(coin_spacing(9), Duration::from_secs(2), "nine coins: three OKX reads every two seconds");
        assert_eq!(coin_spacing(40), Duration::from_secs(1));
        assert!(coin_spacing(40) * 39 + SETTLE < Duration::from_secs(60));
    }

    #[tokio::test]
    #[ignore = "needs a Postgres at DATABASE_URL"]
    async fn minutes_go_in_at_once_and_a_market_without_a_bar_keeps_its_figure() {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let pool = deadpool_postgres::Config { url: Some(url), ..Default::default() }.create_pool(Some(deadpool_postgres::Runtime::Tokio1), tokio_postgres::NoTls).unwrap();
        let client = pool.get().await.unwrap();
        client.batch_execute(TABLE).await.unwrap();
        const C: &str = "ZZVOLW";
        client.execute("DELETE FROM volume_minute WHERE coin = $1", &[&C]).await.unwrap();
        let row = |v: f64| {
            let mut r = [f64::NAN; WIDTH];
            r[0] = v;
            r[1] = v + 1.0;
            r[Market::ALL.len()] = v * 100.0;
            r
        };
        write_rows(&pool, C, &[(60_000, row(1.0)), (120_000, row(2.0))]).await.unwrap();
        // Read again: the first market answered, the second did not.
        let mut again = row(5.0);
        again[1] = f64::NAN;
        write_rows(&pool, C, &[(120_000, again)]).await.unwrap();
        let got: Vec<(i64, Vec<f64>, Vec<f64>)> = client.query("SELECT time, base, quote FROM volume_minute WHERE coin = $1 ORDER BY time", &[&C]).await.unwrap().iter().map(|r| (r.get(0), r.get(1), r.get(2))).collect();
        client.execute("DELETE FROM volume_minute WHERE coin = $1", &[&C]).await.unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].1[0], got[0].1[1], got[0].2[0]), (1.0, 2.0, 100.0));
        assert_eq!(got[0].1.len(), Market::ALL.len());
        assert_eq!((got[1].1[0], got[1].1[1], got[1].2[0]), (5.0, 3.0, 500.0), "the second market's figure kept");
    }

    fn v(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    fn btc() -> Coin {
        Coin::parse("BTC").unwrap()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6 * b.abs().max(1.0)
    }

    // Captured 2026-12-26, two bars each.
    #[test]
    fn each_market_reads_coins_and_dollars() {
        let cases: [(Market, &str, i64, f64, f64); 12] = [
            (Market::BinanceUsdt, r#"[[1798273920000,"49139.60","49139.60","49133.00","49135.30","28.145",1798273979999,"1382946.79720",785,"12.390","608793.31880","0"]]"#, 1798273920000, 28.145, 1382946.7972),
            (Market::BinanceUsd, r#"[[1798273980000,"49097.0","49097.0","49063.7","49077.6","1081",1798274039999,"2.20242361",52,"207","0.42179348","0"]]"#, 1798273980000, 2.20242361, 108_100.0),
            (Market::BybitUsdt, r#"{"retCode":0,"result":{"list":[["1798273980000","49130.3","49130.3","49100.5","49106.9","15.138","743495.022"],["1798273920000","49131.9","49135.6","49127.9","49130.3","10.548","518239.1782"]]}}"#, 1798273920000, 10.548, 518239.1782),
            (Market::BybitUsd, r#"{"retCode":0,"result":{"list":[["1798273980000","49096.5","49096.5","49062.2","49075.5","9373","0.19102286"]]}}"#, 1798273980000, 0.19102286, 9373.0),
            (Market::OkxUsdt, r#"{"code":"0","data":[["1798274040000","49108.5","49108.6","49083","49083","2592.86","25.9286","1272993.80462","1"]]}"#, 1798274040000, 25.9286, 1272993.80462),
            (Market::OkxUsd, r#"{"code":"0","data":[["1798274040000","49071.6","49071.6","49048.7","49048.7","60.1","0.1222","6010","1"]]}"#, 1798274040000, 0.1222, 6010.0),
            (Market::DeribitUsd, r#"{"result":{"volume":[16.58546303,21.3347354],"ticks":[1798273920000,1798273980000],"status":"ok","cost":[814890.0,1047800.0]}}"#, 1798273920000, 16.58546303, 814890.0),
            (Market::HyperliquidUsd, r#"[{"t":1798273920000,"T":1798273979999,"s":"BTC","i":"1m","o":"49140.0","c":"49140.0","h":"49145.0","l":"49140.0","v":"4.19175","n":111}]"#, 1798273920000, 4.19175, 4.19175 * (49145.0 + 49140.0 + 49140.0) / 3.0),
            (Market::BinanceSpot, r#"[[1798273920000,"49160.80000000","49165.72000000","49160.80000000","49160.80000000","1.98490000",1798273979999,"97585.91951750",472,"0.62475000","30715.60329630","0"]]"#, 1798273920000, 1.9849, 97585.9195175),
            (Market::CoinbaseSpot, r#"[[1798274040,49078.3,49096.16,49096.15,49082.13,0.21241952],[1798273980,49087.43,49118.7,49118.7,49096.16,1.93461575]]"#, 1798273980000, 1.93461575, 1.93461575 * (49118.7 + 49087.43 + 49096.16) / 3.0),
            (Market::BybitSpot, r#"{"retCode":0,"result":{"list":[["1798273980000","49155.6","49155.6","49125.4","49133.8","8.41435","413461.4848881"]]}}"#, 1798273980000, 8.41435, 413461.4848881),
            (Market::OkxSpot, r#"{"code":"0","data":[["1798274040000","49136.4","49136.5","49112.5","49112.5","0.20162934","9904.387101575","9904.387101575","1"]]}"#, 1798274040000, 0.20162934, 9904.387101575),
        ];
        for (market, body, time, base, quote) in cases {
            let bars = parse(market, &btc(), &v(body));
            let first = bars.first().unwrap_or_else(|| panic!("{market:?}: no bar"));
            assert_eq!(first.time, time, "{market:?}: oldest first");
            assert!(close(first.base, base) && close(first.quote, quote), "{market:?}: {first:?}");
        }
    }

    #[test]
    fn a_thousand_coin_chart_counts_thousands_where_the_market_counts_single_coins() {
        let pepe = Coin::parse("1000PEPE").unwrap();
        let spot = parse(Market::BinanceSpot, &pepe, &v(r#"[[1,"0","0","0","0","5000000",2,"60",0,"0","0","0"]]"#));
        assert!(close(spot[0].base, 5000.0) && close(spot[0].quote, 60.0));
        let perp = parse(Market::BinanceUsdt, &pepe, &v(r#"[[1,"0","0","0","0","5000",2,"60",0,"0","0","0"]]"#));
        assert!(close(perp[0].base, 5000.0), "1000PEPEUSDT counts thousands already");
        assert_eq!(ask(Market::BinanceUsd, &pepe, MINUTE, 0, HOUR), None, "no coin-margined thousand-coin contract");
        assert_eq!(ask(Market::DeribitUsd, &Coin::parse("SOL").unwrap(), MINUTE, 0, HOUR), None, "Deribit's dollar perpetuals are BTC and ETH");
    }

    #[test]
    fn a_refused_or_broken_answer_is_no_bars() {
        assert!(parse(Market::BybitUsdt, &btc(), &v(r#"{"retCode":10001,"retMsg":"params error"}"#)).is_empty());
        assert!(parse(Market::BinanceUsdt, &btc(), &v(r#"{"code":-1121,"msg":"Invalid symbol."}"#)).is_empty());
        assert!(parse(Market::BinanceUsdt, &btc(), &v(r#"[[1,"0","0","0","0","NaN",2,"5",0]]"#)).is_empty(), "a bar without a finite figure is left out");
    }

    #[test]
    fn requests_ask_for_a_page_from_the_start() {
        let Some(Ask::Get(url)) = ask(Market::OkxUsd, &btc(), MINUTE, 60_000, i64::MAX) else { panic!() };
        assert!(url.ends_with("instId=BTC-USD-SWAP&bar=1m&after=6060000&before=59999&limit=100"), "{url}");
        let Some(Ask::Get(url)) = ask(Market::CoinbaseSpot, &btc(), HOUR, 3_600_000, i64::MAX) else { panic!() };
        assert!(url.ends_with("BTC-USD/candles?granularity=3600&start=3600&end=1083599"), "{url}");
        let Some(Ask::Post(body)) = ask(Market::HyperliquidUsd, &btc(), MINUTE, 0, i64::MAX) else { panic!() };
        assert_eq!(body["req"]["endTime"], 5000 * MINUTE - 1);
        // The minute's read asks for its three bars only: Hyperliquid counts the span, Binance the limit.
        let Some(Ask::Post(body)) = ask(Market::HyperliquidUsd, &btc(), MINUTE, 0, 3 * MINUTE) else { panic!() };
        assert_eq!(body["req"]["endTime"], 3 * MINUTE - 1);
        let Some(Ask::Get(url)) = ask(Market::BinanceUsdt, &btc(), MINUTE, 0, 3 * MINUTE) else { panic!() };
        assert!(url.ends_with("startTime=0&endTime=179999&limit=3"), "{url}");
        let Some(Ask::Get(url)) = ask(Market::OkxSpot, &btc(), MINUTE, 0, 3 * MINUTE) else { panic!() };
        assert!(url.ends_with("after=180000&before=-1&limit=3"), "{url}");
    }

    #[test]
    fn a_market_not_listing_the_coin_is_a_whole_answer_of_nothing() {
        assert!(not_listed(r#"400 Bad Request: {"code":-1121,"msg":"Invalid symbol."}"#), "Binance");
        assert!(not_listed(r#"404 Not Found: {"message":"NotFound"}"#), "Coinbase");
        assert!(not_listed("500 Internal Server Error: null"), "Hyperliquid");
        assert!(!not_listed("429 Too Many Requests: slow down") && !not_listed("418 I'm a teapot: banned") && !not_listed("403 Forbidden: waf"));
        assert!(!not_listed("502 Bad Gateway: <html>") && !not_listed("error sending request"));
        // A history refused after a page came is broken off, not unlisted.
        assert!(unlisted("500 Internal Server Error: null", 0) && !unlisted("500 Internal Server Error: null", 2));
    }

    #[test]
    fn a_quiet_minute_on_a_market_that_leaves_it_out_is_zero_after_its_first_bar() {
        let bar = |time, base| Bar { time, base, quote: base * 2.0 };
        let got = sparse(Market::HyperliquidUsd, vec![bar(2 * MINUTE, 1.0), bar(4 * MINUTE, 3.0)], MINUTE, None, 6 * MINUTE + 30_000);
        assert_eq!(got.iter().map(|b| (b.time / MINUTE, b.base)).collect::<Vec<_>>(), vec![(2, 1.0), (3, 0.0), (4, 3.0), (5, 0.0)], "before its first bar unknown, the forming minute left open");
        assert_eq!(sparse(Market::CoinbaseSpot, vec![], MINUTE, None, 6 * MINUTE), vec![], "nothing answered is nothing known");
        let quiet = sparse(Market::CoinbaseSpot, vec![], MINUTE, Some(3 * MINUTE), 5 * MINUTE + 1);
        assert_eq!(quiet.iter().map(|b| (b.time / MINUTE, b.base)).collect::<Vec<_>>(), vec![(3, 0.0), (4, 0.0)], "the last minutes asked, answered without a trade");
        let dense = vec![bar(0, 1.0), bar(2 * MINUTE, 1.0)];
        assert_eq!(sparse(Market::BinanceUsdt, dense.clone(), MINUTE, Some(0), 6 * MINUTE), dense, "Binance lists every minute, a gap there is not a quiet minute");
    }

    #[test]
    fn a_request_held_back_waits_as_long_as_the_limits_say() {
        assert_eq!(held_for("hyperliquid held back for 9 s to stay inside its limits"), Some(Duration::from_secs(10)));
        assert_eq!(held_for("429 Too Many Requests: slow down"), None);
    }

    #[test]
    fn an_hour_kept_is_never_shown_as_one_fifteen_minute_step() {
        let kept = vec![(0, HOUR, vec![4.0; WIDTH]), (HOUR, MINUTE, vec![1.0; WIDTH]), (HOUR + MINUTE, MINUTE, vec![2.0; WIDTH])];
        let one = [Market::ALL[0]];
        let quarter = sums(&rows_for(&kept, 15 * MINUTE), 15 * MINUTE, &one);
        assert_eq!(quarter.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(), vec![(HOUR, 3.0)], "the hour left out: a gap, not four quarters in one");
        let hours = sums(&rows_for(&kept, HOUR), HOUR, &one);
        assert_eq!(hours.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(), vec![(0, 4.0), (HOUR, 3.0)]);
    }

    #[test]
    fn steps_sum_the_chosen_markets_and_count_them_never_a_missing_one_as_zero() {
        let n = Market::ALL.len();
        let mut row = vec![f64::NAN; WIDTH];
        row[Market::BinanceUsdt.column()] = 2.0;
        row[Market::BinanceUsdt.column() + n] = 200.0;
        row[Market::OkxUsd.column()] = 1.0;
        row[Market::OkxUsd.column() + n] = 100.0;
        let rows = vec![(0, row), (60_000, vec![f64::NAN; WIDTH])];
        let got = sums(&rows, MINUTE, &[Market::BinanceUsdt, Market::BybitUsdt, Market::OkxUsd]);
        assert_eq!(got, vec![(0, 3.0, 300.0, 2)], "Bybit had no bar: two markets counted, the empty step left out");
        let spot = sums(&rows, MINUTE, &[Market::BinanceSpot]);
        assert!(spot.is_empty());
    }

    #[test]
    fn a_market_missing_for_some_minutes_of_a_step_counts_the_step_short() {
        let n = Market::ALL.len();
        let minute = |okx: bool| {
            let mut row = vec![f64::NAN; WIDTH];
            row[Market::BinanceUsdt.column()] = 2.0;
            row[Market::BinanceUsdt.column() + n] = 200.0;
            if okx {
                row[Market::OkxUsdt.column()] = 1.0;
                row[Market::OkxUsdt.column() + n] = 100.0;
            }
            row
        };
        // OKX answered the quarter's first minute, then not for the next two.
        let rows = vec![(0, minute(true)), (MINUTE, minute(false)), (2 * MINUTE, minute(false)), (15 * MINUTE, minute(true))];
        let got = sums(&rows, 15 * MINUTE, &[Market::BinanceUsdt, Market::OkxUsdt]);
        assert_eq!(got, vec![(0, 7.0, 700.0, 1), (15 * MINUTE, 3.0, 300.0, 2)], "the quarter with OKX away counts one market, not two");
    }

    #[test]
    fn bars_of_several_markets_become_rows_of_every_column() {
        let r = rows(&[(Market::BybitUsd, vec![Bar { time: 60_000, base: 1.0, quote: 50.0 }]), (Market::OkxSpot, vec![Bar { time: 0, base: 2.0, quote: 9.0 }, Bar { time: 60_000, base: 3.0, quote: 7.0 }])]);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].0, 0);
        assert!(r[0].1[Market::BybitUsd.column()].is_nan());
        assert_eq!((r[1].1[Market::BybitUsd.column()], r[1].1[Market::OkxSpot.column() + Market::ALL.len()]), (1.0, 7.0));
    }
}
