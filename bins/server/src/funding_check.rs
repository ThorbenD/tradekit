// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

//! An hourly second opinion on the funding the panes are built from. For every
//! coin recorded and each of Velo's eight perpetuals, the venue's running rate
//! is read again by another road than the recorder's: the period from the
//! venue's next settlement less its last settled one (not the period field
//! the recorder trusts), Hyperliquid's from its `predictedFundings` (its rate
//! from a fresh `metaAndAssetCtxs`: the predicted one lags it by minutes),
//! Deribit's from its ticker. Put in percent an hour, it is held against the last
//! reading stored, and every venue apart, or answering while nothing of it is
//! stored, or stored while the check could not read it again, is logged as a
//! warning, with an hourly summary beside.

use std::time::Duration;

use serde_json::{json, Value};
use tracing::{info, warn};

use crate::archive::{HOUR, MINUTE};
use crate::liquidations::now_ms;
use crate::open_interest::{self as oi, Coin, Http, OiVenue};
use crate::perp_metrics::VENUES;

const N: usize = VENUES.len();
const BINANCE_COIN: &str = "https://dapi.binance.com";

/// Two figures agree within this, in percent an hour: a running rate moves a little
/// between the stored reading and the check's own.
pub const ABS_TOLERANCE: f64 = 0.00005;
/// Or within this share of the larger: a period mistaken for another is off by twice and more.
pub const REL_TOLERANCE: f64 = 0.2;
/// The periods venues settle on; anything else is a settlement not yet in the history.
const PERIODS: [f64; 4] = [1.0, 2.0, 4.0, 8.0];
/// A stored reading older than this is none: the recorder reads every 15 s.
const STORED_FOR: i64 = 3 * MINUTE;
/// The check runs at this minute of each hour, away from the settlements on the hour.
const AT_MINUTE: i64 = 30;
/// Between one coin's reads and the next, so the check never crowds the recorder's.
const COIN_PAUSE: Duration = Duration::from_secs(2);

/// What the check found for one venue of one coin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    Agrees,
    Apart { stored: f64, fresh: f64 },
    /// The venue answers with a rate, and nothing of it was stored.
    NotStored { fresh: f64 },
    /// The check got no rate: the venue does not list the coin, or did not answer.
    NotRead,
}

/// The period in hours from the next settlement and the last one settled.
pub fn period(next_ms: i64, last_ms: i64) -> Option<f64> {
    let h = ((next_ms - last_ms) as f64 / HOUR as f64).round();
    PERIODS.contains(&h).then_some(h)
}

fn num(v: &Value) -> Option<f64> {
    v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_f64()).filter(|n: &f64| n.is_finite())
}

fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}

/// The latest settlement time among `rows`, read from `field`.
fn last_settled(rows: &Value, field: &str) -> Option<i64> {
    rows.as_array()?.iter().filter_map(|r| int(&r[field])).max()
}

fn per_hour(rate: f64, hours: f64) -> f64 {
    rate / hours * 100.0
}

/// Binance's `premiumIndex` (tether: an object; coin-margined: a list of one) and its `fundingRate` history.
pub fn binance(premium: &Value, history: &Value) -> Option<f64> {
    let p = if premium.is_array() { &premium[0] } else { premium };
    let hours = period(int(&p["nextFundingTime"])?, last_settled(history, "fundingTime")?)?;
    Some(per_hour(num(&p["lastFundingRate"])?, hours))
}

/// Bybit's `tickers` and its `funding/history`, linear or inverse.
pub fn bybit(ticker: &Value, history: &Value) -> Option<f64> {
    if ticker["retCode"] != 0 || history["retCode"] != 0 {
        return None;
    }
    let t = &ticker["result"]["list"][0];
    let hours = period(int(&t["nextFundingTime"])?, last_settled(&history["result"]["list"], "fundingRateTimestamp")?)?;
    Some(per_hour(num(&t["fundingRate"])?, hours))
}

/// OKX's `funding-rate`, whose `fundingTime` is the coming settlement, and its `funding-rate-history`.
pub fn okx(current: &Value, history: &Value) -> Option<f64> {
    let d = &current["data"][0];
    let hours = period(int(&d["fundingTime"])?, last_settled(&history["data"], "fundingTime")?)?;
    Some(per_hour(num(&d["fundingRate"])?, hours))
}

