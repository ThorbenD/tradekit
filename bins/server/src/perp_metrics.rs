// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

//! Premium and funding per venue, as Velo shows them: each of Velo's eight
//! perpetuals' mark and index price and running funding rate, kept a minute at
//! a time, and summed up only when a chart asks, over the venues it wants.
//!
//! Most of the readings come for free: the open interest recorder reads Bybit's
//! tickers, Binance's coin-margined premium index, Deribit's book summary and
//! Hyperliquid's contexts every 15 s anyway, and hands each answer on here
//! (`seen`). Only Binance's tether premium index and OKX's mark, index and
//! funding are asked for by this module, per coin, at the same pace (OKX's
//! marks for every swap in one answer, its funding every two minutes: it moves slowly).
//!
//! Each minute keeps, per venue, the minute's average and last premium
//! (`(mark − index) / index`, percent), the average and last funding rate in
//! percent per hour (any venue's own period put in hours' terms), the last
//! index price (for the premium in dollars) and how many readings it holds; a
//! row backfilled from the exchanges' price bars holds none. Closed days go to
//! the metric files (archive.rs) in two kinds, the averages and the lasts; the
//! table holds the open ones. The table is the fork's own and made here, not
//! in `migrations/`, so upstream's migrations stay in their order.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use tradoor_codec::Series;

use crate::api::{ApiError, ApiResult, AppState};
use crate::archive::{self, Fold, DAY, HOUR, MINUTE};
use crate::liquidations::now_ms;
use crate::open_interest::{self as oi, Coin, Http, OiVenue};
use crate::predicted;

/// Velo's eight perpetuals, in the order of the stored columns.
pub const VENUES: [OiVenue; 8] = [OiVenue::BinanceUsdt, OiVenue::BybitUsdt, OiVenue::OkxUsdt, OiVenue::Deribit, OiVenue::Hyperliquid, OiVenue::BinanceUsd, OiVenue::BybitUsd, OiVenue::OkxUsd];
const N: usize = VENUES.len();

/// The averages filed: premium, then funding, each venue's.
pub const AVG_SCALES: [u8; 2 * N] = [6, 6, 6, 6, 6, 6, 6, 6, 8, 8, 8, 8, 8, 8, 8, 8];
/// The lasts filed: premium, funding, then index price, each venue's.
pub const LAST_SCALES: [u8; 3 * N] = [6, 6, 6, 6, 6, 6, 6, 6, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8];

fn column(venue: OiVenue) -> Option<usize> {
    VENUES.iter().position(|v| *v == venue)
}

const BINANCE_COIN: &str = "https://dapi.binance.com";

// ---------------------------------------------------------------- readings

/// One venue's reading: mark and index price in dollars for one coin of the
/// chart, and the running funding rate (a fraction) for its own period.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub mark: f64,
    pub index: f64,
    pub funding: f64,
    pub interval_h: f64,
}

impl Reading {
    /// None where a price is missing, zero or not a number: no premium from it.
    fn checked(self) -> Option<Self> {
        (self.mark.is_finite() && self.index.is_finite() && self.mark > 0.0 && self.index > 0.0).then_some(self)
    }

    pub fn premium(&self) -> f64 {
        (self.mark - self.index) / self.index * 100.0
    }

    /// Percent per hour; NaN where the venue gave no rate.
    pub fn funding_per_hour(&self) -> f64 {
        per_hours(self.funding, self.interval_h, 1.0).unwrap_or(f64::NAN)
    }
}

/// A rate for a period of `interval_h` hours, in percent per `hours` hours.
pub fn per_hours(rate: f64, interval_h: f64, hours: f64) -> Option<f64> {
    (rate.is_finite() && interval_h > 0.0 && hours > 0.0).then(|| rate / interval_h * hours * 100.0)
}

fn num(v: &Value) -> f64 {
    v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_f64()).filter(|n: &f64| n.is_finite()).unwrap_or(f64::NAN)
}

fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}

/// Binance's `premiumIndex`, tether (an object) or coin-margined (a list of one).
pub fn parse_binance(v: &Value, interval_h: f64) -> Option<Reading> {
    let o = if v.is_array() { &v[0] } else { v };
    Reading { mark: num(&o["markPrice"]), index: num(&o["indexPrice"]), funding: num(&o["lastFundingRate"]), interval_h }.checked()
}

/// Bybit's `tickers`, linear or inverse.
pub fn parse_bybit(v: &Value) -> Option<Reading> {
    if v["retCode"] != 0 {
        return None;
    }
    let t = &v["result"]["list"][0];
    let interval_h = num(&t["fundingIntervalHour"]);
    Reading { mark: num(&t["markPrice"]), index: num(&t["indexPrice"]), funding: num(&t["fundingRate"]), interval_h: if interval_h > 0.0 { interval_h } else { 8.0 } }.checked()
}

/// OKX's funding rate and the length of its period, from the period's ends.
pub fn parse_okx_funding(v: &Value) -> Option<(f64, f64)> {
    let d = &v["data"][0];
    let rate = num(&d["fundingRate"]);
    let hours = match (int(&d["fundingTime"]), int(&d["prevFundingTime"])) {
        (Some(next), Some(prev)) if next > prev => ((next - prev) as f64 / HOUR as f64).round().max(1.0),
        _ => 8.0,
    };
    rate.is_finite().then_some((rate, hours))
}

/// OKX's `mark-price?instType=SWAP`: every swap's mark in one answer, by `instId`.
pub fn okx_marks(v: &Value) -> HashMap<String, f64> {
    v["data"].as_array().into_iter().flatten().filter_map(|m| Some((m["instId"].as_str()?.to_string(), m["markPx"].as_str()?.parse::<f64>().ok().filter(|p| p.is_finite())?))).collect()
}

/// A swap's mark from `okx_marks`, its `index-tickers`, and the funding last read.
pub fn parse_okx(mark: Option<f64>, index: &Value, funding: Option<(f64, f64)>) -> Option<Reading> {
    let (rate, interval_h) = funding.unwrap_or((f64::NAN, 8.0));
    Reading { mark: mark?, index: num(&index["data"][0]["idxPx"]), funding: rate, interval_h }.checked()
}

/// Deribit's book summary: the perpetual's index is its estimated delivery
/// price, and its funding comes in eight hours' terms.
pub fn parse_deribit(v: &Value) -> Option<Reading> {
    let r = if v["result"].is_array() { &v["result"][0] } else { &v["result"] };
    Reading { mark: num(&r["mark_price"]), index: num(&r["estimated_delivery_price"]), funding: num(&r["funding_8h"]), interval_h: 8.0 }.checked()
}

/// Hyperliquid's `metaAndAssetCtxs`: the oracle price is its index, funding is hourly.
pub fn parse_hyperliquid(v: &Value, name: &str) -> Option<Reading> {
    let i = v[0]["universe"].as_array()?.iter().position(|u| u["name"] == name)?;
    let c = &v[1][i];
    Reading { mark: num(&c["markPx"]), index: num(&c["oraclePx"]), funding: num(&c["funding"]), interval_h: 1.0 }.checked()
}

// ---------------------------------------------------------------- minutes

/// One venue's readings in one minute.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MinuteAcc {
    samples: u32,
    premium_sum: f64,
    premium_last: f64,
    funding_sum: f64,
    funding_n: u32,
    funding_last: f64,
    index_last: f64,
}

/// What a minute keeps of a venue: premium average and last, funding average
/// and last (percent per hour), last index, readings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub premium_avg: f64,
    pub premium_last: f64,
    pub funding_avg: f64,
    pub funding_last: f64,
    pub index_last: f64,
    pub samples: u32,
}

impl MinuteAcc {
    pub fn add(&mut self, r: &Reading) {
        let p = r.premium();
        self.samples += 1;
        self.premium_sum += p;
        self.premium_last = p;
        self.index_last = r.index;
        let f = r.funding_per_hour();
        if f.is_finite() {
            self.funding_sum += f;
            self.funding_n += 1;
            self.funding_last = f;
        }
    }

    pub fn row(&self) -> Option<Row> {
        (self.samples > 0).then(|| Row {
            premium_avg: self.premium_sum / self.samples as f64,
            premium_last: self.premium_last,
            funding_avg: if self.funding_n > 0 { self.funding_sum / self.funding_n as f64 } else { f64::NAN },
            funding_last: if self.funding_n > 0 { self.funding_last } else { f64::NAN },
            index_last: self.index_last,
            samples: self.samples,
        })
    }
}

/// The minutes being gathered, per coin and minute, each venue's.
static LIVE: Mutex<BTreeMap<(String, i64), [MinuteAcc; N]>> = Mutex::new(BTreeMap::new());
/// Coins a reading is kept for: the open interest recorder's, set by the recorder.
static KEPT: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// A reading of `venue` for `coin` now; ignored outside Velo's eight and the coins kept.
pub fn seen(coin: &str, venue: OiVenue, reading: Option<Reading>) {
    seen_at(coin, venue, reading, now_ms());
}

fn seen_at(coin: &str, venue: OiVenue, reading: Option<Reading>, at: i64) {
    let (Some(c), Some(r)) = (column(venue), reading) else { return };
    if !KEPT.lock().is_ok_and(|k| k.as_ref().is_some_and(|k| k.contains(coin))) {
        return;
    }
    if let Ok(mut live) = LIVE.lock() {
        live.entry((coin.to_string(), at - at.rem_euclid(MINUTE))).or_insert([MinuteAcc::default(); N])[c].add(&r);
    }
}

/// Hyperliquid's one answer for every coin, read by the open interest recorder.
pub fn seen_hyperliquid(coins: &[String], v: &Value) {
    for name in coins {
        if let Some(hl) = Coin::parse(name).and_then(|c| c.hyperliquid()) {
            seen(name, OiVenue::Hyperliquid, parse_hyperliquid(v, &hl));
        }
    }
}

/// The minutes gathered so far as rows to write, and those before `now`'s minute taken out.
fn take(now: i64) -> Vec<(String, i64, [Option<Row>; N])> {
    let minute = now - now.rem_euclid(MINUTE);
    let Ok(mut live) = LIVE.lock() else { return Vec::new() };
    let out = live.iter().map(|((coin, t), accs)| (coin.clone(), *t, accs.map(|a| a.row()))).collect();
    live.retain(|(_, t), _| *t >= minute);
    out
}

// ---------------------------------------------------------------- table

pub(crate) const TABLE: &str = "CREATE TABLE IF NOT EXISTS perp_minute (
    coin         TEXT               NOT NULL CHECK (coin ~ '^[A-Z0-9]{1,20}$'),
    time         BIGINT             NOT NULL,
    premium_avg  DOUBLE PRECISION[] NOT NULL,
    premium_last DOUBLE PRECISION[] NOT NULL,
    funding_avg  DOUBLE PRECISION[] NOT NULL,
    funding_last DOUBLE PRECISION[] NOT NULL,
    index_last   DOUBLE PRECISION[] NOT NULL,
    samples      DOUBLE PRECISION[] NOT NULL,
    PRIMARY KEY (coin, time)
);
CREATE INDEX IF NOT EXISTS perp_minute_time_idx ON perp_minute (time);";

