// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

//! A forward record of three drives on Bitcoin's fifteen-minute and hourly
//! bars, for the study that asked whether they are worth trading there
//! (`.claude/docs/specs/2027-01-02-btc-intraday-study-design.md`). Nothing
//! here is shown or told: the rows are read from the database.
//!
//! A minute after each bar closes, the last thousand closed bars of Binance's
//! BTCUSDT perpetual are replayed (`drives::history`, the four-hour rules the
//! study used) and each turn is kept once, entered at the close of the bar
//! that first saw it, under the live levels. With it go two of the study's
//! filters: a WaveTrend divergence confirmed between the third drive and the
//! turn (F2), and open interest rising into the third push while spot takers
//! sold into it, or bought into a fall (F3). Each later close plays the trade
//! on five-minute bars under the plans the study compared, until each is out:
//! the product's own (M0), one R (V1), two R with the stop to the entry at one
//! (V2), the third take-profit with the stop to the entry at the second (V3),
//! and V1 entered once WaveTrend has crossed the trade's way (F1). What they
//! earned after fees and funding is worked out from the parts kept.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail};
use serde_json::{json, Value};
use tradoor_core::{Candle, Interval};
use tradoor_limits::Limited;
use tradoor_store::now_ms;
use tradoor_venues::{binance, MarketRef};

use crate::dns::Doh;
use crate::drives::{self, Levels, Side};

const PERP: &str = "binance-perp:BTCUSDT";
const SPOT: &str = "binance-spot:BTCUSDT";
/// Closed bars replayed at each close: ten days of fifteen minutes, six weeks of hours.
const BARS: u32 = 1000;
/// Bars at the start of a read that only warm the indicators up.
const WARM_BARS: usize = 200;
/// How long after a bar closes it is read.
const SETTLE_MS: i64 = 60_000;
const FIVE_MS: i64 = 5 * 60_000;
/// Bars after the turn F1 waits for WaveTrend to cross.
const F1_BARS: usize = 6;
/// The open interest rise into the third push F3 asks for.
const F3_OI: f64 = 0.003;

pub(crate) const TABLE: &str = "CREATE TABLE IF NOT EXISTS drives_forward (
    frame TEXT NOT NULL,
    side TEXT NOT NULL,
    third_at BIGINT NOT NULL,
    second_at BIGINT NOT NULL,
    turn_at BIGINT NOT NULL,
    entry_at BIGINT NOT NULL,
    entry DOUBLE PRECISION NOT NULL,
    extreme DOUBLE PRECISION NOT NULL,
    pullback DOUBLE PRECISION NOT NULL,
    atr DOUBLE PRECISION NOT NULL,
    score INT NOT NULL,
    tp DOUBLE PRECISION[] NOT NULL,
    sl DOUBLE PRECISION NOT NULL,
    passed BOOLEAN NOT NULL,
    f2 BOOLEAN NOT NULL,
    f3 BOOLEAN,
    f3_oi DOUBLE PRECISION,
    f3_imb DOUBLE PRECISION,
    outcomes JSONB NOT NULL DEFAULT '{}',
    done BOOLEAN NOT NULL DEFAULT false,
    logged_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    PRIMARY KEY (frame, side, third_at)
);";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frame {
    M15,
    H1,
}

impl Frame {
    const ALL: [Frame; 2] = [Frame::M15, Frame::H1];

    fn id(self) -> &'static str {
        match self {
            Frame::M15 => "15m",
            Frame::H1 => "1h",
        }
    }

    fn interval(self) -> Interval {
        match self {
            Frame::M15 => Interval::M15,
            Frame::H1 => Interval::H1,
        }
    }

    fn step(self) -> i64 {
        match self {
            Frame::M15 => 15 * 60_000,
            Frame::H1 => 3_600_000,
        }
    }
}

// --- the pure part: turns, filters and trades ---------------------------------

/// A turn as the study trades it: the bar that first saw it, its drives, and the live levels from its close.
#[derive(Clone, Debug, PartialEq)]
struct Turn {
    side: Side,
    at: usize,
    second: usize,
    third: usize,
    entry: f64,
    extreme: f64,
    pullback: f64,
    atr: f64,
    score: u32,
    lv: Levels,
    /// The first take-profit already behind the entry: the study leaves these out.
    passed: bool,
}

fn turns(bars: &[Candle], taker: Option<&[f64]>) -> Vec<Turn> {
    let mut out = Vec::new();
    for side in [Side::Bear, Side::Bull] {
        for (at, f) in drives::history(bars, taker, side) {
            let entry = bars[at].close;
            let lv = drives::levels(side, entry, f.extreme, f.pullback, f.atr);
            let passed = if side == Side::Bear { entry <= lv.tp[0] } else { entry >= lv.tp[0] };
            out.push(Turn { side, at, second: f.drives[1].index, third: f.drives[2].index, entry, extreme: f.extreme, pullback: f.pullback, atr: f.atr, score: f.score, lv, passed });
        }
    }
    out
}