/// Deribit's perpetual `ticker`: funding in eight hours' terms.
pub fn deribit(ticker: &Value) -> Option<f64> {
    Some(per_hour(num(&ticker["result"]["funding_8h"])?, 8.0))
}

/// Hyperliquid's running rate for `name` from a fresh `metaAndAssetCtxs`, over the
/// period its own line in `predictedFundings` names (whose rate is updated less often).
pub fn hyperliquid(ctxs: &Value, predicted: &Value, name: &str) -> Option<f64> {
    let venues = predicted.as_array()?.iter().find(|c| c[0] == name)?[1].as_array()?;
    let hl = &venues.iter().find(|v| v[0] == "HlPerp")?[1];
    let hours = num(&hl["fundingIntervalHours"]).filter(|h| PERIODS.contains(h))?;
    let i = ctxs[0]["universe"].as_array()?.iter().position(|u| u["name"] == name)?;
    Some(per_hour(num(&ctxs[1][i]["funding"])?, hours))
}

/// The stored figure held against the check's.
pub fn verdict(stored: Option<f64>, fresh: Option<f64>) -> Verdict {
    match (stored, fresh) {
        (_, None) => Verdict::NotRead,
        (None, Some(fresh)) => Verdict::NotStored { fresh },
        (Some(stored), Some(fresh)) => {
            let off = (stored - fresh).abs();
            if off <= ABS_TOLERANCE || off <= REL_TOLERANCE * stored.abs().max(fresh.abs()) {
                Verdict::Agrees
            } else {
                Verdict::Apart { stored, fresh }
            }
        }
    }
}

/// Each venue's latest reading in `rows` (funding_last, samples; the newest first):
/// a minute only backfilled holds no reading, and a venue missing from one is NaN.
pub fn latest(rows: &[(Vec<f64>, Vec<f64>)]) -> [Option<f64>; N] {
    std::array::from_fn(|c| rows.iter().find_map(|(funding, samples)| (samples.get(c).is_some_and(|s| *s > 0.0) && funding.get(c).is_some_and(|f| f.is_finite())).then(|| funding[c])))
}

/// The minutes from `since` of `coin`, as `latest` takes them.
async fn stored(pool: &deadpool_postgres::Pool, coin: &str, since: i64) -> Result<[Option<f64>; N], String> {
    let client = pool.get().await.map_err(|e| e.to_string())?;
    let rows = client.query("SELECT funding_last, samples FROM perp_minute WHERE coin = $1 AND time >= $2 ORDER BY time DESC", &[&coin, &since]).await.map_err(|e| e.to_string())?;
    Ok(latest(&rows.iter().map(|r| (r.get(0), r.get(1))).collect::<Vec<_>>()))
}

/// How long from `now` to the next check.
pub fn until_next(now: i64) -> i64 {
    let at = now - now.rem_euclid(HOUR) + AT_MINUTE * MINUTE;
    if at > now { at - now } else { at + HOUR - now }
}

pub struct Check {
    pool: deadpool_postgres::Pool,
    http: Http,
    coins: Vec<String>,
}

impl Check {
    pub fn start(pool: deadpool_postgres::Pool, coins: Vec<String>, doh: &std::sync::Arc<crate::dns::Doh>) -> anyhow::Result<()> {
        let check = Self { pool, http: Http::new(doh)?, coins };
        tokio::spawn(check.run());
        Ok(())
    }

    async fn run(self) {
        loop {
            tokio::time::sleep(Duration::from_millis(until_next(now_ms()) as u64)).await;
            self.once().await;
        }
    }