/// A day of averages for archive.rs: each venue's premium, then its funding.
pub const DAY_QUERY_AVG: &str = "SELECT coin, time, premium_avg[1], premium_avg[2], premium_avg[3], premium_avg[4], premium_avg[5], premium_avg[6], premium_avg[7], premium_avg[8], funding_avg[1], funding_avg[2], funding_avg[3], funding_avg[4], funding_avg[5], funding_avg[6], funding_avg[7], funding_avg[8] FROM perp_minute WHERE time >= $1 AND time < $2 ORDER BY coin, time";

/// A day of lasts for archive.rs: premium, funding, index.
pub const DAY_QUERY_LAST: &str = "SELECT coin, time, premium_last[1], premium_last[2], premium_last[3], premium_last[4], premium_last[5], premium_last[6], premium_last[7], premium_last[8], funding_last[1], funding_last[2], funding_last[3], funding_last[4], funding_last[5], funding_last[6], funding_last[7], funding_last[8], index_last[1], index_last[2], index_last[3], index_last[4], index_last[5], index_last[6], index_last[7], index_last[8] FROM perp_minute WHERE time >= $1 AND time < $2 ORDER BY coin, time";

/// Keeps each venue's old figure where the new row has none.
const MERGE: &str = "INSERT INTO perp_minute (coin, time, premium_avg, premium_last, funding_avg, funding_last, index_last, samples)
     SELECT c, t, pa, pl, fa, fl, il, s FROM UNNEST($1::text[], $2::int8[]) WITH ORDINALITY AS u(c, t, i)
     CROSS JOIN LATERAL (SELECT ($3::float8[])[(u.i - 1) * 8 + 1:(u.i) * 8] AS pa, ($4::float8[])[(u.i - 1) * 8 + 1:(u.i) * 8] AS pl,
        ($5::float8[])[(u.i - 1) * 8 + 1:(u.i) * 8] AS fa, ($6::float8[])[(u.i - 1) * 8 + 1:(u.i) * 8] AS fl,
        ($7::float8[])[(u.i - 1) * 8 + 1:(u.i) * 8] AS il, ($8::float8[])[(u.i - 1) * 8 + 1:(u.i) * 8] AS s) x
     ON CONFLICT (coin, time) DO UPDATE SET
       premium_avg = ARRAY(SELECT CASE WHEN n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.premium_avg, perp_minute.premium_avg) AS z(n, o)),
       premium_last = ARRAY(SELECT CASE WHEN n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.premium_last, perp_minute.premium_last) AS z(n, o)),
       funding_avg = ARRAY(SELECT CASE WHEN n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.funding_avg, perp_minute.funding_avg) AS z(n, o)),
       funding_last = ARRAY(SELECT CASE WHEN n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.funding_last, perp_minute.funding_last) AS z(n, o)),
       index_last = ARRAY(SELECT CASE WHEN n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.index_last, perp_minute.index_last) AS z(n, o)),
       samples = ARRAY(SELECT CASE WHEN n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.samples, perp_minute.samples) AS z(n, o))";

/// Rows in one statement: each coin-minute's eight venues, NaN where a venue had none.
pub(crate) async fn write(pool: &deadpool_postgres::Pool, rows: &[(String, i64, [Option<Row>; N])]) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    let coins: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    let times: Vec<i64> = rows.iter().map(|r| r.1).collect();
    let flat = |f: fn(&Row) -> f64| -> Vec<f64> { rows.iter().flat_map(|r| r.2.iter().map(move |v| v.as_ref().map_or(f64::NAN, f))).collect() };
    let (pa, pl, fa, fl, il, s) = (flat(|r| r.premium_avg), flat(|r| r.premium_last), flat(|r| r.funding_avg), flat(|r| r.funding_last), flat(|r| r.index_last), flat(|r| r.samples as f64));
    let client = pool.get().await.map_err(|e| e.to_string())?;
    client.execute(MERGE, &[&coins, &times, &pa, &pl, &fa, &fl, &il, &s]).await.map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------- recorder

/// How often this module's own venues are read; the open interest recorder reads the rest as often.
const POLL: Duration = Duration::from_secs(15);

/// Between one OKX index read of a poll and the next: OKX counts twenty a two seconds
/// an endpoint, so never a burst, yet close behind the marks read just before them,
/// as a premium pairs the two: the `k`th read (from 0) waits `k` of these.
const OKX_SPACING: Duration = Duration::from_millis(120);

/// How long after the poll's marks the `k`th OKX index read goes out.
fn okx_wait(k: u32) -> Duration {
    OKX_SPACING * k
}
/// OKX's funding is read every this many polls: it moves slowly, and each read is a request a swap.
const FUNDING_EVERY: u64 = 8;
/// OKX's funding last read stands for this long: five reads missed, and the rate is no longer the venue's.
const OKX_FUNDING_FOR: i64 = 10 * MINUTE;

/// OKX's funding rate, period in hours, and when it was read.
type OkxFunding = (f64, f64, i64);

/// OKX's funding as last read at `read_at`, if still fresh at `now`.
fn okx_funding_at(last: Option<OkxFunding>, now: i64) -> Option<(f64, f64)> {
    last.filter(|(_, _, read_at)| now - read_at <= OKX_FUNDING_FOR).map(|(rate, hours, _)| (rate, hours))
}
/// A venue that does not list a coin is asked again after this long.
const UNLISTED_FOR: Duration = Duration::from_secs(3_600);

pub struct Recorder {
    pool: deadpool_postgres::Pool,
    http: Http,
    /// Catch-ups and backfills: within a backfill's share of each exchange.
    history: Http,
    /// The coins recorded: the server's configured list, not every coin a chart asked for,
    /// so the load on the exchanges is what that list makes it.
    coins: Vec<String>,
    archive: Arc<archive::Archive>,
    /// OKX's funding last read, per coin and venue: rate, period, and when read.
    okx_funding: Mutex<HashMap<(String, OiVenue), OkxFunding>>,
    /// Binance's tether symbols whose funding period is not eight hours.
    binance_periods: Mutex<HashMap<String, f64>>,
    unlisted: crate::unlisted::Unlisted<(String, OiVenue)>,
}

/// Whether an exchange's refusal says it does not list the coin. Hyperliquid
/// answers a coin it does not have with a 500 and a bare `null`.
fn not_listed(error: &str) -> bool {
    error.starts_with("400 ") || error.starts_with("404 ") || (error.starts_with("500 ") && error.ends_with(": null"))
}

/// A history the exchange does not have: refused as unlisted on its first page.
/// The same answer after `pages` were read is a read that broke off.
fn unlisted(error: &str, pages: usize) -> bool {
    pages == 0 && not_listed(error)
}

impl Recorder {
    /// Before the archive starts: it holds the kinds' days open until the catch-up is in.
    pub async fn start(pool: deadpool_postgres::Pool, coins: Vec<String>, archive: Arc<archive::Archive>, doh: &Arc<crate::dns::Doh>) -> anyhow::Result<Arc<Self>> {
        pool.get().await?.batch_execute(TABLE).await?;
        let holding = archive.hold_while(&[&archive::PERP_AVG, &archive::PERP_LAST]);
        let recorder = Arc::new(Self {
            pool,
            http: Http::new(doh)?,
            history: Http::history(doh)?,
            coins,
            archive,
            okx_funding: Mutex::new(HashMap::new()),
            binance_periods: Mutex::new(HashMap::new()),
            unlisted: crate::unlisted::Unlisted::new(UNLISTED_FOR),
        });
        tokio::spawn(recorder.clone().poll());
        tokio::spawn(recorder.clone().fill(holding));
        tokio::spawn(recorder.clone().trim());
        crate::funding_check::Check::start(recorder.pool.clone(), recorder.coins.clone(), doh)?;
        Ok(recorder)
    }

    pub fn coins(&self) -> Vec<String> {
        self.coins.clone()
    }

    fn skipped(&self, coin: &str, venue: OiVenue) -> bool {
        self.unlisted.skipped(&(coin.to_string(), venue))
    }

    fn mark_unlisted(&self, coin: &str, venue: OiVenue) {
        self.unlisted.refused((coin.to_string(), venue));
    }

    async fn poll(self: Arc<Self>) {
        let mut every = tokio::time::interval(POLL);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut tick: u64 = 0;
        loop {
            every.tick().await;
            let coins = self.coins();
            if let Ok(mut kept) = KEPT.lock() {
                *kept = Some(coins.iter().cloned().collect());
            }
            if tick.is_multiple_of(240)
                && let Ok(v) = self.http.get(&format!("{}/fapi/v1/fundingInfo", oi::BINANCE)).await
                    && let Ok(mut p) = self.binance_periods.lock() {
                        *p = crate::funding::parse_binance_periods(&v);
                    }
            // Every OKX swap's mark in one request; only the index is asked for a coin at a time.
            let marks: Arc<HashMap<String, f64>> = Arc::new(match self.http.get(&format!("{}/api/v5/public/mark-price?instType=SWAP", oi::OKX)).await {
                Ok(v) => okx_marks(&v),
                Err(e) => {
                    tracing::debug!(error = %e, "OKX marks not read");
                    HashMap::new()
                }
            });
            let mut reads = tokio::task::JoinSet::new();
            let mut okx_at = 0;
            for name in &coins {
                let Some(coin) = Coin::parse(name) else { continue };
                for venue in [OiVenue::BinanceUsdt, OiVenue::OkxUsdt, OiVenue::OkxUsd] {
                    if self.skipped(name, venue) || (venue == OiVenue::OkxUsd && coin.mult != 1.0) {
                        continue;
                    }
                    // OKX counts twenty a two seconds an endpoint: its index reads 120 ms apart, close behind the marks.
                    let wait = if venue == OiVenue::BinanceUsdt { Duration::ZERO } else { okx_at += 1; okx_wait(okx_at - 1) };
                    let (me, coin, marks) = (self.clone(), coin.clone(), marks.clone());
                    let funding = tick.is_multiple_of(FUNDING_EVERY);
                    reads.spawn(async move {
                        tokio::time::sleep(wait).await;
                        me.read(venue, &coin, funding, &marks).await
                    });
                }
            }
            while reads.join_next().await.is_some() {}
            if let Err(e) = write(&self.pool, &take(now_ms())).await {
                tracing::error!(error = %e, "writing perp metrics");
            }
            tick += 1;
        }
    }

