// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

//! The funding rate a venue showed while its period ran, put back together from its
//! premium index: for the stretches the server was away. The exchanges keep only the
//! rates settled, one a period, which held for a whole period draw steps where the
//! recorded rate moves minute by minute.
//!
//! Binance, Bybit and OKX each take the rate as the premium index averaged with rising
//! weights (1, 2, … n) plus the interest, the interest's pull at most 0.05 %:
//! `F = P + clamp(I − P, −0.05 %, 0.05 %)`, `I` 0.01 % for eight hours and in
//! proportion for other periods. Checked on 2026-12-27 against BTC's settled rates
//! and against the rates the server recorded live: Bybit averages from its period's
//! start; Binance and OKX over the last period's length, wherever the period stands.
//! Binance's minute is the mean of its bar's four prices, Bybit's its close, OKX's
//! its last reading.

use crate::open_interest::{self as oi, Coin, OiVenue};
use serde_json::Value;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 3_600_000;

/// The interest for eight hours and the most it pulls the premium, as fractions.
const INTEREST_8H: f64 = 0.0001;
const PULL: f64 = 0.0005;
/// The share of a window's minutes needed for an average: fewer, and the rate is not put together.
const COVERED: f64 = 0.9;

/// Over which minutes a venue averages its premium.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    /// From the period's start to now (Bybit).
    SincePeriod,
    /// The last period's length up to now (Binance, OKX).
    Rolling,
}

/// The window of a venue whose running rate can be put together; None for the rest.
pub fn window(venue: OiVenue) -> Option<Window> {
    match venue {
        OiVenue::BybitUsdt | OiVenue::BybitUsd => Some(Window::SincePeriod),
        OiVenue::BinanceUsdt | OiVenue::BinanceUsd | OiVenue::OkxUsdt | OiVenue::OkxUsd => Some(Window::Rolling),
        _ => None,
    }
}

/// The period running at `t` from the settlement times (oldest first): its start and length.
/// Past the last settlement the period is as long as the last one was; before the first,
/// or with fewer than two, there is none.
fn period_at(settlements: &[i64], t: i64) -> Option<(i64, i64)> {
    let i = settlements.partition_point(|s| *s <= t);
    if i == 0 || settlements.len() < 2 {
        return None;
    }
    let start = settlements[i - 1];
    let length = match settlements.get(i) {
        Some(end) => end - start,
        None => start - settlements[i - 2],
    };
    // Rounded to the hour: a settlement stamped a few milliseconds late does not change it.
    let length = ((length as f64 / HOUR as f64).round() as i64).max(1) * HOUR;
    Some((start, length))
}

/// Each minute's running rate in percent an hour, for the minutes `times`, from the
/// premium minutes (`(minute, fraction)`, oldest first) and the settlement times.
/// A minute whose window is not covered is left out.
pub fn rates(minutes: &[(i64, f64)], settlements: &[i64], window: Window, times: impl IntoIterator<Item = i64>) -> Vec<(i64, f64)> {
    // Sums before each minute of the premium and of the premium times its place, so
    // that any run of minutes is weighed 1, 2, … n in one step.
    let mut sum = Vec::with_capacity(minutes.len() + 1);
    let mut placed = Vec::with_capacity(minutes.len() + 1);
    sum.push(0.0);
    placed.push(0.0);
    for (j, (_, p)) in minutes.iter().enumerate() {
        sum.push(sum[j] + p);
        placed.push(placed[j] + p * (j + 1) as f64);
    }
    let mut out = Vec::new();
    for t in times {
        let Some((start, length)) = period_at(settlements, t) else { continue };
        let end = t + MINUTE;
        let from = match window {
            Window::SincePeriod => start,
            Window::Rolling => end - length,
        };
        let a = minutes.partition_point(|m| m.0 < from);
        let b = minutes.partition_point(|m| m.0 < end);
        let n = b - a;
        if n == 0 || (n as f64) < COVERED * ((end - from) / MINUTE) as f64 {
            continue;
        }
        let weights = (n * (n + 1) / 2) as f64;
        let premium = (placed[b] - placed[a] - a as f64 * (sum[b] - sum[a])) / weights;
        let interest = INTEREST_8H * length as f64 / (8 * HOUR) as f64;
        let rate = premium + (interest - premium).clamp(-PULL, PULL);
        out.push((t, rate * 100.0 * HOUR as f64 / length as f64));
    }
    out
}