    async fn once(&self) {
        let predicted = self.http.post(oi::HYPERLIQUID, &json!({ "type": "predictedFundings" })).await.ok();
        let ctxs = self.http.post(oi::HYPERLIQUID, &json!({ "type": "metaAndAssetCtxs" })).await.ok();
        let hyperliquid = ctxs.zip(predicted);
        let (mut agree, mut apart, mut not_stored, mut unchecked, mut not_read) = (0, 0, 0, 0, 0);
        for name in &self.coins {
            let Some(coin) = Coin::parse(name) else { continue };
            let fresh = self.fresh(&coin, hyperliquid.as_ref()).await;
            let stored = match stored(&self.pool, name, now_ms() - STORED_FOR).await {
                Ok(s) => s,
                Err(e) => {
                    warn!(coin = %name, error = %e, "funding check: stored readings not read");
                    continue;
                }
            };
            for (c, venue) in VENUES.iter().enumerate() {
                match verdict(stored[c], fresh[c]) {
                    Verdict::Agrees => agree += 1,
                    Verdict::Apart { stored, fresh } => {
                        apart += 1;
                        warn!(coin = %name, venue = venue.id(), stored, fresh, "funding check: the stored rate (percent an hour) is apart from the venue's");
                    }
                    Verdict::NotStored { fresh } => {
                        not_stored += 1;
                        warn!(coin = %name, venue = venue.id(), fresh, "funding check: the venue has a rate, nothing of it is stored");
                    }
                    // Stored, yet the check got no figure of its own: say so, it went unchecked.
                    Verdict::NotRead if stored[c].is_some() => {
                        unchecked += 1;
                        warn!(coin = %name, venue = venue.id(), stored = stored[c], "funding check: a stored rate the check could not read again");
                    }
                    Verdict::NotRead => not_read += 1,
                }
            }
            tokio::time::sleep(COIN_PAUSE).await;
        }
        info!(agree, apart, not_stored, unchecked, not_read, "funding check");
    }