    /// One of this module's own venues, into the minute.
    async fn read(&self, venue: OiVenue, coin: &Coin, funding: bool, marks: &HashMap<String, f64>) {
        let name = &coin.name;
        let result: Result<Option<Reading>, String> = async {
            Ok(match venue {
                OiVenue::BinanceUsdt => {
                    let symbol = format!("{name}USDT");
                    let hours = self.binance_periods.lock().ok().and_then(|p| p.get(&symbol).copied()).unwrap_or(8.0);
                    parse_binance(&self.http.get(&format!("{}/fapi/v1/premiumIndex?symbol={symbol}", oi::BINANCE)).await?, hours)
                }
                _ => {
                    let inst = if venue == OiVenue::OkxUsdt { format!("{}-USDT", coin.bare) } else { format!("{}-USD", coin.bare) };
                    if funding {
                        let v = self.http.get(&format!("{}/api/v5/public/funding-rate?instId={inst}-SWAP", oi::OKX)).await?;
                        if let (Some(f), Ok(mut all)) = (parse_okx_funding(&v), self.okx_funding.lock()) {
                            all.insert((name.clone(), venue), (f.0, f.1, now_ms()));
                        }
                    }
                    // A swap missing from a whole answer is not listed; no answer at all says nothing.
                    let Some(&mark) = marks.get(&format!("{inst}-SWAP")) else {
                        return if marks.is_empty() { Err("OKX marks not read".to_string()) } else { Ok(None) };
                    };
                    let index = self.http.get(&format!("{}/api/v5/market/index-tickers?instId={inst}", oi::OKX)).await?;
                    let f = okx_funding_at(self.okx_funding.lock().ok().and_then(|all| all.get(&(name.clone(), venue)).copied()), now_ms());
                    // OKX counts a thousand-coin contract's index per single coin.
                    parse_okx(Some(mark), &index, f).map(|r| Reading { mark: r.mark * coin.mult, index: r.index * coin.mult, ..r })
                }
            })
        }
        .await;
        match result {
            Ok(Some(r)) => {
                self.unlisted.answered(&(name.clone(), venue));
                seen(name, venue, Some(r))
            }
            Ok(None) => self.mark_unlisted(name, venue),
            Err(e) if not_listed(&e) => self.mark_unlisted(name, venue),
            Err(e) => tracing::debug!(coin = %name, venue = venue.id(), error = %e, "perp metrics read failed"),
        }
    }

    /// The open stretch: the earliest day not yet in both kinds of files.
    fn open_day(&self) -> i64 {
        let today = now_ms() / DAY * DAY;
        match (self.archive.closed(&archive::PERP_AVG), self.archive.closed(&archive::PERP_LAST)) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => today,
        }
    }

    /// Rows a day closed into both kinds of files no longer need.
    async fn trim(self: Arc<Self>) {
        let mut every = tokio::time::interval(Duration::from_secs(3_600));
        loop {
            every.tick().await;
            if let (Some(a), Some(b)) = (self.archive.closed(&archive::PERP_AVG), self.archive.closed(&archive::PERP_LAST))
                && let Ok(client) = self.pool.get().await
                    && let Err(e) = client.execute("DELETE FROM perp_minute WHERE time < $1", &[&a.min(b)]).await {
                        tracing::error!(error = %e, "trimming perp metrics");
                    }
        }
    }
}

// ---------------------------------------------------------------- sums

/// How the venues are put together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Agg {
    /// Each venue counts the same: Velo's "Average".
    Average,
    /// Each weighed by its open interest (in coins, which for one coin is
    /// dollars to within the venues' price differences).
    OiWeighted,
}

/// The venues' figures in one step put together, and how many counted. A venue
/// with no figure, or (weighed) no open interest, does not count; none → None.
pub fn combine(values: &[f64], weights: Option<&[f64]>) -> Option<(f64, u8)> {
    let (mut sum, mut total, mut n) = (0.0, 0.0, 0u8);
    for (i, v) in values.iter().enumerate() {
        if !v.is_finite() {
            continue;
        }
        let w = match weights {
            Some(w) => w.get(i).copied().filter(|w| w.is_finite() && *w > 0.0),
            None => Some(1.0),
        };
        if let Some(w) = w {
            sum += v * w;
            total += w;
            n += 1;
        }
    }
    (n > 0).then(|| (sum / total, n))
}

/// A step's figures per venue: the average of its minutes and its last.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub time: i64,
    pub avg: [f64; N],
    pub last: [f64; N],
}

/// Each step put together over the venues `pick` (columns), weighed or not:
/// `(time, average view, close view, venues counted in the close)`.
pub fn aggregate(steps: &[Step], pick: &[usize], weights: impl Fn(i64) -> Option<[f64; N]>, agg: Agg) -> Vec<(i64, f64, f64, u8)> {
    steps
        .iter()
        .filter_map(|s| {
            let choose = |a: &[f64; N]| -> [f64; N] {
                let mut out = [f64::NAN; N];
                for &c in pick {
                    out[c] = a[c];
                }
                out
            };
            let w = match agg {
                Agg::Average => None,
                Agg::OiWeighted => Some(weights(s.time).unwrap_or([f64::NAN; N])),
            };
            let close = combine(&choose(&s.last), w.as_ref().map(|w| &w[..]));
            let avg = combine(&choose(&s.avg), w.as_ref().map(|w| &w[..]));
            let (c, n) = close.or(avg.map(|_| (f64::NAN, 0)))?;
            Some((s.time, avg.map_or(f64::NAN, |a| a.0), c, n.max(avg.map_or(0, |a| a.1))))
        })
        .collect()
}

/// Open interest per venue an hour at a time, carried while recent.
pub struct Weights(Vec<(i64, [f64; N])>);

impl Weights {
    pub fn at(&self, t: i64) -> Option<[f64; N]> {
        let i = self.0.partition_point(|(h, _)| *h <= t);
        let mut out = [f64::NAN; N];
        let mut any = false;
        // Each venue's last hour at or before `t`, as long as it is recent.
        for (c, slot) in out.iter_mut().enumerate() {
            if let Some((h, row)) = self.0[..i].iter().rev().find(|(_, r)| r[c].is_finite())
                && t - h <= oi::STALE_MS {
                    *slot = row[c];
                    any = true;
                }
        }
        // Where others weigh, a venue whose open interest is recorded only live (Deribit,
        // Hyperliquid: no history to fill from) weighs over a gap in it, before its first hour or
        // while the server was away, with the next hour it was recorded. What is read reaches
        // from before the hours asked on to now, so this is the same whatever was asked.
        if any {
            for (c, slot) in out.iter_mut().enumerate() {
                if slot.is_nan() && matches!(VENUES[c], OiVenue::Deribit | OiVenue::Hyperliquid)
                    && let Some((_, row)) = self.0[i..].iter().find(|(_, r)| r[c].is_finite()) {
                        *slot = row[c];
                    }
            }
        }
        any.then_some(out)
    }
}

async fn weights(state: &AppState, coin: &str, from: i64, to: i64) -> Result<Weights, ApiError> {
    let from = from - from.rem_euclid(HOUR) - oi::STALE_MS;
    let mut hours: BTreeMap<i64, [f64; N]> = BTreeMap::new();
    let open = state.archive.closed(&archive::OPEN_INTEREST).unwrap_or(i64::MIN);
    if from < open {
        for (t, _, row) in state.archive.read(&archive::OPEN_INTEREST, coin, from, to.min(open), HOUR) {
            let e = hours.entry(t - t.rem_euclid(HOUR)).or_insert([f64::NAN; N]);
            for (c, v) in VENUES.iter().enumerate() {
                if let Some(i) = OiVenue::ALL.iter().position(|x| x == v)
                    && row[i].is_finite() {
                        e[c] = row[i];
                    }
            }
        }
    }
    if to > open {
        let ids: Vec<&str> = VENUES.iter().map(|v| v.id()).collect();
        let client = state.pool.get().await?;
        let rows = client
            .query(
                "SELECT venue, (time / 3600000) * 3600000 AS h, (array_agg(oi ORDER BY time DESC))[1] FROM open_interest
                 WHERE coin = $1 AND time >= $2 AND time < $3 AND venue = ANY($4) GROUP BY venue, h",
                &[&coin, &from.max(open), &to, &ids],
            )
            .await?;
        for r in rows {
            let (venue, h, v): (String, i64, f64) = (r.get(0), r.get(1), r.get(2));
            if let Some(c) = OiVenue::parse(&venue).and_then(column) {
                hours.entry(h).or_insert([f64::NAN; N])[c] = v;
            }
        }
    }
    Ok(Weights(hours.into_iter().collect()))
}

/// What a chart asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Metric {
    /// Percent of the index.
    Premium,
    /// Dollars: the premium of one coin.
    PremiumUsd,
    /// Percent per hour.
    Funding,
}

/// Each step's figures per venue for one metric, from the files and the table.
async fn steps(state: &AppState, recorder: &Recorder, coin: &str, metric: Metric, from: i64, to: i64, step: i64) -> Result<Vec<Step>, ApiError> {
    let open = recorder.open_day();
    // Columns of the averages' and the lasts' rows: premium or funding, and the index.
    let (avg_at, last_at) = match metric {
        Metric::Premium | Metric::PremiumUsd => (0, 0),
        Metric::Funding => (N, N),
    };
    let mut by_time: BTreeMap<i64, Step> = BTreeMap::new();
    let mut put = |t: i64, avg: Option<&[f64]>, last: Option<&[f64]>| {
        let s = by_time.entry(t).or_insert(Step { time: t, avg: [f64::NAN; N], last: [f64::NAN; N] });
        for c in 0..N {
            if let Some(a) = avg {
                s.avg[c] = a[avg_at + c];
            }
            if let Some(l) = last {
                s.last[c] = l[last_at + c];
                if metric == Metric::PremiumUsd {
                    // Percent of the index, as dollars of one coin.
                    let index = l[2 * N + c];
                    s.last[c] = s.last[c] / 100.0 * index;
                }
            }
        }
    };
    let usd = |avg: &mut Vec<(i64, Vec<f64>)>, last: &[(i64, Vec<f64>)]| {
        if metric != Metric::PremiumUsd {
            return;
        }
        let index: HashMap<i64, &Vec<f64>> = last.iter().map(|(t, r)| (*t, r)).collect();
        for (t, row) in avg.iter_mut() {
            for c in 0..N {
                row[c] = index.get(t).map_or(f64::NAN, |l| row[c] / 100.0 * l[2 * N + c]);
            }
        }
    };
    if from < open {
        let end = to.min(open);
        let mut avg = archive::buckets(&no_longer(state.archive.read(&archive::PERP_AVG, coin, from, end, step), step), step, 2 * N, Fold::Mean);
        let last = archive::buckets(&no_longer(state.archive.read(&archive::PERP_LAST, coin, from, end, step), step), step, 3 * N, Fold::Last);
        usd(&mut avg, &last);
        for (t, r) in &avg {
            put(*t, Some(r), None);
        }
        for (t, r) in &last {
            put(*t, None, Some(r));
        }
    }
    if to > open {
        let client = state.pool.get().await?;
        let rows = client
            .query("SELECT time, premium_avg, funding_avg, premium_last, funding_last, index_last FROM perp_minute WHERE coin = $1 AND time >= $2 AND time < $3 ORDER BY time", &[&coin, &from.max(open), &to])
            .await?;
        let mut avg = Series::empty(MINUTE, &AVG_SCALES);
        let mut last = Series::empty(MINUTE, &LAST_SCALES);
        for r in &rows {
            let parts: Vec<Vec<f64>> = (1..6).map(|i| r.get::<_, Vec<f64>>(i)).collect();
            if parts.iter().all(|p| p.len() == N) {
                avg.push(r.get(0), &[&parts[0][..], &parts[1][..]].concat());
                last.push(r.get(0), &[&parts[2][..], &parts[3][..], &parts[4][..]].concat());
            }
        }
        let fold = |s: &Series, how| {
            let f = archive::fold(s, step, how);
            (0..f.len()).map(|i| (f.time[i], f.row(i))).collect::<Vec<_>>()
        };
        let mut avg = fold(&avg, Fold::Mean);
        let last = fold(&last, Fold::Last);
        usd(&mut avg, &last);
        for (t, r) in &avg {
            put(*t, Some(r), None);
        }
        for (t, r) in &last {
            put(*t, None, Some(r));
        }
    }
    Ok(by_time.into_values().collect())
}