/// `ta.ema` over a series that may start empty: seeded with the mean of its first `len` values.
fn ema(src: &[Option<f64>], len: usize) -> Vec<Option<f64>> {
    let alpha = 2.0 / (len as f64 + 1.0);
    let (mut out, mut prev, mut sum, mut run) = (vec![None; src.len()], None::<f64>, 0.0, 0);
    for (i, v) in src.iter().enumerate() {
        let Some(v) = *v else { continue };
        prev = match prev {
            Some(p) => Some(alpha * v + (1.0 - alpha) * p),
            None => {
                sum += v;
                run += 1;
                (run == len).then(|| sum / len as f64)
            }
        };
        out[i] = prev;
    }
    out
}

fn sma(src: &[Option<f64>], len: usize) -> Vec<Option<f64>> {
    (0..src.len()).map(|i| if i + 1 < len { None } else { src[i + 1 - len..=i].iter().copied().sum::<Option<f64>>().map(|s| s / len as f64) }).collect()
}

/// WaveTrend as `wavetrendmtf.frost` draws it: the wave, and its three-bar signal.
fn wavetrend(bars: &[Candle]) -> (Vec<Option<f64>>, Vec<Option<f64>>) {
    let hlc3: Vec<Option<f64>> = bars.iter().map(|b| Some((b.high + b.low + b.close) / 3.0)).collect();
    let esa = ema(&hlc3, 9);
    let dev: Vec<Option<f64>> = hlc3.iter().zip(&esa).map(|(h, e)| Some((h.unwrap() - (*e)?).abs())).collect();
    let d = ema(&dev, 9);
    let ci: Vec<Option<f64>> = (0..bars.len())
        .map(|i| {
            let (h, e, d) = (hlc3[i]?, esa[i]?, d[i]?);
            Some(if d > 0.0 { (h - e) / (0.015 * d) } else { 0.0 })
        })
        .collect();
    let wave = ema(&ci, 12);
    let signal = sma(&wave, 3);
    (wave, signal)
}

/// The bars on which the script's `divSide` confirms a divergence of one side:
/// a pivot of the signal, two bars either side, past a zone's line, diverging
/// from the zone's last pivot within sixty bars.
fn divergences(bars: &[Candle], signal: &[Option<f64>], bear: bool) -> Vec<bool> {
    let side = if bear { 1.0 } else { -1.0 };
    // Per zone: its line, and its last pivot's signal, price and bar.
    let mut zones = [(53.0, None::<(f64, f64, usize)>), (if bear { 45.0 } else { 65.0 }, None)];
    let mut out = vec![false; bars.len()];
    for (i, confirmed) in out.iter_mut().enumerate().skip(6) {
        let c = i - 2;
        let Some(w) = signal[c - 2..=c + 2].iter().copied().collect::<Option<Vec<f64>>>() else { continue };
        let centre = w[2];
        if !w.iter().enumerate().all(|(k, &v)| k == 2 || if bear { v < centre } else { v > centre }) {
            continue;
        }
        let tip = bars[c - 3..=c].iter().map(|b| if bear { b.high } else { b.low }).fold(if bear { f64::MIN } else { f64::MAX }, |a, v| if bear { a.max(v) } else { a.min(v) });
        let reach = side * centre;
        for (line, last) in zones.iter_mut() {
            if reach >= *line {
                if let Some((w1, p1, b1)) = *last
                    && c - b1 <= 60
                    && side * tip > side * p1
                    && reach < side * w1
                {
                    *confirmed = true;
                }
                *last = Some((centre, tip, c));
            }
        }
    }
    out
}

/// Where F1 enters: the close of the first bar from the turn's on, six at most,
/// with the wave on the trade's side of its signal, the signal on the trade's
/// side of zero, and a cross the trade's way since the third drive.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Trigger {
    /// At that bar's close.
    At(usize),
    /// Not within the six bars.
    None,
    /// The bars it waits for are not all closed.
    Waiting,
}

fn f1_trigger(turn: &Turn, wave: &[Option<f64>], signal: &[Option<f64>]) -> Trigger {
    let bull = turn.side == Side::Bull;
    let pair = |j: usize| Some((wave.get(j).copied()??, signal.get(j).copied()??));
    let on_side = |j: usize| pair(j).is_some_and(|(w, s)| if bull { w > s && s < 0.0 } else { w < s && s > 0.0 });
    let crossed = |k: usize| match (pair(k), k.checked_sub(1).and_then(pair)) {
        (Some((w, s)), Some((w0, s0))) => if bull { w > s && w0 <= s0 } else { w < s && w0 >= s0 },
        _ => false,
    };
    for j in turn.at..=turn.at + F1_BARS {
        if j >= wave.len() {
            return Trigger::Waiting;
        }
        if on_side(j) && (turn.third.max(1)..=j).any(crossed) {
            return Trigger::At(j);
        }
    }
    Trigger::None
}