/// The rate settled at the period's end (percent an hour, from rates in percent per eight
/// hours, funding.rs's terms) and, past the last settlement, the last one settled: the
/// stand-in where the premium cannot be had.
pub fn carried(settled: &[(i64, f64)], t: i64) -> Option<f64> {
    let i = settled.partition_point(|p| p.0 <= t);
    settled.get(i).or_else(|| i.checked_sub(1).and_then(|j| settled.get(j))).map(|p| p.1 / 8.0)
}

/// How far a period put together may lie from what it settled at, in percent an hour, before
/// it is taken as not put together right: a quarter of the rate, and never less than this.
/// A contract without interest (Binance's, Bybit's and OKX's gold) settles at 0 while the
/// formula's 0.01 % gives 0.00125; a cap or floor, a changed interval or a premium at the
/// pull's knee miss by as much. The premium read right misses by a twentieth at most.
const MISS_FLOOR: f64 = 0.0002;
const MISS_SHARE: f64 = 0.25;

/// For each settlement past the first, whether the period it ends was put together unlike
/// what it settled at: its last minute against the rate settled. `None` where the premium
/// does not cover that minute.
fn missed(settled: &[(i64, f64)], minutes: &[(i64, f64)], window: Window) -> Vec<Option<bool>> {
    let settlements: Vec<i64> = settled.iter().map(|p| p.0).collect();
    let last: std::collections::HashMap<i64, f64> = rates(minutes, &settlements, window, settlements.iter().skip(1).map(|s| s - MINUTE)).into_iter().collect();
    settled
        .iter()
        .enumerate()
        .map(|(k, (s, rate))| {
            let paid = rate / 8.0;
            (k > 0).then(|| last.get(&(s - MINUTE)).map(|r| (r - paid).abs() > (MISS_SHARE * paid.abs()).max(MISS_FLOOR))).flatten()
        })
        .collect()
}

/// Each of `times` with its running rate in percent an hour: put together from the premium
/// minutes where they cover the window, else `carried` from the rates settled (percent per
/// eight hours, oldest first). A period put together unlike what it settled at is `carried`
/// throughout, and the open one past the last settlement goes as the last period checked.
pub fn funding(settled: &[(i64, f64)], premium: Option<(&[(i64, f64)], Window)>, times: impl IntoIterator<Item = i64>) -> Vec<(i64, f64)> {
    let times: Vec<i64> = times.into_iter().collect();
    let (put, missed): (std::collections::HashMap<i64, f64>, Vec<Option<bool>>) = match premium {
        Some((minutes, window)) => {
            let settlements: Vec<i64> = settled.iter().map(|p| p.0).collect();
            (rates(minutes, &settlements, window, times.iter().copied()).into_iter().collect(), missed(settled, minutes, window))
        }
        None => Default::default(),
    };
    let open = missed.iter().rev().flatten().next().copied().unwrap_or(false);
    let trusted = |t: i64| {
        let i = settled.partition_point(|p| p.0 <= t);
        if i < settled.len() { missed.get(i).copied().flatten() != Some(true) } else { !open }
    };
    let n = missed.iter().filter(|m| **m == Some(true)).count();
    if n > 0 {
        tracing::debug!(periods = n, "funding put together unlike its settlement: the settled rate stands for those periods");
    }
    times.into_iter().filter_map(|t| put.get(&t).copied().filter(|_| trusted(t)).or_else(|| carried(settled, t)).map(|r| (t, r))).collect()
}