// ---------------------------------------------------------------- backfill

/// How far back a coin is filled at a minute, and at an hour.
const BACKFILL_MINUTES_MS: i64 = 16 * DAY;
const BACKFILL_HOURS_MS: i64 = 400 * DAY;
/// Between pages, to stay well under every exchange's limits.
const PAGE_PAUSE: Duration = Duration::from_millis(250);
const PAGE_TRIES: u32 = 5;

#[derive(Clone, Copy, PartialEq)]
enum Price {
    Mark,
    Index,
}

/// Bars of one price per request.
fn page(venue: OiVenue) -> i64 {
    match venue {
        OiVenue::BinanceUsdt | OiVenue::BinanceUsd => 1500,
        OiVenue::BybitUsdt | OiVenue::BybitUsd => 1000,
        _ => 100,
    }
}

/// A page of mark or index bars of `step` from `from`; None where the venue keeps none.
fn price_url(venue: OiVenue, price: Price, coin: &Coin, step: i64, from: i64) -> Option<String> {
    let (name, bare, hourly) = (&coin.name, &coin.bare, step == HOUR);
    let n = page(venue);
    let end = from + n * step - 1;
    let coin_margined = coin.mult == 1.0;
    let mark = price == Price::Mark;
    Some(match venue {
        OiVenue::BinanceUsdt => {
            let (path, key) = if mark { ("markPriceKlines", "symbol") } else { ("indexPriceKlines", "pair") };
            format!("{}/fapi/v1/{path}?{key}={name}USDT&interval={}&startTime={from}&endTime={end}&limit={n}", oi::BINANCE, if hourly { "1h" } else { "1m" })
        }
        OiVenue::BinanceUsd if coin_margined => {
            let (path, sym) = if mark { ("markPriceKlines?symbol", format!("{bare}USD_PERP")) } else { ("indexPriceKlines?pair", format!("{bare}USD")) };
            format!("{BINANCE_COIN}/dapi/v1/{path}={sym}&interval={}&startTime={from}&endTime={end}&limit={n}", if hourly { "1h" } else { "1m" })
        }
        OiVenue::BybitUsdt | OiVenue::BybitUsd => {
            let (category, symbol) = if venue == OiVenue::BybitUsdt { ("linear", format!("{name}USDT")) } else if coin_margined { ("inverse", format!("{bare}USD")) } else { return None };
            let path = if mark { "mark-price-kline" } else { "index-price-kline" };
            format!("{}/v5/market/{path}?category={category}&symbol={symbol}&interval={}&start={from}&end={end}&limit={n}", oi::BYBIT, if hourly { "60" } else { "1" })
        }
        OiVenue::OkxUsdt | OiVenue::OkxUsd => {
            let quote = if venue == OiVenue::OkxUsdt { "USDT" } else if coin_margined { "USD" } else { return None };
            let (path, inst) = if mark { ("history-mark-price-candles", format!("{bare}-{quote}-SWAP")) } else { ("history-index-candles", format!("{bare}-{quote}")) };
            // OKX answers bars older than `after` and newer than `before`.
            format!("{}/api/v5/market/{path}?instId={inst}&bar={}&after={}&before={}&limit={n}", oi::OKX, if hourly { "1H" } else { "1m" }, end + 1, from - 1)
        }
        _ => return None,
    })
}

/// A page's `(open time, close)`, oldest first.
pub fn parse_closes(venue: OiVenue, v: &Value) -> Vec<(i64, f64)> {
    let rows = match venue {
        OiVenue::BybitUsdt | OiVenue::BybitUsd if v["retCode"] != 0 => return Vec::new(),
        OiVenue::BybitUsdt | OiVenue::BybitUsd => &v["result"]["list"],
        OiVenue::OkxUsdt | OiVenue::OkxUsd => &v["data"],
        _ => v,
    };
    let mut out: Vec<(i64, f64)> = rows.as_array().map(|r| r.iter().filter_map(|b| Some((int(&b[0])?, num(&b[4])))).filter(|(_, c)| c.is_finite() && *c > 0.0).collect()).unwrap_or_default();
    out.sort_by_key(|p| p.0);
    out.dedup_by_key(|p| p.0);
    out
}

/// `(time, premium percent, index in dollars of the chart's coin)` where both prices have a bar.
pub fn premiums(mark: &[(i64, f64)], index: &[(i64, f64)], index_mult: f64) -> Vec<(i64, f64, f64)> {
    let index: HashMap<i64, f64> = index.iter().copied().collect();
    mark.iter().filter_map(|(t, m)| index.get(t).map(|i| (*t, (m - i) / i * 100.0, i * index_mult))).collect()
}

/// Deribit's hourly funding history: `(the hour paid for, percent)`.
pub fn parse_deribit_history(v: &Value) -> Vec<(i64, f64)> {
    v["result"].as_array().map(|r| r.iter().filter_map(|h| Some((int(&h["timestamp"])? - HOUR, num(&h["interest_1h"]) * 100.0)).filter(|p| p.1.is_finite())).collect()).unwrap_or_default()
}

/// Hyperliquid's funding history: `(the hour, premium percent, funding percent)`.
pub fn parse_hyperliquid_premiums(v: &Value) -> Vec<(i64, f64, f64)> {
    v.as_array()
        .map(|r| r.iter().filter_map(|h| Some((int(&h["time"])? / HOUR * HOUR - HOUR, num(&h["premium"]) * 100.0, num(&h["fundingRate"]) * 100.0)).filter(|p| p.1.is_finite())).collect())
        .unwrap_or_default()
}

/// Each venue's figures at each time of a stretch, from the exchanges' bars and settled rates.
#[derive(Default)]
struct Filled {
    premium: HashMap<i64, [f64; N]>,
    funding: HashMap<i64, [f64; N]>,
    index: HashMap<i64, [f64; N]>,
    /// Whether every venue answered every page.
    whole: bool,
}

impl Filled {
    fn set(map: &mut HashMap<i64, [f64; N]>, t: i64, c: usize, v: f64) {
        if v.is_finite() {
            map.entry(t).or_insert([f64::NAN; N])[c] = v;
        }
    }

    fn times(&self) -> Vec<i64> {
        let mut t: Vec<i64> = self.premium.keys().chain(self.funding.keys()).copied().collect();
        t.sort_unstable();
        t.dedup();
        t
    }

    fn get(map: &HashMap<i64, [f64; N]>, t: i64) -> [f64; N] {
        map.get(&t).copied().unwrap_or([f64::NAN; N])
    }
}

/// Keeps a recorded venue's figures (samples > 0) and any figure where the backfill has none.
/// Postgres counts NaN above every number, so `k > 0` alone would keep an empty venue empty.
const MERGE_UNDER: &str = "INSERT INTO perp_minute (coin, time, premium_avg, premium_last, funding_avg, funding_last, index_last, samples)
     SELECT c, t, pa, pl, fa, fl, il, s FROM UNNEST($1::text[], $2::int8[]) WITH ORDINALITY AS u(c, t, i)
     CROSS JOIN LATERAL (SELECT ($3::float8[])[(u.i - 1) * 8 + 1:(u.i) * 8] AS pa, ($4::float8[])[(u.i - 1) * 8 + 1:(u.i) * 8] AS pl,
        ($5::float8[])[(u.i - 1) * 8 + 1:(u.i) * 8] AS fa, ($6::float8[])[(u.i - 1) * 8 + 1:(u.i) * 8] AS fl,
        ($7::float8[])[(u.i - 1) * 8 + 1:(u.i) * 8] AS il, ($8::float8[])[(u.i - 1) * 8 + 1:(u.i) * 8] AS s) x
     ON CONFLICT (coin, time) DO UPDATE SET
       premium_avg = ARRAY(SELECT CASE WHEN (k > 0 AND k <> 'NaN') OR n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.premium_avg, perp_minute.premium_avg, perp_minute.samples) AS z(n, o, k)),
       premium_last = ARRAY(SELECT CASE WHEN (k > 0 AND k <> 'NaN') OR n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.premium_last, perp_minute.premium_last, perp_minute.samples) AS z(n, o, k)),
       funding_avg = ARRAY(SELECT CASE WHEN (k > 0 AND k <> 'NaN') OR n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.funding_avg, perp_minute.funding_avg, perp_minute.samples) AS z(n, o, k)),
       funding_last = ARRAY(SELECT CASE WHEN (k > 0 AND k <> 'NaN') OR n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.funding_last, perp_minute.funding_last, perp_minute.samples) AS z(n, o, k)),
       index_last = ARRAY(SELECT CASE WHEN (k > 0 AND k <> 'NaN') OR n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.index_last, perp_minute.index_last, perp_minute.samples) AS z(n, o, k)),
       samples = ARRAY(SELECT CASE WHEN (k > 0 AND k <> 'NaN') OR n = 'NaN' THEN o ELSE n END FROM UNNEST(EXCLUDED.samples, perp_minute.samples, perp_minute.samples) AS z(n, o, k))";

/// How long the server's own limits held a request back, from their error.
fn held_for(error: &str) -> Option<Duration> {
    let secs: u64 = error.split(" held back for ").nth(1)?.split(' ').next()?.parse().ok()?;
    Some(Duration::from_secs(secs + 1))
}