/// The third push's first bar: the low between the second and third drives, or the high for a fall.
fn third_push(turn: &Turn, bars: &[Candle]) -> Option<usize> {
    let span = turn.second + 1..turn.third;
    if turn.side == Side::Bear { span.min_by(|&a, &b| bars[a].low.total_cmp(&bars[b].low)) } else { span.max_by(|&a, &b| bars[a].high.total_cmp(&bars[b].high)) }
}

/// F3 from its two inputs: open interest's change over the third push, and spot takers' imbalance there.
fn f3_state(side: Side, oi_change: f64, imbalance: f64) -> bool {
    oi_change >= F3_OI && if side == Side::Bear { imbalance <= 0.0 } else { imbalance >= 0.0 }
}

/// Bought less sold over all traded, of spot bars with their taker buys.
fn imbalance(spot: &[Candle], taker: &[f64]) -> Option<f64> {
    let volume: f64 = spot.iter().map(|b| b.volume).sum();
    (volume > 0.0).then(|| spot.iter().zip(taker).map(|(b, t)| 2.0 * t - b.volume).sum::<f64>() / volume)
}

/// How a trade is closed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Plan {
    /// The product's: half at the first take-profit and the stop to the entry, a quarter at each other.
    Partials([f64; 3]),
    /// All at once at `target`; once `even` is reached, the stop moves to the entry from the next bar on.
    Single { target: f64, even: Option<f64> },
}