/// An error a venue answers with as a page (HTTP 200): Bybit's `retCode`, OKX's `code`.
pub fn refused(venue: OiVenue, v: &Value) -> Option<String> {
    match venue {
        OiVenue::BybitUsdt | OiVenue::BybitUsd if v["retCode"] != 0 => Some(format!("retCode {}: {}", v["retCode"], v["retMsg"])),
        OiVenue::OkxUsdt | OiVenue::OkxUsd if v["code"] != "0" => Some(format!("code {}: {}", v["code"], v["msg"])),
        _ => None,
    }
}

/// A refusal that names the contract as one the venue does not have: Bybit's invalid symbol,
/// OKX's unknown instrument.
pub fn not_listed(venue: OiVenue, v: &Value) -> bool {
    match venue {
        OiVenue::BybitUsdt | OiVenue::BybitUsd => v["retCode"] == 10001 && v["retMsg"].as_str().is_some_and(|m| m.contains("Symbol Is Invalid")),
        OiVenue::OkxUsdt | OiVenue::OkxUsd => v["code"] == "51001",
        _ => false,
    }
}

/// Minutes (Binance, Bybit) or readings (OKX, about one a minute) a page holds.
pub fn page(venue: OiVenue) -> i64 {
    match venue {
        OiVenue::BinanceUsdt | OiVenue::BinanceUsd => 1500,
        OiVenue::BybitUsdt | OiVenue::BybitUsd => 1000,
        _ => 100,
    }
}

/// A page of premium minutes: Binance's and Bybit's from `from` on, OKX's readings before
/// `before` (it pages back). None where the venue has no premium pages or no such swap.
pub fn url(venue: OiVenue, coin: &Coin, from: i64, before: i64) -> Option<String> {
    let (name, bare, n) = (&coin.name, &coin.bare, page(venue));
    let end = from + n * MINUTE - 1;
    let coin_margined = coin.mult == 1.0;
    Some(match venue {
        OiVenue::BinanceUsdt => format!("{}/fapi/v1/premiumIndexKlines?symbol={name}USDT&interval=1m&startTime={from}&endTime={end}&limit={n}", oi::BINANCE),
        OiVenue::BinanceUsd if coin_margined => format!("https://dapi.binance.com/dapi/v1/premiumIndexKlines?symbol={bare}USD_PERP&interval=1m&startTime={from}&endTime={end}&limit={n}"),
        OiVenue::BybitUsdt | OiVenue::BybitUsd => {
            let (category, symbol) = if venue == OiVenue::BybitUsdt { ("linear", format!("{name}USDT")) } else if coin_margined { ("inverse", format!("{bare}USD")) } else { return None };
            format!("{}/v5/market/premium-index-price-kline?category={category}&symbol={symbol}&interval=1&start={from}&end={end}&limit={n}", oi::BYBIT)
        }
        OiVenue::OkxUsdt | OiVenue::OkxUsd => {
            let quote = if venue == OiVenue::OkxUsdt { "USDT" } else if coin_margined { "USD" } else { return None };
            format!("{}/api/v5/public/premium-history?instId={bare}-{quote}-SWAP&limit={n}&after={before}", oi::OKX)
        }
        _ => return None,
    })
}

/// An hourly venue's rate at `t` from its hours paid (Deribit, Hyperliquid): the hour's,
/// and in the hour after the last, not yet paid, the last one.
pub fn hourly(hours: &std::collections::BTreeMap<i64, f64>, t: i64) -> Option<f64> {
    let hour = t - t.rem_euclid(HOUR);
    hours.get(&hour).copied().or_else(|| hours.last_key_value().filter(|(last, _)| hour == *last + HOUR).map(|(_, r)| *r))
}

fn num(v: &Value) -> f64 {
    v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_f64()).unwrap_or(f64::NAN)
}

fn int(v: &Value) -> Option<i64> {
    v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_i64())
}