impl Recorder {
    /// A GET, asked again a few times when the limits hold it back or it fails.
    async fn get_patiently(&self, url: &str) -> Result<Value, String> {
        let mut tries = 0;
        loop {
            match self.history.get(url).await {
                Ok(v) => return Ok(v),
                Err(e) if not_listed(&e) => return Err(e),
                Err(e) if tries < PAGE_TRIES => {
                    tries += 1;
                    tokio::time::sleep(held_for(&e).unwrap_or(Duration::from_secs(5))).await;
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// One price's bars from `from` until `until`; Err only when a page failed for good.
    async fn prices(&self, venue: OiVenue, price: Price, coin: &Coin, step: i64, from: i64, until: i64) -> Result<Vec<(i64, f64)>, String> {
        let mut out = Vec::new();
        let mut at = from;
        let mut pages = 0;
        while at < until {
            let Some(url) = price_url(venue, price, coin, step, at) else { return Ok(out) };
            match self.get_patiently(&url).await {
                Ok(v) => {
                    pages += 1;
                    out.extend(parse_closes(venue, &v).into_iter().filter(|p| p.0 >= at && p.0 < until));
                }
                Err(e) if unlisted(&e, pages) => return Ok(out),
                Err(e) => return Err(e),
            }
            at += page(venue) * step;
            tokio::time::sleep(PAGE_PAUSE).await;
        }
        Ok(out)
    }

    /// A venue's premium minutes over `[from, until)`, oldest first; Err only when a page failed for good.
    async fn premium_minutes(&self, venue: OiVenue, coin: &Coin, from: i64, until: i64) -> Result<Vec<(i64, f64)>, String> {
        let mut out = Vec::new();
        let mut pages = 0;
        let okx = matches!(venue, OiVenue::OkxUsdt | OiVenue::OkxUsd);
        // Binance and Bybit page forward from `from`, OKX back from `until`.
        let (mut at, mut before) = (from, until);
        while at < until && before > from {
            let Some(url) = predicted::url(venue, coin, at, before) else { return Ok(out) };
            let page = match self.get_patiently(&url).await {
                Ok(v) => match predicted::refused(venue, &v) {
                    // A contract the venue does not have: nothing to read, as for an unlisted 400.
                    Some(_) if pages == 0 && predicted::not_listed(venue, &v) => return Ok(out),
                    Some(e) => return Err(e),
                    None => predicted::parse(venue, &v),
                },
                Err(e) if unlisted(&e, pages) => return Ok(out),
                Err(e) => return Err(e),
            };
            pages += 1;
            if okx {
                let Some(oldest) = page.first().map(|p| p.0) else { break };
                before = oldest;
            } else {
                at += predicted::page(venue) * MINUTE;
            }
            out.extend(page);
            tokio::time::sleep(PAGE_PAUSE).await;
        }
        out.retain(|p| p.0 >= from && p.0 < until);
        // A minute two pages share: the newer page's, read first back from OKX, holds its last reading.
        out.sort_by_key(|p| p.0);
        out.dedup_by_key(|p| p.0);
        Ok(out)
    }

    /// A venue's rates settled since `from`, per 8 h in percent (funding.rs's terms), oldest
    /// first, and whether they reach back to `from`: a venue settling every hour can have
    /// more than the pages asked hold, and its history is then not whole.
    async fn settled(&self, venue: OiVenue, coin: &Coin, from: i64) -> Result<(Vec<(i64, f64)>, bool), String> {
        let (name, bare) = (&coin.name, &coin.bare);
        let now = now_ms();
        let mut out = Vec::new();
        let mut reached = false;
        match venue {
            OiVenue::BinanceUsdt | OiVenue::BinanceUsd => {
                let base = if venue == OiVenue::BinanceUsdt { format!("{}/fapi/v1/fundingRate?symbol={name}USDT", oi::BINANCE) } else if coin.mult == 1.0 { format!("{BINANCE_COIN}/dapi/v1/fundingRate?symbol={bare}USD_PERP") } else { return Ok((out, true)) };
                let mut start = from;
                for _ in 0..20 {
                    let page = crate::funding::parse_binance_history(&self.get_patiently(&format!("{base}&startTime={start}&limit=1000")).await?);
                    let Some(newest) = page.iter().map(|p| p.0).max() else {
                        reached = true;
                        break;
                    };
                    let full = page.len() >= 1000;
                    out.extend(page);
                    if !full {
                        reached = true;
                        break;
                    }
                    start = newest + 1;
                    tokio::time::sleep(PAGE_PAUSE).await;
                }
            }
            OiVenue::BybitUsdt | OiVenue::BybitUsd => {
                let (category, symbol) = if venue == OiVenue::BybitUsdt { ("linear", format!("{name}USDT")) } else if coin.mult == 1.0 { ("inverse", format!("{bare}USD")) } else { return Ok((out, true)) };
                let mut end = now;
                // Enough for 400 days of a coin settling every hour, 200 a page.
                for _ in 0..60 {
                    let page = crate::funding::parse_bybit_history(&self.get_patiently(&format!("{}/v5/market/funding/history?category={category}&symbol={symbol}&startTime={from}&endTime={end}&limit=200", oi::BYBIT)).await?);
                    let Some(oldest) = page.iter().map(|p| p.0).min() else {
                        reached = true;
                        break;
                    };
                    out.extend(page);
                    if oldest <= from {
                        reached = true;
                        break;
                    }
                    end = oldest - 1;
                    tokio::time::sleep(PAGE_PAUSE).await;
                }
            }
            OiVenue::OkxUsdt | OiVenue::OkxUsd => {
                let quote = if venue == OiVenue::OkxUsdt { "USDT" } else if coin.mult == 1.0 { "USD" } else { return Ok((out, true)) };
                let mut after: Option<i64> = None;
                // OKX keeps three months: reached long before these pages run out.
                for _ in 0..40 {
                    let url = format!("{}/api/v5/public/funding-rate-history?instId={bare}-{quote}-SWAP&limit=100{}", oi::OKX, after.map(|a| format!("&after={a}")).unwrap_or_default());
                    let page = crate::funding::parse_okx_history(&self.get_patiently(&url).await?);
                    let Some(oldest) = page.iter().map(|p| p.0).min() else {
                        reached = true;
                        break;
                    };
                    out.extend(page);
                    if oldest <= from {
                        reached = true;
                        break;
                    }
                    after = Some(oldest);
                    tokio::time::sleep(PAGE_PAUSE).await;
                }
            }
            _ => return Ok((out, true)),
        }
        Ok((crate::funding::settled(out, false), reached))
    }

    /// Every venue's figures at `step` over `[from, until)`.
    async fn gather(&self, coin: &Coin, step: i64, from: i64, until: i64) -> Filled {
        let mut f = Filled { whole: true, ..Default::default() };
        let times = |s: i64| (0..).map(move |i| from + i * s).take_while(move |t| *t < until);
        for (c, venue) in VENUES.into_iter().enumerate() {
            match venue {
                OiVenue::Deribit => {
                    if coin.mult != 1.0 || !matches!(coin.bare.as_str(), "BTC" | "ETH") {
                        continue;
                    }
                    // Hourly, 744 hours a page; no mark history, so funding only.
                    let mut start = from - from.rem_euclid(HOUR);
                    let mut hours: BTreeMap<i64, f64> = BTreeMap::new();
                    while start < until {
                        let end = (start + 744 * HOUR).min(until + HOUR);
                        let url = format!("{}/api/v2/public/get_funding_rate_history?instrument_name={}-PERPETUAL&start_timestamp={start}&end_timestamp={end}", oi::DERIBIT, coin.bare);
                        match self.get_patiently(&url).await {
                            Ok(v) => hours.extend(parse_deribit_history(&v)),
                            Err(e) => {
                                tracing::warn!(coin = %coin.name, venue = venue.id(), error = %e, "funding history failed");
                                f.whole = false;
                                break;
                            }
                        }
                        start = end;
                        tokio::time::sleep(PAGE_PAUSE).await;
                    }
                    // The hour now running is not paid yet: it takes the last one's rate.
                    for t in times(step) {
                        if let Some(r) = predicted::hourly(&hours, t) {
                            Filled::set(&mut f.funding, t, c, r);
                        }
                    }
                }
                OiVenue::Hyperliquid => {
                    let Some(hl) = coin.hyperliquid() else { continue };
                    let mut start = from - HOUR;
                    let mut hours: HashMap<i64, (f64, f64)> = HashMap::new();
                    let mut pages = 0;
                    for _ in 0..40 {
                        match self.history.post(oi::HYPERLIQUID, &json!({ "type": "fundingHistory", "coin": hl, "startTime": start })).await {
                            Ok(v) => {
                                pages += 1;
                                let page = parse_hyperliquid_premiums(&v);
                                let full = page.len() >= 500;
                                let newest = page.iter().map(|p| p.0).max();
                                hours.extend(page.into_iter().map(|(t, p, r)| (t, (p, r))));
                                match newest {
                                    Some(n) if full && n < until => start = n + 2 * HOUR,
                                    _ => break,
                                }
                            }
                            Err(e) => {
                                if let Some(w) = held_for(&e) {
                                    tokio::time::sleep(w).await;
                                    continue;
                                }
                                if !unlisted(&e, pages) {
                                    tracing::warn!(coin = %coin.name, venue = venue.id(), error = %e, "funding history failed");
                                    f.whole = false;
                                }
                                break;
                            }
                        }
                        tokio::time::sleep(PAGE_PAUSE).await;
                    }
                    let rates: BTreeMap<i64, f64> = hours.iter().map(|(h, (_, r))| (*h, *r)).collect();
                    for t in times(step) {
                        // The hour now running is not paid yet: it takes the last one's rate.
                        if let Some(r) = predicted::hourly(&rates, t) {
                            Filled::set(&mut f.funding, t, c, r);
                        }
                        // Its premium is the hour's: kept for hours only, not spread over minutes.
                        if step >= HOUR
                            && let Some((p, _)) = hours.get(&(t - t.rem_euclid(HOUR))) {
                                Filled::set(&mut f.premium, t, c, *p);
                            }
                    }
                }
                _ => {
                    let mark = self.prices(venue, Price::Mark, coin, step, from, until).await;
                    let index = self.prices(venue, Price::Index, coin, step, from, until).await;
                    match (mark, index) {
                        (Ok(m), Ok(i)) => {
                            let okx = matches!(venue, OiVenue::OkxUsdt | OiVenue::OkxUsd);
                            for (t, p, idx) in premiums(&m, &i, if okx { coin.mult } else { 1.0 }) {
                                Filled::set(&mut f.premium, t, c, p);
                                Filled::set(&mut f.index, t, c, idx);
                            }
                        }
                        (m, i) => {
                            let error = m.err().or(i.err()).unwrap_or_default();
                            tracing::warn!(coin = %coin.name, venue = venue.id(), error, "price history failed");
                            f.whole = false;
                        }
                    }
                    match self.settled(venue, coin, from - DAY).await {
                        Ok((settled, reached)) => {
                            if !reached {
                                tracing::warn!(coin = %coin.name, venue = venue.id(), "settled funding reaches back less far than asked: done again at the next start");
                                f.whole = false;
                            }
                            // At a minute, the rate as it ran, from the premium; where that cannot be
                            // had, the rate settled, and past the last settlement the last one.
                            let premium = match predicted::window(venue) {
                                Some(window) if step == MINUTE => match self.premium_minutes(venue, coin, from - 8 * HOUR, until).await {
                                    Ok(minutes) => Some((minutes, window)),
                                    Err(error) => {
                                        tracing::warn!(coin = %coin.name, venue = venue.id(), error, "premium history failed");
                                        f.whole = false;
                                        None
                                    }
                                },
                                _ => None,
                            };
                            for (t, r) in predicted::funding(&settled, premium.as_ref().map(|(m, w)| (&m[..], *w)), times(step)) {
                                Filled::set(&mut f.funding, t, c, r);
                            }
                        }
                        Err(e) => {
                            tracing::warn!(coin = %coin.name, venue = venue.id(), error = %e, "settled funding failed");
                            f.whole = false;
                        }
                    }
                }
            }
        }
        f
    }

    /// The history at each start, one read at a time with volume.rs's: first every
    /// coin's days not yet filed (the ones the server was away for among them) into
    /// the table, so no such day is filed with a hole; then once per level the hours
    /// and minutes before into the files.
    async fn fill(self: Arc<Self>, holding: archive::Holding<'_>) {
        let coins: Vec<Coin> = self.coins.iter().filter_map(|c| Coin::parse(c)).collect();
        // A coin some venue broke off is caught up again a little later, then let go.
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
            tracing::warn!(coins = ?left.iter().map(|c| &c.name).collect::<Vec<_>>(), "perp metrics catch-up incomplete: the open days close with what was read");
        }
        drop(holding);
        for coin in &coins {
            let _lane = archive::HISTORY_LANE.lock().await;
            self.backfill(coin).await;
        }
    }

    /// Whether every venue answered every page and the rows went in.
    async fn catch_up(&self, coin: &Coin) -> bool {
        let name = coin.name.clone();
        let open = self.open_day();
        let now = now_ms();
        let f = self.gather(coin, MINUTE, open, now - now.rem_euclid(MINUTE)).await;
        let rows: Vec<(String, i64, [Option<Row>; N])> = f
            .times()
            .into_iter()
            .map(|t| {
                let (p, r, i) = (Filled::get(&f.premium, t), Filled::get(&f.funding, t), Filled::get(&f.index, t));
                let venues = std::array::from_fn(|c| (p[c].is_finite() || r[c].is_finite()).then(|| Row { premium_avg: p[c], premium_last: p[c], funding_avg: r[c], funding_last: r[c], index_last: i[c], samples: 0 }));
                (name.clone(), t, venues)
            })
            .collect();
        let mut whole = f.whole;
        for chunk in rows.chunks(1_000) {
            if let Err(e) = write_under(&self.pool, chunk).await {
                tracing::error!(coin = %name, error = %e, "catching up perp metrics");
                whole = false;
            }
        }
        tracing::info!(coin = %name, from = open, rows = rows.len(), whole, "perp metrics caught up");
        whole
    }

    /// Each level once, marked only when every venue answered every page.
    async fn backfill(&self, coin: &Coin) {
        let name = coin.name.clone();
        let (now, open) = (now_ms(), self.open_day());
        for (step, back) in [(HOUR, BACKFILL_HOURS_MS), (MINUTE, BACKFILL_MINUTES_MS)] {
            if self.archive.filled(&archive::PERP_LAST, &name, step) {
                continue;
            }
            let from = (now - back) / DAY * DAY;
            let f = self.gather(coin, step, from, open).await;
            let mut avg = Series::empty(step, &AVG_SCALES);
            let mut last = Series::empty(step, &LAST_SCALES);
            for t in f.times() {
                let (p, r, i) = (Filled::get(&f.premium, t), Filled::get(&f.funding, t), Filled::get(&f.index, t));
                avg.push(t, &[&p[..], &r[..]].concat());
                last.push(t, &[&p[..], &r[..], &i[..]].concat());
            }
            let points = avg.len();
            let filed = self.archive.add(&archive::PERP_AVG, &name, step, &avg).and_then(|_| self.archive.add(&archive::PERP_LAST, &name, step, &last));
            match filed {
                Ok(()) if f.whole => {
                    if let Err(e) = self.archive.mark_filled(&archive::PERP_LAST, &name, step) {
                        tracing::error!(coin = %name, error = %e, "marking the perp metrics backfill");
                    }
                }
                Ok(()) => tracing::warn!(coin = %name, step, "perp metrics backfill incomplete: done again at the next start"),
                Err(e) => tracing::error!(coin = %name, error = %e, "perp metrics backfill into the files"),
            }
            tracing::info!(coin = %name, step, points, whole = f.whole, "perp metrics backfilled");
        }
    }
}

async fn write_under(pool: &deadpool_postgres::Pool, rows: &[(String, i64, [Option<Row>; N])]) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    let coins: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    let times: Vec<i64> = rows.iter().map(|r| r.1).collect();
    let flat = |f: fn(&Row) -> f64| -> Vec<f64> { rows.iter().flat_map(|r| r.2.iter().map(move |v| v.as_ref().map_or(f64::NAN, f))).collect() };
    let (pa, pl, fa, fl, il, s) = (flat(|r| r.premium_avg), flat(|r| r.premium_last), flat(|r| r.funding_avg), flat(|r| r.funding_last), flat(|r| r.index_last), flat(|r| r.samples as f64));
    let client = pool.get().await.map_err(|e| e.to_string())?;
    client.execute(MERGE_UNDER, &[&coins, &times, &pa, &pl, &fa, &fl, &il, &s]).await.map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Deserialize)]
pub struct Params {
    coin: String,
    step: i64,
    from: i64,
    to: Option<i64>,
    /// Venue ids, comma separated.
    venues: String,
    /// `avg` or `oi`.
    agg: Option<String>,
    /// `pct` or `usd`; premium only.
    measure: Option<String>,
}

/// `GET /api/premium?coin=BTC&step=900000&from=…&venues=binance-usdt,…&agg=avg|oi&measure=pct|usd`
pub async fn premium(State(state): State<AppState>, Query(p): Query<Params>) -> ApiResult<Json<Value>> {
    let metric = match p.measure.as_deref() {
        None | Some("pct") => Metric::Premium,
        Some("usd") => Metric::PremiumUsd,
        Some(_) => return Err(ApiError::bad_request("measure is pct or usd")),
    };
    answer(state, p, metric, Agg::Average).await
}

/// `GET /api/funding-venues?coin=BTC&step=…&from=…&venues=…&agg=oi|avg`: percent per hour.
pub async fn funding(State(state): State<AppState>, Query(p): Query<Params>) -> ApiResult<Json<Value>> {
    if p.measure.is_some() {
        return Err(ApiError::bad_request("funding has no measure: it is percent per hour"));
    }
    answer(state, p, Metric::Funding, Agg::OiWeighted).await
}

/// The venue ids named, as columns; an unknown one or none is refused.
/// Kept rows longer than the chart's step left out: an hour filed where only hours are kept
/// (past the minutes' sixteen days) would stand in the first of its quarters and leave
/// three empty; the chart shows a gap there instead, as volume does.
pub fn no_longer(rows: Vec<(i64, i64, Vec<f64>)>, step: i64) -> Vec<(i64, i64, Vec<f64>)> {
    rows.into_iter().filter(|r| r.1 <= step).collect()
}

/// The columns of the venues named, each once and in Velo's order, however they were listed.
pub fn venue_columns(list: &str) -> Result<Vec<usize>, String> {
    let mut picked: Vec<usize> = list.split(',').filter(|s| !s.is_empty()).map(|s| OiVenue::parse(s).and_then(column).ok_or_else(|| format!("unknown venue: {s}"))).collect::<Result<_, _>>()?;
    picked.sort_unstable();
    picked.dedup();
    if picked.is_empty() {
        return Err("venues names at least one of Velo's eight".into());
    }
    Ok(picked)
}

async fn answer(state: AppState, p: Params, metric: Metric, default: Agg) -> ApiResult<Json<Value>> {
    let recorder = state.perp_metrics.clone().ok_or_else(|| ApiError::not_found("premium and funding per venue are not being kept on this server"))?;
    let coin = Coin::parse(&p.coin).ok_or_else(|| ApiError::bad_request("a coin is capital letters and digits, like BTC or 1000PEPE"))?;
    if !recorder.coins().contains(&coin.name) {
        return Err(ApiError::not_found(format!("premium and funding are kept for {} only", recorder.coins().join(", "))));
    }
    if !oi::STEPS.contains(&p.step) {
        return Err(ApiError::bad_request("step is one of 60000, 300000, 900000, 1800000, 3600000 or 86400000 ms"));
    }
    let pick = venue_columns(&p.venues).map_err(ApiError::bad_request)?;
    let agg = match p.agg.as_deref() {
        None => default,
        Some("avg") => Agg::Average,
        Some("oi") => Agg::OiWeighted,
        Some(_) => return Err(ApiError::bad_request("agg is avg or oi")),
    };
    let to = p.to.unwrap_or_else(now_ms);
    let from = p.from - p.from.rem_euclid(p.step);
    if to <= from || (to - from) / p.step > oi::MAX_BUCKETS {
        return Err(ApiError::bad_request(format!("from..to must span 1 to {} steps", oi::MAX_BUCKETS)));
    }
    let key = format!("{metric:?}|{agg:?}|{}|{}|{from}|{pick:?}|{}", coin.name, p.step, p.to.is_some());
    if let Some(a) = p.to.is_none().then(|| recent(&key)).flatten() {
        return Ok(Json(a));
    }
    let steps = steps(&state, &recorder, &coin.name, metric, from, to, p.step).await?;
    let w = match agg {
        // Read on to now, so that a venue whose open interest was recorded only after `to` still
        // has its first hour to weigh with (Weights::at).
        Agg::OiWeighted => Some(weights(&state, &coin.name, from, now_ms().max(to)).await?),
        Agg::Average => None,
    };
    let out = aggregate(&steps, &pick, |t| w.as_ref().and_then(|w| w.at(t)), agg);
    let first: Option<i64> = state.pool.get().await?.query_one("SELECT MIN(time) FROM perp_minute WHERE coin = $1", &[&coin.name]).await?.get(0);
    let since = [state.archive.since(&archive::PERP_LAST, &coin.name), first].into_iter().flatten().min();
    let answer = json!({
        "coin": coin.name,
        "step": p.step,
        "since": since,
        "time": out.iter().map(|s| s.0).collect::<Vec<_>>(),
        "avg": out.iter().map(|s| finite(s.1)).collect::<Vec<_>>(),
        "close": out.iter().map(|s| finite(s.2)).collect::<Vec<_>>(),
        "venues": out.iter().map(|s| s.3).collect::<Vec<_>>(),
    });
    if p.to.is_none() {
        keep(key, answer.clone());
    }
    Ok(Json(answer))
}

/// NaN goes out as null, not as a number JSON cannot hold.
fn finite(v: f64) -> Option<f64> {
    v.is_finite().then_some(v)
}

/// How long an answer to "from … until now" is handed out again, to every chart that asks.
const ANSWER_FOR: Duration = Duration::from_secs(15);
static ANSWERS: Mutex<Option<HashMap<String, (std::time::Instant, Value)>>> = Mutex::new(None);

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
    fn a_coin_hyperliquid_does_not_have_is_unlisted_not_a_failed_read() {
        // Hyperliquid's answer to fundingHistory for XAU, 2026-12-27.
        assert!(not_listed("500 Internal Server Error: null"));
        assert!(not_listed("400 Bad Request: {\"code\":-1121,\"msg\":\"Invalid symbol.\"}"));
        assert!(!not_listed("500 Internal Server Error: upstream timeout"));
        assert!(!not_listed("502 Bad Gateway: null"));
        // Only on the first page: after one was read, the same answer is a read broken off.
        assert!(unlisted("500 Internal Server Error: null", 0));
        assert!(!unlisted("500 Internal Server Error: null", 1));
        assert!(!unlisted("400 Bad Request: {}", 3));
    }