/// A trade's closing: what it came to, and each part's share, price, time and kind.
#[derive(Clone, Debug, PartialEq)]
struct Exit {
    result: &'static str,
    parts: Vec<(f64, f64, i64, &'static str)>,
    /// Closed, or its time is up; otherwise still open.
    done: bool,
}

const SHARES: [f64; 3] = [0.5, 0.25, 0.25];

/// The trade over `path`, the five-minute bars of its time that have closed;
/// `whole` when they are all of it. A bar reaching the stop and a target both
/// counts as the stop.
fn play(side: Side, entry: f64, sl: f64, plan: Plan, path: &[Candle], whole: bool) -> Exit {
    let bear = side == Side::Bear;
    let reached = |with: f64, price: f64| if bear { with <= price } else { with >= price };
    let (mut stop, mut taken, mut armed, mut parts) = (sl, 0usize, false, Vec::new());
    for b in path {
        let (with, against) = if bear { (b.low, b.high) } else { (b.high, b.low) };
        let t = b.open_time;
        let stopped = if bear { against >= stop } else { against <= stop };
        if stopped {
            return match plan {
                Plan::Partials(_) => {
                    parts.push((SHARES[taken..].iter().sum(), stop, t, if taken == 0 { "stop" } else { "be" }));
                    Exit { result: ["stop", "tp1", "tp2"][taken], parts, done: true }
                }
                Plan::Single { .. } => {
                    let kind = if armed { "be" } else { "stop" };
                    Exit { result: kind, parts: vec![(1.0, stop, t, kind)], done: true }
                }
            };
        }
        match plan {
            Plan::Partials(tp) => {
                while taken < 3 && reached(with, tp[taken]) {
                    parts.push((SHARES[taken], tp[taken], t, "tp"));
                    taken += 1;
                    stop = entry;
                }
                if taken == 3 {
                    return Exit { result: "tp3", parts, done: true };
                }
            }
            Plan::Single { target, even } => {
                if reached(with, target) {
                    return Exit { result: "target", parts: vec![(1.0, target, t, "tp")], done: true };
                }
                if !armed && even.is_some_and(|e| reached(with, e)) {
                    armed = true;
                    stop = entry;
                }
            }
        }
    }
    let Some(last) = path.last().filter(|_| whole) else { return Exit { result: "open", parts, done: false } };
    let rest = match plan {
        Plan::Partials(_) => SHARES[taken..].iter().sum(),
        Plan::Single { .. } => 1.0,
    };
    parts.push((rest, last.close, last.open_time, "time"));
    let result = match plan {
        Plan::Partials(_) => ["expired", "tp1", "tp2"][taken],
        Plan::Single { .. } => "time",
    };
    Exit { result, parts, done: true }
}

/// The parts' result over the whole position, in R, before fees and funding.
fn gross_r(side: Side, entry: f64, sl: f64, parts: &[(f64, f64, i64, &str)]) -> f64 {
    let dir = if side == Side::Bear { -1.0 } else { 1.0 };
    parts.iter().map(|(share, price, _, _)| share * dir * (price - entry)).sum::<f64>() / (entry - sl).abs()
}

/// The study's plans: their bars, and how they close a trade entered at `entry`.
fn variants(turn: &Turn, entry: f64) -> [(&'static str, usize, Plan); 4] {
    let dir = if turn.side == Side::Bear { -1.0 } else { 1.0 };
    let r = (entry - turn.lv.sl).abs();
    [
        ("M0", 24, Plan::Partials(turn.lv.tp)),
        ("V1", 24, Plan::Single { target: entry + dir * r, even: None }),
        ("V2", 48, Plan::Single { target: entry + 2.0 * dir * r, even: Some(entry + dir * r) }),
        ("V3", 48, Plan::Single { target: turn.lv.tp[2], even: Some(turn.lv.tp[1]) }),
    ]
}

/// F1's plan: the management the study chose on its development period, on both lengths.
const F1_PLAN: &str = "V1";

fn exit_json(side: Side, entry: f64, entry_at: i64, sl: f64, exit: &Exit) -> Value {
    let parts: Vec<Value> = exit.parts.iter().map(|(s, p, t, k)| json!([s, p, t, k])).collect();
    json!({"result": exit.result, "entry": entry, "entry_at": entry_at, "r": gross_r(side, entry, sl, &exit.parts), "parts": parts, "done": exit.done})
}

/// Every plan's state for a turn: `bars` the length's bars the turn was found
/// in, `five` the five-minute bars from its entry on, `now` the newest close.
/// Returns them as kept, and whether all are done.
fn outcomes(turn: &Turn, bars: &[Candle], step: i64, five: &[Candle], now: i64) -> (Value, bool) {
    let entry_at = bars[turn.at].open_time + step;
    let window = |from: i64, count: usize| {
        let until = from + count as i64 * step;
        let path: Vec<Candle> = five.iter().filter(|b| b.open_time >= from && b.open_time < until && b.open_time + FIVE_MS <= now).copied().collect();
        (path, until <= now)
    };
    let mut kept = serde_json::Map::new();
    let mut done = true;
    for (id, count, plan) in variants(turn, turn.entry) {
        let (path, whole) = window(entry_at, count);
        let exit = play(turn.side, turn.entry, turn.lv.sl, plan, &path, whole);
        done &= exit.done;
        kept.insert(id.into(), exit_json(turn.side, turn.entry, entry_at, turn.lv.sl, &exit));
    }
    let (wave, signal) = wavetrend(bars);
    let f1 = match f1_trigger(turn, &wave, &signal) {
        Trigger::Waiting => {
            done = false;
            json!({"result": "waiting"})
        }
        Trigger::None => json!({"result": "none"}),
        Trigger::At(j) => {
            let at = bars[j].open_time + step;
            // Price through the stop or the first take-profit before that close: no entry.
            let (before, _) = window(entry_at, j - turn.at);
            let bear = turn.side == Side::Bear;
            let spoilt = before.iter().any(|b| if bear { b.high >= turn.lv.sl || b.low <= turn.lv.tp[0] } else { b.low <= turn.lv.sl || b.high >= turn.lv.tp[0] });
            if spoilt {
                json!({"result": "none", "spoilt": true})
            } else {
                let entry = bars[j].close;
                let (_, count, plan) = variants(turn, entry).into_iter().find(|v| v.0 == F1_PLAN).expect("a plan");
                let (path, whole) = window(at, count);
                let exit = play(turn.side, entry, turn.lv.sl, plan, &path, whole);
                done &= exit.done;
                exit_json(turn.side, entry, at, turn.lv.sl, &exit)
            }
        }
    };
    kept.insert("F1".into(), f1);
    (Value::Object(kept), done)
}

// --- the record --------------------------------------------------------------------

pub fn start(pool: deadpool_postgres::Pool, doh: &Arc<Doh>) {
    let http = reqwest::Client::builder().dns_resolver(doh.resolver()).timeout(Duration::from_secs(20)).build().unwrap_or_default();
    tokio::spawn(async move {
        // A moment after a start for the database.
        tokio::time::sleep(Duration::from_secs(45)).await;
        let recorder = Recorder { pool, http };
        let (mut made, mut read) = (false, [0i64; 2]);
        loop {
            if !made {
                match recorder.pool.get().await {
                    Ok(client) => match client.batch_execute(TABLE).await {
                        Ok(()) => made = true,
                        Err(e) => tracing::warn!(error = %e, "drives forward table"),
                    },
                    Err(e) => tracing::warn!(error = %e, "drives forward database"),
                }
            }
            if made {
                for (i, frame) in Frame::ALL.into_iter().enumerate() {
                    let bar = (now_ms() - SETTLE_MS).div_euclid(frame.step()) * frame.step();
                    if bar > read[i] {
                        match recorder.record(frame, bar).await {
                            Ok(()) => read[i] = bar,
                            Err(e) => tracing::warn!(error = %e, frame = frame.id(), "drives forward"),
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}

struct Recorder {
    pool: deadpool_postgres::Pool,
    http: reqwest::Client,
}

impl Recorder {
    async fn get(&self, url: &str) -> anyhow::Result<String> {
        let resp = self.http.get(url).send_limited().await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            bail!("{status} from {url}");
        }
        Ok(body)
    }

    /// Closed bars of `market` from `start` (or the newest `count`) up to the close `until`, with their taker buys.
    async fn klines(&self, market: &str, interval: Interval, step: i64, start: Option<i64>, count: u32, until: i64) -> anyhow::Result<(Vec<Candle>, Vec<f64>)> {
        let m = MarketRef::parse(market).ok_or_else(|| anyhow!("{market} is not a market"))?;
        let base = if market == SPOT { binance::SPOT_REST } else { binance::PERP_REST };
        let body = self.get(&binance::klines_url(base, &m, interval, start, None, count)).await?;
        let mut klines = binance::parse_klines(&body)?;
        klines.retain(|k| k.open_time.saturating_add(step) <= until);
        let (bars, taker) = crate::signals::candles_of(&klines)?;
        Ok((bars, taker.ok_or_else(|| anyhow!("{market} without taker buys"))?))
    }

    /// Binance's open interest at the five minutes of `at`, or the ten before; none past its thirty days.
    async fn oi_at(&self, at: i64) -> anyhow::Result<Option<f64>> {
        let body = self.get(&format!("{}/futures/data/openInterestHist?symbol=BTCUSDT&period=5m&limit=3&startTime={}&endTime={at}", binance::PERP_REST, at - 2 * FIVE_MS)).await?;
        let rows = crate::open_interest::parse_binance_history(&serde_json::from_str(&body)?);
        Ok(rows.iter().filter(|(t, _)| *t <= at).max_by_key(|(t, _)| *t).map(|(_, oi)| *oi))
    }

    /// F3's inputs for a turn: open interest's change and spot's imbalance over the third push.
    async fn f3_inputs(&self, turn: &Turn, bars: &[Candle], frame: Frame, until: i64) -> anyhow::Result<Option<(f64, f64)>> {
        let Some(p) = third_push(turn, bars) else { return Ok(None) };
        let step = frame.step();
        let (from, to) = (bars[p].open_time + step, bars[turn.third].open_time + step);
        let (Some(o0), Some(o1)) = (self.oi_at(from).await?, self.oi_at(to).await?) else { return Ok(None) };
        let count = turn.third - p + 1;
        let (spot, taker) = self.klines(SPOT, frame.interval(), step, Some(bars[p].open_time), count as u32, until).await?;
        let spot_in: Vec<usize> = (0..spot.len()).filter(|&i| spot[i].open_time >= bars[p].open_time && spot[i].open_time <= bars[turn.third].open_time).collect();
        if spot_in.len() != count {
            return Ok(None);
        }
        let (s, t): (Vec<Candle>, Vec<f64>) = spot_in.iter().map(|&i| (spot[i], taker[i])).unzip();
        Ok(imbalance(&s, &t).map(|imb| (o1 / o0 - 1.0, imb)))
    }

    async fn record(&self, frame: Frame, bar: i64) -> anyhow::Result<()> {
        let step = frame.step();
        let (bars, taker) = self.klines(PERP, frame.interval(), step, None, BARS, bar).await?;
        if bars.len() <= WARM_BARS {
            bail!("only {} bars", bars.len());
        }
        let found: Vec<Turn> = turns(&bars, Some(&taker)).into_iter().filter(|t| t.at >= WARM_BARS).collect();
        let client = self.pool.get().await?;
        let (_, signal) = wavetrend(&bars);
        let (bear_div, bull_div) = (divergences(&bars, &signal, true), divergences(&bars, &signal, false));
        let now = now_ms();
        for turn in &found {
            let third_at = bars[turn.third].open_time;
            let known = client.query_opt("SELECT 1 FROM drives_forward WHERE frame = $1 AND side = $2 AND third_at = $3", &[&frame.id(), &turn.side.id(), &third_at]).await?;
            if known.is_some() {
                continue;
            }
            let div = if turn.side == Side::Bear { &bear_div } else { &bull_div };
            let f2 = div[turn.third..=turn.at].iter().any(|&d| d);
            let f3 = match self.f3_inputs(turn, &bars, frame, bar).await {
                Ok(f) => f,
                Err(e) => {
                    tracing::warn!(error = %e, "drives forward flow");
                    None
                }
            };
            client
                .execute(
                    "INSERT INTO drives_forward (frame, side, third_at, second_at, turn_at, entry_at, entry, extreme, pullback, atr, score, tp, sl, passed, f2, f3, f3_oi, f3_imb, done, logged_at, updated_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $14, $19, $19) ON CONFLICT DO NOTHING",
                    &[
                        &frame.id(),
                        &turn.side.id(),
                        &third_at,
                        &bars[turn.second].open_time,
                        &bars[turn.at].open_time,
                        &(bars[turn.at].open_time + step),
                        &turn.entry,
                        &turn.extreme,
                        &turn.pullback,
                        &turn.atr,
                        &(turn.score as i32),
                        &turn.lv.tp.to_vec(),
                        &turn.lv.sl,
                        &turn.passed,
                        &f2,
                        &f3.map(|(oi, imb)| f3_state(turn.side, oi, imb)),
                        &f3.map(|f| f.0),
                        &f3.map(|f| f.1),
                        &now,
                    ],
                )
                .await?;
        }
        // The trades still running, played on from what was kept of them.
        let open = client
            .query("SELECT side, third_at, second_at, turn_at, entry, extreme, pullback, atr, score, tp, sl FROM drives_forward WHERE frame = $1 AND NOT done", &[&frame.id()])
            .await?;
        let index = |at: i64| bars.iter().position(|b| b.open_time == at);
        for row in open {
            let (side, third_at): (String, i64) = (row.get(0), row.get(1));
            let (Some(second), Some(at), Some(third)) = (index(row.get(2)), index(row.get(3)), index(third_at)) else {
                // Past the bars read, after a long pause: closed as it stands.
                client
                    .execute("UPDATE drives_forward SET done = true, outcomes = outcomes || '{\"lost\": true}'::jsonb, updated_at = $4 WHERE frame = $1 AND side = $2 AND third_at = $3", &[&frame.id(), &side, &third_at, &now])
                    .await?;
                continue;
            };
            let tp: Vec<f64> = row.get(9);
            let turn = Turn {
                side: if side == "bear" { Side::Bear } else { Side::Bull },
                at,
                second,
                third,
                entry: row.get(4),
                extreme: row.get(5),
                pullback: row.get(6),
                atr: row.get(7),
                score: row.get::<_, i32>(8) as u32,
                lv: Levels { tp: [tp[0], tp[1], tp[2]], sl: row.get(10) },
                passed: false,
            };
            let entry_at = bars[at].open_time + step;
            let (five, _) = self.klines(PERP, Interval::M5, FIVE_MS, Some(entry_at), 1000, now).await?;
            let (kept, done) = outcomes(&turn, &bars, step, &five, now);
            client
                .execute("UPDATE drives_forward SET outcomes = $4, done = $5, updated_at = $6 WHERE frame = $1 AND side = $2 AND third_at = $3", &[&frame.id(), &side, &third_at, &kept, &done, &now])
                .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const M15: i64 = 15 * 60_000;

    fn bar(i: usize, high: f64, low: f64, close: f64) -> Candle {
        Candle { open_time: i as i64 * FIVE_MS, open: close, high, low, close, volume: 1.0, quote_volume: None, taker_buy: None }
    }

    /// The study's synthetic series: a growing slow wave with a fast one on it.
    fn waves() -> Vec<Candle> {
        (0..300)
            .map(|i| {
                let x = i as f64;
                let c = 100.0 + 10.0 * (x / 7.0).sin() * (1.0 + x / 300.0) + 3.0 * (x / 2.3).sin();
                Candle { open_time: i as i64 * M15, open: c, high: c + 1.0 + 0.3 * x.sin(), low: c - 1.0, close: c, volume: 1.0, quote_volume: None, taker_buy: None }
            })
            .collect()
    }

    #[test]
    fn wavetrend_matches_the_study() {
        let (wave, signal) = wavetrend(&waves());
        assert_eq!(wave.iter().position(Option::is_some), Some(27));
        assert_eq!(signal.iter().position(Option::is_some), Some(29));
        for (i, w, s) in [(40, -37.393478, -44.157968), (120, -52.777473, -55.005615), (299, -59.754116, -60.79987)] {
            assert!((wave[i].unwrap() - w).abs() < 1e-5, "wave at {i}: {:?}", wave[i]);
            assert!((signal[i].unwrap() - s).abs() < 1e-5, "signal at {i}: {:?}", signal[i]);
        }
    }

    #[test]
    fn divergences_match_the_study() {
        let bars = waves();
        let (_, signal) = wavetrend(&bars);
        let at = |bear| divergences(&bars, &signal, bear).iter().enumerate().filter(|(_, d)| **d).map(|(i, _)| i).collect::<Vec<_>>();
        assert_eq!(at(true), [62, 96, 105, 148, 192, 235]);
        assert_eq!(at(false), [118, 127, 170, 213]);
    }

    fn turn(side: Side, entry: f64, tp: [f64; 3], sl: f64) -> Turn {
        Turn { side, at: 10, second: 2, third: 8, entry, extreme: sl, pullback: tp[2], atr: 1.0, score: 50, lv: Levels { tp, sl }, passed: false }
    }

    #[test]
    fn one_r_closes_whole_at_the_target_and_the_stop_comes_first_in_a_bar_with_both() {
        let t = turn(Side::Bull, 100.0, [101.0, 102.0, 104.0], 98.0);
        let [_, (_, _, v1), _, _] = variants(&t, 100.0);
        let up = [bar(0, 100.5, 99.5, 100.0), bar(1, 102.1, 100.0, 102.0)];
        let won = play(Side::Bull, 100.0, 98.0, v1, &up, false);
        assert_eq!((won.result, won.parts.clone(), won.done), ("target", vec![(1.0, 102.0, FIVE_MS, "tp")], true));
        assert_eq!(gross_r(Side::Bull, 100.0, 98.0, &won.parts), 1.0);
        let both = [bar(0, 102.5, 97.5, 100.0)];
        assert_eq!(play(Side::Bull, 100.0, 98.0, v1, &both, false).result, "stop");
    }

    #[test]
    fn two_r_moves_the_stop_to_the_entry_from_the_bar_after_one_r() {
        let t = turn(Side::Bear, 100.0, [99.0, 98.0, 96.0], 102.0);
        let [_, _, (_, _, v2), _] = variants(&t, 100.0);
        // One R down, back up through the entry in the same bar: still the old stop; the next bar's rise is the even stop.
        let path = [bar(0, 100.5, 97.9, 100.2), bar(1, 100.1, 99.0, 100.0)];
        let exit = play(Side::Bear, 100.0, 102.0, v2, &path, true);
        assert_eq!((exit.result, exit.parts[0].1), ("be", 100.0));
        assert_eq!(gross_r(Side::Bear, 100.0, 102.0, &exit.parts), 0.0);
    }

    #[test]
    fn the_product_plan_takes_partials_and_a_trade_left_open_is_closed_only_when_its_time_is_up() {
        let t = turn(Side::Bull, 100.0, [101.0, 102.0, 104.0], 98.0);
        let [(_, _, m0), _, _, (_, _, v3)] = variants(&t, 100.0);
        let path = [bar(0, 101.2, 99.8, 101.0), bar(1, 101.5, 100.5, 101.4)];
        let open = play(Side::Bull, 100.0, 98.0, m0, &path, false);
        assert_eq!((open.result, open.done, open.parts.len()), ("open", false, 1));
        let closed = play(Side::Bull, 100.0, 98.0, m0, &path, true);
        assert_eq!((closed.result, closed.done), ("tp1", true));
        assert_eq!(closed.parts, vec![(0.5, 101.0, 0, "tp"), (0.5, 101.4, FIVE_MS, "time")]);
        assert!((gross_r(Side::Bull, 100.0, 98.0, &closed.parts) - 0.6).abs() < 1e-12);
        // V3 aims at the third take-profit; the second moves its stop.
        let v3_path = [bar(0, 102.2, 99.9, 102.0), bar(1, 102.0, 99.9, 100.5)];
        assert_eq!(play(Side::Bull, 100.0, 98.0, v3, &v3_path, true).result, "be");
    }

    #[test]
    fn f1_waits_for_the_cross_and_gives_up_after_six_bars() {
        let mut t = turn(Side::Bull, 100.0, [101.0, 102.0, 104.0], 98.0);
        t.third = 8;
        t.at = 10;
        let (below, above) = (Some(-10.0), Some(-5.0));
        let mut wave = vec![below; 20];
        let signal = vec![Some(-8.0); 20];
        wave[13] = above;
        wave[14] = above;
        assert_eq!(f1_trigger(&t, &wave, &signal), Trigger::At(13));
        assert_eq!(f1_trigger(&t, &wave[..12], &signal[..12]), Trigger::Waiting);
        let flat = vec![below; 20];
        assert_eq!(f1_trigger(&t, &flat, &signal), Trigger::None);
        // Above its signal but the signal over zero: not the trade's side.
        let high = vec![Some(8.0); 20];
        let mut wave = vec![Some(5.0); 20];
        wave[12] = Some(9.0);
        assert_eq!(f1_trigger(&t, &wave, &high), Trigger::None);
    }

    #[test]
    fn f3_asks_for_leverage_in_and_spot_against_the_push() {
        assert!(f3_state(Side::Bear, 0.004, -0.01));
        assert!(!f3_state(Side::Bear, 0.004, 0.01));
        assert!(!f3_state(Side::Bear, 0.002, -0.01));
        assert!(f3_state(Side::Bull, 0.003, 0.02));
        let spot = [bar(0, 1.0, 1.0, 1.0), bar(1, 1.0, 1.0, 1.0)];
        assert_eq!(imbalance(&spot, &[0.25, 0.25]), Some(-0.5));
    }

    /// The test series of `drives`: three pushes up to 120 on four-hour bars, then the fall.
    fn three_up() -> Vec<Candle> {
        let corners = [(0usize, 95.0), (60, 110.0), (75, 100.0), (90, 115.0), (105, 105.0), (120, 120.0), (126, 114.0), (150, 104.0)];
        let mut closes = Vec::new();
        for pair in corners.windows(2) {
            let ((i0, p0), (i1, p1)) = (pair[0], pair[1]);
            for i in i0..i1 {
                closes.push(p0 + (p1 - p0) * (i - i0) as f64 / (i1 - i0) as f64);
            }
        }
        closes.push(104.0);
        closes
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let close = if corners.iter().any(|&(q, _)| i.abs_diff(q) <= 2) { p } else { p + if i % 2 == 0 { 0.9 } else { -0.9 } };
                Candle { open_time: i as i64 * M15, open: close, high: close + 0.5, low: close - 0.5, close, volume: 100.0, quote_volume: None, taker_buy: None }
            })
            .collect()
    }

    #[test]
    fn a_turn_is_entered_at_the_close_of_the_bar_that_first_saw_it_under_the_live_levels() {
        let bars = three_up();
        let found = turns(&bars, None);
        assert_eq!(found.len(), 1);
        let t = &found[0];
        assert_eq!((t.side, t.at, t.second, t.third), (Side::Bear, 122, 90, 120));
        assert_eq!(t.entry, bars[122].close);
        assert_eq!(t.lv, drives::levels(Side::Bear, t.entry, t.extreme, t.pullback, t.atr));
        assert_eq!(third_push(t, &bars), Some(105));
    }

    #[test]
    fn outcomes_stay_open_until_every_plan_is_out() {
        let bars = three_up();
        let t = turns(&bars, None).remove(0);
        let entry_at = bars[t.at].open_time + M15;
        // Five-minute bars drifting down from the entry, an hour of them.
        let five: Vec<Candle> = (0..12).map(|i| Candle { open_time: entry_at + i * FIVE_MS, open: t.entry, high: t.entry + 0.1, low: t.entry - 0.1 - 0.01 * i as f64, close: t.entry - 0.01 * i as f64, volume: 1.0, quote_volume: None, taker_buy: None }).collect();
        let (kept, done) = outcomes(&t, &bars, M15, &five, entry_at + 12 * FIVE_MS);
        assert!(!done);
        for id in ["M0", "V1", "V2", "V3"] {
            assert_eq!(kept[id]["result"], "open", "{id}: {kept}");
            assert_eq!(kept[id]["entry_at"], entry_at);
        }
        assert!(kept["F1"]["result"].is_string());
    }

    #[tokio::test]
    #[ignore = "needs a Postgres at DATABASE_URL"]
    async fn the_table_is_made_once_and_keeps_a_turn_once() {
        let url = std::env::var("DATABASE_URL").unwrap();
        let pool = deadpool_postgres::Config { url: Some(url), ..Default::default() }.create_pool(Some(deadpool_postgres::Runtime::Tokio1), tokio_postgres::NoTls).unwrap();
        let client = pool.get().await.unwrap();
        client.batch_execute(TABLE).await.unwrap();
        client.batch_execute(TABLE).await.unwrap();
        client.execute("DELETE FROM drives_forward WHERE frame = 'test'", &[]).await.unwrap();
        let insert = "INSERT INTO drives_forward (frame, side, third_at, second_at, turn_at, entry_at, entry, extreme, pullback, atr, score, tp, sl, passed, f2, f3, f3_oi, f3_imb, done, logged_at, updated_at)
             VALUES ('test', 'bear', 1, 0, 2, 3, 100.0, 101.0, 95.0, 1.0, 50, $1, 102.5, false, false, NULL, NULL, NULL, false, 4, 4) ON CONFLICT DO NOTHING";
        let tp = vec![99.0, 98.0, 95.0];
        assert_eq!(client.execute(insert, &[&tp]).await.unwrap(), 1);
        assert_eq!(client.execute(insert, &[&tp]).await.unwrap(), 0);
        let kept = json!({"V1": {"result": "target"}});
        client.execute("UPDATE drives_forward SET outcomes = $1, done = true WHERE frame = 'test'", &[&kept]).await.unwrap();
        let row = client.query_one("SELECT outcomes, done FROM drives_forward WHERE frame = 'test'", &[]).await.unwrap();
        assert_eq!(row.get::<_, Value>(0)["V1"]["result"], "target");
        assert!(row.get::<_, bool>(1));
        client.execute("DELETE FROM drives_forward WHERE frame = 'test'", &[]).await.unwrap();
    }
}