/// One page of premium minutes, `(minute, fraction)`, oldest first, the last reading of a
/// minute kept: Binance's bars (`[open time, open, high, low, close, …]`) as the mean of
/// their four, Bybit's (`result.list`, newest first) as their close, OKX's readings
/// (`data[{premium, ts}]`, newest first) as they come.
pub fn parse(venue: OiVenue, v: &Value) -> Vec<(i64, f64)> {
    let mut out: Vec<(i64, f64)> = match venue {
        OiVenue::BinanceUsdt | OiVenue::BinanceUsd => v.as_array().map(|r| r.iter().filter_map(|b| Some((int(&b[0])?, (1..5).map(|k| num(&b[k])).sum::<f64>() / 4.0))).collect()).unwrap_or_default(),
        OiVenue::BybitUsdt | OiVenue::BybitUsd if v["retCode"] == 0 => v["result"]["list"].as_array().map(|r| r.iter().filter_map(|b| Some((int(&b[0])?, num(&b[4])))).collect()).unwrap_or_default(),
        OiVenue::OkxUsdt | OiVenue::OkxUsd => v["data"].as_array().map(|r| r.iter().filter_map(|b| Some((int(&b["ts"])?, num(&b["premium"])))).collect()).unwrap_or_default(),
        _ => Vec::new(),
    };
    out.retain(|p| p.1.is_finite());
    out.sort_by_key(|p| p.0);
    // The last reading of each minute, stamped with the minute.
    let mut minutes: Vec<(i64, f64)> = Vec::with_capacity(out.len());
    for (t, p) in out {
        let m = t - t.rem_euclid(MINUTE);
        match minutes.last_mut() {
            Some(last) if last.0 == m => last.1 = p,
            _ => minutes.push((m, p)),
        }
    }
    minutes
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const P8: i64 = 8 * HOUR;

    /// Every minute from `from` for `n` minutes at the premium `f(i)`.
    fn minutes(from: i64, n: i64, f: impl Fn(i64) -> f64) -> Vec<(i64, f64)> {
        (0..n).map(|i| (from + i * MINUTE, f(i))).collect()
    }

    fn naive(xs: &[f64], length: i64) -> f64 {
        let w: f64 = (1..=xs.len()).map(|i| i as f64).sum();
        let p = xs.iter().enumerate().map(|(i, x)| (i + 1) as f64 * x).sum::<f64>() / w;
        let interest = INTEREST_8H * length as f64 / P8 as f64;
        (p + (interest - p).clamp(-PULL, PULL)) * 100.0 * HOUR as f64 / length as f64
    }

    #[test]
    fn a_premium_within_the_pull_gives_the_interest() {
        let m = minutes(0, 2 * 480, |_| 0.0002);
        let r = rates(&m, &[0, P8, 2 * P8], Window::Rolling, [P8 + 30 * MINUTE]);
        // 0.01 % in eight hours is 0.00125 % an hour.
        assert!((r[0].1 - 0.00125).abs() < 1e-12, "{r:?}");
    }

    #[test]
    fn a_premium_past_the_pull_is_pulled_by_at_most_five_hundredths() {
        let m = minutes(0, 2 * 480, |_| -0.0008);
        let r = rates(&m, &[0, P8, 2 * P8], Window::SincePeriod, [P8 + 30 * MINUTE]);
        // −0.08 % + 0.05 % = −0.03 % in eight hours.
        assert!((r[0].1 - -0.00375).abs() < 1e-12, "{r:?}");
    }

    #[test]
    fn later_minutes_weigh_more_and_the_windows_differ() {
        let m = minutes(0, 2 * 480, |i| -0.0009 + i as f64 * 1e-6);
        let t = P8 + 119 * MINUTE;
        let rolling = rates(&m, &[0, P8, 2 * P8], Window::Rolling, [t])[0].1;
        let since = rates(&m, &[0, P8, 2 * P8], Window::SincePeriod, [t])[0].1;
        let xs = |a: i64, b: i64| m.iter().filter(|p| p.0 >= a && p.0 < b).map(|p| p.1).collect::<Vec<_>>();
        assert!((rolling - naive(&xs(t + MINUTE - P8, t + MINUTE), P8)).abs() < 1e-12);
        assert!((since - naive(&xs(P8, t + MINUTE), P8)).abs() < 1e-12);
        assert!((rolling - since).abs() > 1e-5, "the two windows should differ: {rolling} {since}");
    }

    #[test]
    fn a_four_hour_period_takes_half_the_interest() {
        let p4 = 4 * HOUR;
        let m = minutes(0, 3 * 240, |_| 0.0001);
        let r = rates(&m, &[0, p4, 2 * p4], Window::Rolling, [p4 + 10 * MINUTE])[0].1;
        // 0.005 % in four hours: the same 0.00125 % an hour.
        assert!((r - 0.00125).abs() < 1e-12, "{r}");
        let m = minutes(0, 3 * 240, |_| -0.001);
        let r = rates(&m, &[0, p4, 2 * p4], Window::Rolling, [p4 + 10 * MINUTE])[0].1;
        // −0.1 % + 0.05 % = −0.05 % in four hours.
        assert!((r - -0.0125).abs() < 1e-12, "{r}");
    }

    #[test]
    fn the_open_period_is_as_long_as_the_last() {
        let m = minutes(0, 3 * 480, |_| -0.0008);
        // Settled at 0 and 8 h, now 12 h: the period from 8 h, eight hours long.
        let since = rates(&m, &[0, P8], Window::SincePeriod, [12 * HOUR]);
        assert!((since[0].1 - -0.00375).abs() < 1e-12, "{since:?}");
        // Before the first settlement, or with only one, there is no period.
        assert!(rates(&m, &[P8], Window::SincePeriod, [12 * HOUR]).is_empty());
        assert!(rates(&m, &[HOUR, P8], Window::Rolling, [0]).is_empty());
    }

    #[test]
    fn a_window_mostly_missing_is_not_put_together() {
        let m: Vec<_> = minutes(0, 2 * 480, |_| 0.0002).into_iter().filter(|p| p.0 % (2 * MINUTE) == 0).collect();
        assert!(rates(&m, &[0, P8, 2 * P8], Window::Rolling, [P8 + 30 * MINUTE]).is_empty());
        assert!(rates(&[], &[0, P8, 2 * P8], Window::SincePeriod, [P8 + 30 * MINUTE]).is_empty());
    }

    #[test]
    fn carried_is_the_rate_settled_at_the_end_or_past_the_last_the_last() {
        let settled = [(0, 0.008), (P8, 0.016)];
        assert_eq!(carried(&settled, HOUR), Some(0.002));
        assert_eq!(carried(&settled, P8 + HOUR), Some(0.002));
        assert_eq!(carried(&[], HOUR), None);
    }

    #[test]
    fn pages_become_minutes_oldest_first() {
        let binance = json!([[60000, "-0.0004", "-0.0002", "-0.0006", "-0.0004", "0", 119999], [0, "0.0001", "0.0001", "0.0001", "0.0001", "0", 59999]]);
        assert_eq!(parse(OiVenue::BinanceUsdt, &binance), vec![(0, 0.0001), (60000, -0.0004)]);
        let bybit = json!({"retCode": 0, "result": {"list": [["120000", "-0.0004", "-0.0003", "-0.0005", "-0.0003"], ["60000", "-0.0001", "0", "-0.0002", "-0.0002"]]}});
        assert_eq!(parse(OiVenue::BybitUsd, &bybit), vec![(60000, -0.0002), (120000, -0.0003)]);
        assert!(parse(OiVenue::BybitUsdt, &json!({"retCode": 10001, "result": {}})).is_empty());
        let okx = json!({"code": "0", "data": [{"premium": "-0.0003", "ts": "125000"}, {"premium": "-0.0005", "ts": "70000"}, {"premium": "-0.0004", "ts": "61000"}]});
        assert_eq!(parse(OiVenue::OkxUsdt, &okx), vec![(60000, -0.0005), (120000, -0.0003)]);
    }

    #[test]
    fn put_together_where_the_premium_reaches_else_carried() {
        // Settled every eight hours (percent per eight hours); the premium only from 8 h on.
        // The period the premium covers settled as put together (−0.00375 %/h); a period put
        // together unlike its settlement is not (a_period_rebuilt_unlike_its_settlement_…).
        let settled = [(0, 0.008), (P8, 0.016), (2 * P8, -0.03)];
        let m = minutes(P8, 480 + 120, |_| -0.0008);
        let times = [HOUR, P8 + 30 * MINUTE, 2 * P8 + 60 * MINUTE];
        let r = funding(&settled, Some((&m, Window::SincePeriod)), times);
        // Before the premium: the rate settled at the period's end.
        assert_eq!(r[0], (HOUR, 0.002));
        // With it: put together.
        assert!((r[1].1 - -0.00375).abs() < 1e-12, "{r:?}");
        // Past the last settlement, the premium still there: put together too.
        assert!((r[2].1 - -0.00375).abs() < 1e-12, "{r:?}");
        // No premium at all: settled, and past the last settlement the last one.
        let r = funding(&settled, None, [HOUR, 2 * P8 + HOUR]);
        assert_eq!(r, vec![(HOUR, 0.002), (2 * P8 + HOUR, -0.00375)]);
    }

    #[test]
    fn premium_pages_by_venue() {
        let btc = Coin::parse("BTC").unwrap();
        let pepe = Coin::parse("1000PEPE").unwrap();
        assert_eq!(url(OiVenue::BinanceUsdt, &btc, 0, 0).unwrap(), "https://fapi.binance.com/fapi/v1/premiumIndexKlines?symbol=BTCUSDT&interval=1m&startTime=0&endTime=89999999&limit=1500");
        assert_eq!(url(OiVenue::BinanceUsd, &btc, 0, 0).unwrap(), "https://dapi.binance.com/dapi/v1/premiumIndexKlines?symbol=BTCUSD_PERP&interval=1m&startTime=0&endTime=89999999&limit=1500");
        assert_eq!(url(OiVenue::BybitUsdt, &pepe, 0, 0).unwrap(), "https://api.bybit.com/v5/market/premium-index-price-kline?category=linear&symbol=1000PEPEUSDT&interval=1&start=0&end=59999999&limit=1000");
        assert_eq!(url(OiVenue::BybitUsd, &btc, 0, 0).unwrap(), "https://api.bybit.com/v5/market/premium-index-price-kline?category=inverse&symbol=BTCUSD&interval=1&start=0&end=59999999&limit=1000");
        assert_eq!(url(OiVenue::OkxUsd, &btc, 0, 5).unwrap(), "https://www.okx.com/api/v5/public/premium-history?instId=BTC-USD-SWAP&limit=100&after=5");
        assert_eq!(url(OiVenue::OkxUsdt, &pepe, 0, 5).unwrap(), "https://www.okx.com/api/v5/public/premium-history?instId=PEPE-USDT-SWAP&limit=100&after=5");
        // A thousand-coin has no coin-margined swap; Deribit and Hyperliquid have no premium pages.
        assert!(url(OiVenue::BinanceUsd, &pepe, 0, 0).is_none());
        assert!(url(OiVenue::OkxUsd, &pepe, 0, 5).is_none());
        assert!(url(OiVenue::Deribit, &btc, 0, 0).is_none());
    }

    #[test]
    fn an_hourly_venue_s_open_hour_takes_the_last() {
        let hours = std::collections::BTreeMap::from([(0, 0.1), (HOUR, 0.2)]);
        assert_eq!(hourly(&hours, 30 * MINUTE), Some(0.1));
        assert_eq!(hourly(&hours, HOUR + 5 * MINUTE), Some(0.2));
        // The hour after the last, not yet paid: the last.
        assert_eq!(hourly(&hours, 2 * HOUR + 59 * MINUTE), Some(0.2));
        // Further on, or a missing hour inside, stays empty.
        assert_eq!(hourly(&hours, 3 * HOUR), None);
        let gap = std::collections::BTreeMap::from([(0, 0.1), (2 * HOUR, 0.2)]);
        assert_eq!(hourly(&gap, HOUR + MINUTE), None);
    }

    #[test]
    fn a_period_rebuilt_unlike_its_settlement_takes_the_settlement() {
        // A contract without interest (XAU): every period settles at 0, while the formula with
        // its 0.01 % gives 0.00125 %/h for a premium within the pull. Each period is checked at its
        // last minute against what it settled at; the open period goes as the last one checked.
        let settled = [(0, 0.0), (P8, 0.0), (2 * P8, 0.0)];
        let m = minutes(0, 2 * 480 + 120, |_| 0.0001);
        let r = funding(&settled, Some((&m, Window::Rolling)), [P8 + 30 * MINUTE, 2 * P8 + 60 * MINUTE]);
        assert_eq!(r, vec![(P8 + 30 * MINUTE, 0.0), (2 * P8 + 60 * MINUTE, 0.0)], "the settled 0, not the formula's interest");
        // A period that meets its settlement keeps the rebuilt rate, the open one after it too.
        let settled = [(0, 0.01), (P8, 0.01), (2 * P8, 0.01)];
        let m = minutes(0, 2 * 480 + 120, |_| 0.0002);
        let r = funding(&settled, Some((&m, Window::Rolling)), [P8 + 30 * MINUTE, 2 * P8 + 60 * MINUTE]);
        assert!(r.iter().all(|(_, v)| (v - 0.00125).abs() < 1e-12), "{r:?}");
        // Past a period that failed, the open period falls back as well.
        let settled = [(0, 0.01), (P8, 0.01), (2 * P8, 0.002)];
        let r = funding(&settled, Some((&m, Window::Rolling)), [P8 + 30 * MINUTE, 2 * P8 + 60 * MINUTE]);
        assert_eq!(r[1], (2 * P8 + 60 * MINUTE, 0.002 / 8.0), "the last settled, as it missed: {r:?}");
        assert_eq!(r[0], (P8 + 30 * MINUTE, 0.002 / 8.0), "and the period it missed: {r:?}");
    }

    #[test]
    fn an_error_answered_as_a_page_is_an_error() {
        assert!(refused(OiVenue::BybitUsdt, &json!({"retCode": 10006, "retMsg": "Too many visits"})).is_some());
        assert!(refused(OiVenue::BybitUsdt, &json!({"retCode": 0, "result": {"list": []}})).is_none());
        assert!(refused(OiVenue::OkxUsd, &json!({"code": "50011", "msg": "Too Many Requests", "data": []})).is_some());
        assert!(refused(OiVenue::OkxUsd, &json!({"code": "0", "data": []})).is_none());
        assert!(refused(OiVenue::BinanceUsdt, &json!([])).is_none());
        // A contract the venue does not have (gold has no coin-margined swap) is not listed: on a
        // first page, nothing to read rather than a read that failed.
        assert!(not_listed(OiVenue::BybitUsd, &json!({"retCode": 10001, "retMsg": "params error: Symbol Is Invalid"})));
        assert!(not_listed(OiVenue::OkxUsd, &json!({"code": "51001", "msg": "Instrument ID, Instrument ID code, or Spread ID doesn't exist."})));
        assert!(!not_listed(OiVenue::BybitUsdt, &json!({"retCode": 10006, "retMsg": "Too many visits"})));
        assert!(!not_listed(OiVenue::OkxUsd, &json!({"code": "50011", "msg": "Too Many Requests"})));
    }

    #[test]
    fn only_binance_bybit_and_okx_are_put_together() {
        assert_eq!(window(OiVenue::BybitUsdt), Some(Window::SincePeriod));
        assert_eq!(window(OiVenue::OkxUsd), Some(Window::Rolling));
        assert_eq!(window(OiVenue::Deribit), None);
        assert_eq!(window(OiVenue::Hyperliquid), None);
    }
}