    #[test]
    fn okx_funding_not_read_again_for_ten_minutes_is_no_longer_stored() {
        let read = Some((0.0001, 8.0, 1_000_000));
        assert_eq!(okx_funding_at(read, 1_000_000 + 10 * MINUTE), Some((0.0001, 8.0)));
        assert_eq!(okx_funding_at(read, 1_000_001 + 10 * MINUTE), None, "an old rate is not the venue's: no funding rather than a wrong one");
        assert_eq!(okx_funding_at(None, 0), None);
    }

    #[test]
    fn okx_index_reads_stay_under_its_limit_and_close_to_the_marks() {
        // Twenty an endpoint in two seconds: no two-second window holds twenty reads.
        let in_two_seconds = (0..100).take_while(|&k| okx_wait(k) < Duration::from_secs(2)).count();
        assert!(in_two_seconds < 20, "{in_two_seconds} reads in two seconds");
        // Nine coins, two swaps each: the last index read at most 2.1 s after the marks,
        // so a premium never pairs a mark with an index much later than it.
        let skew = okx_wait(9 * 2 - 1);
        assert!(skew <= Duration::from_millis(2_100), "{skew:?}");
        // Fifteen coins, the most the list should hold: all read well within the poll.
        assert!(okx_wait(15 * 2 - 1) < POLL / 3);
    }