    /// The check's own figure for each venue, percent an hour.
    async fn fresh(&self, coin: &Coin, hl: Option<&(Value, Value)>) -> [Option<f64>; N] {
        let (name, bare, single) = (&coin.name, &coin.bare, coin.mult == 1.0);
        let get = |url: String| async move { self.http.get(&url).await.ok() };
        let both = |a: String, b: String| async move { tokio::join!(get(a), get(b)) };
        let (binance_usdt, bybit_usdt, okx_usdt, deribit_t, binance_usd, bybit_usd, okx_usd) = tokio::join!(
            both(format!("{}/fapi/v1/premiumIndex?symbol={name}USDT", oi::BINANCE), format!("{}/fapi/v1/fundingRate?symbol={name}USDT&limit=2", oi::BINANCE)),
            both(format!("{}/v5/market/tickers?category=linear&symbol={name}USDT", oi::BYBIT), format!("{}/v5/market/funding/history?category=linear&symbol={name}USDT&limit=2", oi::BYBIT)),
            both(format!("{}/api/v5/public/funding-rate?instId={bare}-USDT-SWAP", oi::OKX), format!("{}/api/v5/public/funding-rate-history?instId={bare}-USDT-SWAP&limit=2", oi::OKX)),
            async { if single && matches!(bare.as_str(), "BTC" | "ETH") { get(format!("{}/api/v2/public/ticker?instrument_name={bare}-PERPETUAL", oi::DERIBIT)).await } else { None } },
            async { if single { both(format!("{BINANCE_COIN}/dapi/v1/premiumIndex?symbol={bare}USD_PERP"), format!("{BINANCE_COIN}/dapi/v1/fundingRate?symbol={bare}USD_PERP&limit=2")).await } else { (None, None) } },
            async { if single { both(format!("{}/v5/market/tickers?category=inverse&symbol={bare}USD", oi::BYBIT), format!("{}/v5/market/funding/history?category=inverse&symbol={bare}USD&limit=2", oi::BYBIT)).await } else { (None, None) } },
            async { if single { both(format!("{}/api/v5/public/funding-rate?instId={bare}-USD-SWAP", oi::OKX), format!("{}/api/v5/public/funding-rate-history?instId={bare}-USD-SWAP&limit=2", oi::OKX)).await } else { (None, None) } },
        );
        let pair = |p: (Option<Value>, Option<Value>), f: fn(&Value, &Value) -> Option<f64>| match p {
            (Some(a), Some(b)) => f(&a, &b),
            _ => None,
        };
        let by_venue = |venue: OiVenue| match venue {
            OiVenue::BinanceUsdt => pair(binance_usdt.clone(), binance),
            OiVenue::BybitUsdt => pair(bybit_usdt.clone(), bybit),
            OiVenue::OkxUsdt => pair(okx_usdt.clone(), okx),
            OiVenue::Deribit => deribit_t.as_ref().and_then(deribit),
            OiVenue::Hyperliquid => coin.hyperliquid().and_then(|n| hl.and_then(|(ctxs, predicted)| hyperliquid(ctxs, predicted, &n))),
            OiVenue::BinanceUsd => pair(binance_usd.clone(), binance),
            OiVenue::BybitUsd => pair(bybit_usd.clone(), bybit),
            OiVenue::OkxUsd => pair(okx_usd.clone(), okx),
            _ => None,
        };
        std::array::from_fn(|c| by_venue(VENUES[c]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    fn close(a: Option<f64>, b: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() < 1e-12)
    }

    const NEXT: i64 = 1798387200000;
    const LAST: i64 = 1798358400000;

    #[test]
    fn each_venue_in_percent_an_hour_from_its_own_answers() {
        let history = format!(r#"[{{"fundingTime":{},"fundingRate":"0.00006566"}},{{"fundingTime":{LAST},"fundingRate":"0.00005067"}}]"#, LAST - 8 * HOUR + 1);
        let premium = format!(r#"{{"symbol":"BTCUSDT","lastFundingRate":"0.00000569","nextFundingTime":{NEXT}}}"#);
        assert!(close(binance(&v(&premium), &v(&history)), 0.00000569 / 8.0 * 100.0), "tether: an object");
        assert!(close(binance(&v(&format!("[{premium}]")), &v(&history)), 0.00000569 / 8.0 * 100.0), "coin-margined: a list of one");

        let ticker = format!(r#"{{"retCode":0,"result":{{"list":[{{"fundingRate":"0.00000344","nextFundingTime":"{NEXT}","fundingIntervalHour":"1"}}]}}}}"#);
        let bybit_history = format!(r#"{{"retCode":0,"result":{{"list":[{{"fundingRate":"0.00002552","fundingRateTimestamp":"{LAST}"}}]}}}}"#);
        assert!(close(bybit(&v(&ticker), &v(&bybit_history)), 0.00000344 / 8.0 * 100.0), "the period from the settlements, not the field the recorder reads");
        assert_eq!(bybit(&v(r#"{"retCode":10001,"result":{}}"#), &v(&bybit_history)), None);

        let current = format!(r#"{{"code":"0","data":[{{"fundingRate":"-0.0000020044306036","fundingTime":"{NEXT}","prevFundingTime":"{}"}}]}}"#, NEXT - HOUR);
        let okx_history = format!(r#"{{"code":"0","data":[{{"fundingTime":"{LAST}"}},{{"fundingTime":"{}"}}]}}"#, LAST - 8 * HOUR);
        assert!(close(okx(&v(&current), &v(&okx_history)), -0.0000020044306036 / 8.0 * 100.0));

        assert!(close(deribit(&v(r#"{"result":{"instrument_name":"BTC-PERPETUAL","current_funding":0.0,"funding_8h":2.327e-5}}"#)), 2.327e-5 / 8.0 * 100.0));

        let predicted = v(r#"[["BTC",[["BinPerp",{"fundingRate":"0.0000059","fundingIntervalHours":8}],["HlPerp",{"fundingRate":"0.0000125","fundingIntervalHours":1}]]],["ETH",[["HlPerp",{"fundingRate":"0.000003","fundingIntervalHours":1}]]]]"#);
        let ctxs = v(r#"[{"universe":[{"name":"ETH"},{"name":"BTC"},{"name":"SOL"}]},[{"funding":"0.0000028"},{"funding":"0.0000131"},{"funding":"0.0000125"}]]"#);
        assert!(close(hyperliquid(&ctxs, &predicted, "BTC"), 0.00131), "the running rate, over Hyperliquid's own period, not Binance's beside it");
        assert_eq!(hyperliquid(&ctxs, &predicted, "SOL"), None, "no period named: no figure");
        let four = v(r#"[["BTC",[["HlPerp",{"fundingRate":"0.0000125","fundingIntervalHours":4}]]]]"#);
        assert!(close(hyperliquid(&ctxs, &four, "BTC"), 0.0000131 / 4.0 * 100.0));
    }

    #[test]
    fn a_four_hour_period_is_read_as_four_and_a_settlement_not_yet_listed_is_no_figure() {
        let premium = v(&format!(r#"{{"lastFundingRate":"0.0001","nextFundingTime":{NEXT}}}"#));
        assert!(close(binance(&premium, &v(&format!(r#"[{{"fundingTime":{}}}]"#, NEXT - 4 * HOUR))), 0.0001 / 4.0 * 100.0));
        assert_eq!(binance(&premium, &v(&format!(r#"[{{"fundingTime":{}}}]"#, NEXT - 16 * HOUR))), None, "two periods apart: the last settlement is missing");
        assert_eq!(period(NEXT, NEXT - 3 * HOUR), None);
        assert_eq!(period(NEXT, NEXT - HOUR + 1), Some(1.0));
    }

    #[test]
    fn a_rate_off_by_its_period_is_apart_a_rate_drifting_a_little_agrees() {
        assert_eq!(verdict(Some(0.00125), Some(0.00135)), Verdict::Agrees, "8 % apart: moved since");
        assert_eq!(verdict(Some(0.0025), Some(0.00125)), Verdict::Apart { stored: 0.0025, fresh: 0.00125 }, "twice: a period mistaken");
        assert_eq!(verdict(Some(0.00001), Some(0.00004)), Verdict::Agrees, "near nothing either way");
        assert_eq!(verdict(Some(-0.0005), Some(0.0005)), Verdict::Apart { stored: -0.0005, fresh: 0.0005 });
        assert_eq!(verdict(None, Some(0.0005)), Verdict::NotStored { fresh: 0.0005 });
        assert_eq!(verdict(Some(0.0005), None), Verdict::NotRead);
        assert_eq!(verdict(None, None), Verdict::NotRead);
    }

    #[test]
    fn the_latest_reading_of_each_venue_and_not_a_backfilled_minute() {
        let nan = f64::NAN;
        let mut newest = (vec![nan; N], vec![nan; N]);
        newest.0[0] = 0.001;
        newest.1[0] = 3.0;
        newest.0[1] = 0.9;
        newest.1[1] = 0.0;
        let mut older = (vec![nan; N], vec![nan; N]);
        older.0[1] = 0.002;
        older.1[1] = 4.0;
        older.0[0] = 0.5;
        older.1[0] = 4.0;
        let got = latest(&[newest, older]);
        assert_eq!(got[0], Some(0.001), "the newest reading");
        assert_eq!(got[1], Some(0.002), "a backfilled minute holds no reading");
        assert!(got[2..].iter().all(Option::is_none));
    }

    #[test]
    fn the_check_runs_at_half_past_each_hour() {
        let hour = 1798358400000;
        assert_eq!(until_next(hour), 30 * MINUTE);
        assert_eq!(until_next(hour + 30 * MINUTE), HOUR);
        assert_eq!(until_next(hour + 45 * MINUTE), 45 * MINUTE);
    }

    /// The stored side, as the poll writes it; `cargo test -p tradoor-server -- --ignored` with DATABASE_URL.
    #[tokio::test]
    #[ignore = "needs a Postgres at DATABASE_URL"]
    async fn the_check_reads_the_rates_the_poll_stored() {
        use crate::perp_metrics::{write, Row, TABLE};
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let pool = deadpool_postgres::Config { url: Some(url), ..Default::default() }.create_pool(Some(deadpool_postgres::Runtime::Tokio1), tokio_postgres::NoTls).unwrap();
        let client = pool.get().await.unwrap();
        client.batch_execute(TABLE).await.unwrap();
        const C: &str = "ZZCHECK";
        client.execute("DELETE FROM perp_minute WHERE coin = $1", &[&C]).await.unwrap();
        let row = |funding: f64, samples: u32| Row { premium_avg: 0.0, premium_last: 0.0, funding_avg: funding, funding_last: funding, index_last: 1.0, samples };
        let (mut a, mut b) = ([None; N], [None; N]);
        a[0] = Some(row(0.001, 4));
        a[4] = Some(row(0.003, 4));
        b[0] = Some(row(0.002, 2));
        write(&pool, &[(C.into(), 60_000, a), (C.into(), 120_000, b)]).await.unwrap();
        let got = stored(&pool, C, 0).await.unwrap();
        let later = stored(&pool, C, 120_000).await.unwrap();
        client.execute("DELETE FROM perp_minute WHERE coin = $1", &[&C]).await.unwrap();
        assert_eq!((got[0], got[4], got[1]), (Some(0.002), Some(0.003), None));
        assert_eq!(later[4], None, "a reading before the stretch is none");
    }
}