    #[test]
    fn an_hour_kept_is_left_out_of_a_quarter_hour_chart() {
        let kept = vec![(0, HOUR, vec![0.1]), (HOUR, MINUTE, vec![0.2])];
        assert_eq!(no_longer(kept.clone(), 15 * MINUTE).iter().map(|r| r.0).collect::<Vec<_>>(), [HOUR], "a gap, not one quarter of four");
        assert_eq!(no_longer(kept, HOUR).len(), 2);
    }

    fn v(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9 * b.abs().max(1.0)
    }

    // Captured 2026-12-26.
    #[test]
    fn parses_each_family_from_captured_responses() {
        let r = parse_binance(&v(r#"{"symbol":"BTCUSDT","markPrice":"49649.83108696","indexPrice":"49676.09347826","lastFundingRate":"0.00003602","nextFundingTime":1798329600000}"#), 8.0).unwrap();
        assert!(close(r.mark, 49649.83108696) && close(r.index, 49676.09347826) && close(r.funding, 0.00003602) && r.interval_h == 8.0);
        let r = parse_binance(&v(r#"[{"symbol":"BTCUSD_PERP","pair":"BTCUSD","markPrice":"49616.20000000","indexPrice":"49632.29429256","lastFundingRate":"0.00005228"}]"#), 8.0).unwrap();
        assert!(close(r.mark, 49616.2) && close(r.index, 49632.29429256) && close(r.funding, 0.00005228));
        let r = parse_bybit(&v(r#"{"retCode":0,"result":{"list":[{"symbol":"BTCUSDT","markPrice":"49648.46","indexPrice":"49675.52","fundingRate":"0","fundingIntervalHour":"8"}]}}"#)).unwrap();
        assert!(close(r.mark, 49648.46) && close(r.index, 49675.52) && r.funding == 0.0 && r.interval_h == 8.0);
        let f = parse_okx_funding(&v(r#"{"code":"0","data":[{"instId":"BTC-USDT-SWAP","fundingRate":"0.0000050096221848","fundingTime":"1798329600000","nextFundingTime":"1798358400000","prevFundingTime":"1798300800000"}]}"#)).unwrap();
        assert_eq!(f, (0.0000050096221848, 8.0));
        let marks = okx_marks(&v(r#"{"code":"0","data":[{"instId":"BTC-USDT-SWAP","instType":"SWAP","markPx":"49650.2","ts":"1"},{"instId":"BTC-USD-SWAP","instType":"SWAP","markPx":"49640","ts":"1"},{"instId":"ETH-USDT-SWAP","markPx":"x"}]}"#));
        assert_eq!((marks.len(), marks.get("BTC-USD-SWAP")), (2, Some(&49640.0)), "every swap from one answer; a mark that is no number is left out");
        let r = parse_okx(marks.get("BTC-USDT-SWAP").copied(), &v(r#"{"code":"0","data":[{"instId":"BTC-USDT","idxPx":"49675.8"}]}"#), Some(f)).unwrap();
        assert!(close(r.mark, 49650.2) && close(r.index, 49675.8) && close(r.funding, 0.0000050096221848));
        let r = parse_deribit(&v(r#"{"result":[{"instrument_name":"BTC-PERPETUAL","mark_price":49647.35,"estimated_delivery_price":49633.73,"funding_8h":7.308e-05}]}"#)).unwrap();
        assert!(close(r.mark, 49647.35) && close(r.index, 49633.73) && close(r.funding, 7.308e-05) && r.interval_h == 8.0);
        let hl = v(r#"[{"universe":[{"name":"ETH"},{"name":"BTC"}]},[{"funding":"0.00001","oraclePx":"3000.0","markPx":"3001.0"},{"funding":"0.0000125","premium":"-0.0003245239","oraclePx":"49303.0","markPx":"49287.0"}]]"#);
        let r = parse_hyperliquid(&hl, "BTC").unwrap();
        assert!(close(r.mark, 49287.0) && close(r.index, 49303.0) && close(r.funding, 0.0000125) && r.interval_h == 1.0);
        assert!(parse_hyperliquid(&hl, "SOL").is_none());
        assert!(close(r.premium(), (49287.0 - 49303.0) / 49303.0 * 100.0));
    }

    #[test]
    fn a_missing_zero_or_broken_index_is_no_reading() {
        assert!(parse_binance(&v(r#"{"markPrice":"100","indexPrice":"0","lastFundingRate":"0.0001"}"#), 8.0).is_none());
        assert!(parse_binance(&v(r#"{"markPrice":"100","lastFundingRate":"0.0001"}"#), 8.0).is_none());
        assert!(parse_deribit(&v(r#"{"result":[{"mark_price":100,"estimated_delivery_price":"NaN"}]}"#)).is_none());
        assert!(parse_bybit(&v(r#"{"retCode":10001,"result":{}}"#)).is_none());
        // A rate missing leaves the premium.
        let r = parse_okx(Some(101.0), &v(r#"{"data":[{"idxPx":"100"}]}"#), None).unwrap();
        assert!(close(r.premium(), 1.0) && r.funding_per_hour().is_nan());
    }

    #[test]
    fn backfill_rows_from_mark_and_index_klines() {
        let mark = v(r#"[[1798303380000,"49342.83215942","49347.27543478","49316.37241379","49316.37241379","0",1798303439999,"0",60,"0","0","0"],[1798303440000,"49316.26089205","49320.90000000","49301.48257121","49315.80000000","0",1798303499999,"0",60,"0","0","0"]]"#);
        let index = v(r#"[[1798303440000,"49341.36847826","49341.36847826","49327.15239130","49339.88739130","0",1798303499999,"0",60,"0","0","0"],[1798303500000,"1","1","1","1","0",0,"0",60,"0","0","0"]]"#);
        let (m, i) = (parse_closes(OiVenue::BinanceUsdt, &mark), parse_closes(OiVenue::BinanceUsdt, &index));
        let got = premiums(&m, &i, 1.0);
        assert_eq!(got.len(), 1, "a time in only one of the two is left out");
        let (t, p, idx) = got[0];
        assert_eq!(t, 1798303440000);
        assert!(close(p, (49315.8 - 49339.8873913) / 49339.8873913 * 100.0) && close(idx, 49339.8873913));
        // Bybit and OKX answer newest first; OKX counts a thousand-coin's index per coin.
        let bybit = parse_closes(OiVenue::BybitUsdt, &v(r#"{"retCode":0,"result":{"list":[["1798303440000","49311.54","49315.3","49295.56","49310.7"],["1798303380000","49338.78","49341.4","49311.54","49311.54"]]}}"#));
        assert_eq!(bybit, vec![(1798303380000, 49311.54), (1798303440000, 49310.7)]);
        let okx = parse_closes(OiVenue::OkxUsd, &v(r#"{"code":"0","data":[["1798303440000","49310.9","49314.6","49295.1","49310.9","1"],["1798303380000","49339.5","49343.3","49310.7","49310.8","1"]]}"#));
        assert_eq!(okx, vec![(1798303380000, 49310.8), (1798303440000, 49310.9)]);
        assert!(close(premiums(&okx, &okx, 1000.0)[0].2, 49310.8 * 1000.0));
        assert!(parse_closes(OiVenue::BybitUsdt, &v(r#"{"retCode":10001}"#)).is_empty());
    }

    #[test]
    fn backfilled_funding_is_the_rate_running_then_in_percent_an_hour() {
        // Settled at 8:00 and 16:00, each for the eight hours before it.
        let settled = crate::funding::settled(vec![(8 * HOUR, 0.0001), (16 * HOUR, 0.0002)], false);
        let at = |t| predicted::carried(&settled, t);
        assert!(close(at(9 * HOUR).unwrap(), 0.0002 / 8.0 * 100.0), "between them: the one settling next");
        assert!(close(at(17 * HOUR).unwrap(), 0.0002 / 8.0 * 100.0), "after the last, the period still running: the last one");
        let deribit = parse_deribit_history(&v(r#"{"result":[{"timestamp":1798304400000,"index_price":49319.15,"interest_8h":6.303185886005676e-5,"interest_1h":8.15667409692907e-6}]}"#));
        assert_eq!(deribit.len(), 1);
        assert!(close(deribit[0].1, 8.15667409692907e-6 * 100.0) && deribit[0].0 == 1798304400000 - HOUR, "the hour it was paid for");
        let hl = parse_hyperliquid_premiums(&v(r#"[{"coin":"BTC","fundingRate":"0.0000125","premium":"-0.0003878207","time":1798304400096}]"#));
        assert_eq!(hl, vec![(1798304400000 - HOUR, -0.03878207, 0.00125)]);
    }

    #[test]
    fn scales_funding_by_interval() {
        assert!(close(per_hours(0.0001, 8.0, 1.0).unwrap(), 0.00125));
        assert!(close(per_hours(0.0000125, 1.0, 1.0).unwrap(), 0.00125));
        assert!(close(per_hours(0.0001, 4.0, 8.0).unwrap(), 0.02));
        assert_eq!(per_hours(f64::NAN, 8.0, 1.0), None);
        assert_eq!(per_hours(0.0001, 0.0, 1.0), None);
    }

    #[test]
    fn minute_keeps_average_and_last() {
        let mut acc = MinuteAcc::default();
        assert_eq!(acc.row(), None, "an empty minute is no row");
        for mark in [100.0, 102.0, 101.0] {
            acc.add(&Reading { mark, index: 100.0, funding: 0.0001, interval_h: 8.0 });
        }
        let r = acc.row().unwrap();
        assert!(close(r.premium_avg, 1.0) && close(r.premium_last, 1.0) && r.samples == 3);
        assert!(close(r.funding_avg, 0.00125) && close(r.funding_last, 0.00125) && r.index_last == 100.0);
    }

    #[test]
    fn readings_gather_by_coin_minute_and_venue_and_leave_when_written() {
        *KEPT.lock().unwrap() = Some(["TESTA".to_string()].into_iter().collect());
        let r = |mark| Some(Reading { mark, index: 100.0, funding: 0.0001, interval_h: 8.0 });
        seen_at("TESTA", OiVenue::BybitUsdt, r(101.0), 60_000);
        seen_at("TESTA", OiVenue::BybitUsdt, r(103.0), 61_000);
        seen_at("TESTA", OiVenue::KrakenUsd, r(150.0), 61_000);
        seen_at("TESTB", OiVenue::BybitUsdt, r(150.0), 61_000);
        seen_at("TESTA", OiVenue::OkxUsd, r(99.0), 120_000);
        let rows: Vec<_> = take(120_500).into_iter().filter(|r| r.0.starts_with("TEST")).collect();
        assert_eq!(rows.len(), 2, "two minutes of TESTA; Kraken is not Velo's, TESTB not kept");
        let (_, t, venues) = &rows[0];
        assert_eq!(*t, 60_000);
        assert!(close(venues[1].unwrap().premium_avg, 2.0) && close(venues[1].unwrap().premium_last, 3.0));
        assert!(venues[0].is_none() && venues[7].is_none());
        assert!(close(rows[1].2[7].unwrap().premium_last, -1.0));
        let again: Vec<_> = take(120_500).into_iter().filter(|r| r.0.starts_with("TEST")).collect();
        assert_eq!(again.len(), 1, "the closed minute was handed out once, the running one stays");
    }

    fn step(time: i64, avg: [f64; N], last: [f64; N]) -> Step {
        Step { time, avg, last }
    }

    const X: f64 = f64::NAN;

    #[test]
    fn premium_average_is_equal_weight_over_present_venues() {
        let s = [step(0, [1.0, -1.0, X, X, X, X, X, X], [1.0, -1.0, X, X, X, X, X, X])];
        assert_eq!(aggregate(&s, &[0, 1, 2], |_| None, Agg::Average), vec![(0, 0.0, 0.0, 2)]);
        assert_eq!(aggregate(&s, &[0], |_| None, Agg::Average), vec![(0, 1.0, 1.0, 1)], "only the venues picked");
    }

    #[test]
    fn premium_oi_weighted() {
        let s = [step(0, [1.0, -1.0, X, X, X, X, X, X], [1.0, -1.0, X, X, X, X, X, X])];
        let w = [3.0, 1.0, 5.0, X, X, X, X, X];
        assert_eq!(aggregate(&s, &[0, 1, 2], |_| Some(w), Agg::OiWeighted), vec![(0, 0.5, 0.5, 2)]);
    }

    #[test]
    fn funding_weighted_by_oi_scaled_to_hours() {
        // Percent per hour as kept: 0.0001 and 0.0003 a period of eight hours.
        let (a, b) = (per_hours(0.0001, 8.0, 1.0).unwrap(), per_hours(0.0003, 8.0, 1.0).unwrap());
        let s = [step(0, [a, b, X, X, X, X, X, X], [a, b, X, X, X, X, X, X])];
        let got = aggregate(&s, &[0, 1], |_| Some([3.0, 1.0, X, X, X, X, X, X]), Agg::OiWeighted);
        assert!(close(got[0].2, (0.0001 * 3.0 + 0.0003) / 4.0 / 8.0 * 100.0) && got[0].3 == 2);
        assert!(close(got[0].2, 0.001875), "the plan's 0.0075 was mis-added: (0.0003 + 0.0003) / 4 / 8 × 100");
    }

    #[test]
    fn a_venue_without_history_weighs_the_same_whatever_was_loaded() {
        // Deribit (column 3) live from 0 to 2 h, the server away until 30 h, then live again; the
        // others from the backfill throughout. The hour 20 h weighs alike from a load at 0 and at 18 h.
        let rows = |from: i64| -> Weights {
            Weights((0..40).map(|h| h * HOUR).filter(|t| *t >= from).map(|t| (t, [3.0, 1.0, X, if !(2 * HOUR..30 * HOUR).contains(&t) { 4.0 } else { X }, X, X, X, X])).collect())
        };
        let (early, late) = (rows(0).at(20 * HOUR).unwrap(), rows(16 * HOUR).at(20 * HOUR).unwrap());
        assert_eq!((early[3], late[3]), (4.0, 4.0), "the next hour it was recorded, either way");
        // A venue with backfilled history is not carried over a gap.
        let gap = Weights(vec![(0, [3.0, 1.0, X, X, X, X, X, X]), (10 * HOUR, [3.0, 1.0, X, X, X, X, X, X]), (20 * HOUR, [X, 1.0, X, X, X, X, X, X]), (30 * HOUR, [3.0, 1.0, X, X, X, X, X, X])]);
        assert!(gap.at(21 * HOUR).unwrap()[0].is_nan(), "Binance not carried back over its gap");
    }

    #[test]
    fn a_venue_recorded_only_since_weighs_back_with_its_first_hour() {
        // Deribit (column 3) and Hyperliquid (4) keep no open interest history: on a server started at
        // 5 h they have figures from then on, the others from the backfill. Before 5 h they weigh with
        // their first hour rather than drop out.
        let w = Weights(vec![(0, [3.0, 1.0, X, X, X, X, X, X]), (HOUR, [3.0, 1.0, X, X, X, X, X, X]), (5 * HOUR, [3.0, 1.0, X, 4.0, 2.0, X, X, X])]);
        let at = w.at(HOUR).unwrap();
        assert_eq!((at[0], at[1], at[3], at[4]), (3.0, 1.0, 4.0, 2.0), "carried back");
        assert!(w.at(HOUR).unwrap()[2].is_nan(), "a venue with no figure at all stays out");
        assert!(w.at(-1).is_none(), "no venue with a figure then: none");
    }

    #[test]
    fn stale_or_bad_venue_does_not_count() {
        let w = Weights(vec![(0, [3.0, 1.0, X, X, X, X, X, X]), (HOUR, [X, 2.0, X, X, X, X, X, X])]);
        assert_eq!(w.at(HOUR + 1).unwrap()[..2], [3.0, 2.0], "venue A's hour carried while recent");
        let late = w.at(oi::STALE_MS + 1).unwrap();
        assert!(late[0].is_nan() && late[1] == 2.0, "A past STALE_MS no longer weighs");
        assert!(w.at(10 * HOUR).is_none() && w.at(-1).is_none());
        let s = [step(0, [1.0, -1.0, X, X, X, X, X, X], [1.0, -1.0, X, X, X, X, X, X])];
        assert_eq!(aggregate(&s, &[0, 1], |_| Some([3.0, X, X, X, X, X, X, X]), Agg::OiWeighted), vec![(0, 1.0, 1.0, 1)], "no weight, no count");
        assert_eq!(aggregate(&s, &[2, 3], |_| None, Agg::Average), vec![], "no venue, no step");
        assert_eq!(combine(&[f64::INFINITY, 2.0], None), Some((2.0, 1)));
    }

    fn row(premium: f64, samples: u32) -> Row {
        Row { premium_avg: premium, premium_last: premium, funding_avg: 0.001, funding_last: 0.001, index_last: 100.0, samples }
    }

    /// Writes as the poll and the backfill do; `cargo test -p tradoor-server -- --ignored` with DATABASE_URL.
    #[tokio::test]
    #[ignore = "needs a Postgres at DATABASE_URL"]
    async fn a_minute_takes_each_venue_in_and_a_backfill_never_writes_over_a_reading() {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let pool = deadpool_postgres::Config { url: Some(url), ..Default::default() }.create_pool(Some(deadpool_postgres::Runtime::Tokio1), tokio_postgres::NoTls).unwrap();
        let client = pool.get().await.unwrap();
        client.batch_execute(TABLE).await.unwrap();
        const C: &str = "ZZPERP";
        client.execute("DELETE FROM perp_minute WHERE coin = $1", &[&C]).await.unwrap();
        let mut a = [None; N];
        a[0] = Some(row(1.0, 4));
        let mut b = [None; N];
        b[1] = Some(row(2.0, 3));
        write(&pool, &[(C.into(), 60_000, a), (C.into(), 120_000, a)]).await.unwrap();
        write(&pool, &[(C.into(), 60_000, b)]).await.unwrap();
        let mut back = [None; N];
        back[0] = Some(row(9.0, 0));
        back[2] = Some(row(3.0, 0));
        write_under(&pool, &[(C.into(), 60_000, back), (C.into(), 180_000, back)]).await.unwrap();
        let rows = client.query("SELECT time, premium_last, samples FROM perp_minute WHERE coin = $1 ORDER BY time", &[&C]).await.unwrap();
        client.execute("DELETE FROM perp_minute WHERE coin = $1", &[&C]).await.unwrap();
        let got: Vec<(i64, Vec<f64>, Vec<f64>)> = rows.iter().map(|r| (r.get(0), r.get(1), r.get(2))).collect();
        assert_eq!(got.len(), 3);
        assert_eq!((got[0].1[0], got[0].1[1], got[0].1[2]), (1.0, 2.0, 3.0), "the reading kept, the venue added, the gap filled");
        assert_eq!((got[0].2[0], got[0].2[1], got[0].2[2]), (4.0, 3.0, 0.0));
        assert!(got[0].1[3].is_nan());
        assert_eq!(got[2].1[0], 9.0, "a minute nobody read is the backfill's");
    }

    #[test]
    fn venues_are_velos_eight_by_id() {
        assert_eq!(venue_columns("binance-usdt,okx-usd").unwrap(), vec![0, 7]);
        assert_eq!(venue_columns("okx-usd,,binance-usdt,okx-usd").unwrap(), vec![0, 7], "the same set however listed: one answer kept for both");
        assert!(venue_columns("kraken-usd").is_err() && venue_columns("nope").is_err() && venue_columns("").is_err());
    }
}
