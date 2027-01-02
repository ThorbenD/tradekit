// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

//! A forward record of three drives on Bitcoin's fifteen-minute and hourly
//! bars, for the study that asked whether they are worth trading there
//! (`.claude/docs/specs/2027-01-02-btc-intraday-study-design.md`). Nothing
//! here is shown or told: the rows are read from the database or, by the
//! admin, from `/api/admin/drives-forward`. Off unless `TRADOOR_DRIVES_FORWARD`
//! is set.
//!
//! A minute after each bar closes, the thousand closed bars of Binance's
//! BTCUSDT perpetual up to it are replayed (`drives::history`, the four-hour
//! rules the study used) and each turn is kept once, entered at the close of
//! the bar that first saw it, under the live levels. A turn is only taken from
//! past the first 480 bars of a read (the indicators' warm-up, the longest
//! pattern and what comes before its first drive), so a read covers 520 bars
//! of turns: five and a half days of fifteen minutes, three weeks of hours.
//! The last close read through is kept per length; after a pause the reads
//! walk on from it a page at a time, and the close the record began at is kept
//! from the first look on, so a forward case is known by its entry alone.
//!
//! With each turn go two of the study's filters: a WaveTrend divergence
//! confirmed between the third drive and the turn (F2), and open interest
//! rising into the third push while spot takers sold into it, or bought into a
//! fall (F3, read again a few times when Binance does not answer). Each later
//! close plays the trade on five-minute bars, gap-free from the entry or not
//! at all, under the plans the study compared, until each is out: the
//! product's own (M0), one R (V1), two R with the stop to the entry at one
//! (V2), the third take-profit with the stop to the entry at the second (V3),
//! and V1 entered once WaveTrend has crossed the trade's way (F1). A bar
//! Binance never had ends the plans it was needed for as `void`. What they
//! earned after fees and funding is worked out from the parts kept
//! (`scripts/drives-forward-eval.py`).
//!
//! The recorder has a connection of its own with a five-second limit on each
//! statement and holds it only while it writes; an error is logged and tried
//! again at the next close, and never reaches the rest of the server. Its
//! tables are the fork's own (`drives_forward.sql`, recorded in
//! `fork_schema`), not in `migrations/`: refinery stops the server on a
//! numbered migration of the fork's the day upstream numbers one the same.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use tradoor_core::{Candle, Interval};
use tradoor_limits::Limited;
use tradoor_store::now_ms;
use tradoor_venues::{binance, MarketRef};

use crate::api::AppState;
use crate::dns::Doh;
use crate::drives::{self, Levels, Side};

const PERP: &str = "binance-perp:BTCUSDT";
const SPOT: &str = "binance-spot:BTCUSDT";
/// Closed bars in a read: ten days of fifteen minutes, six weeks of hours.
const BARS: u32 = 1000;
/// Bars at the start of a read no turn is taken from: 200 to warm the
/// indicators, 240 from a pattern's first drive to its third, and the pivot
/// and look-back bars before the first.
const LEAD: usize = 480;
/// Closes a read moves on by.
const PAGE_BARS: i64 = BARS as i64 - LEAD as i64;
/// Reads per length and minute while catching up.
const PAGES: usize = 8;
/// How long after a bar closes it is read.
const SETTLE_MS: i64 = 60_000;
const FIVE_MS: i64 = 5 * 60_000;
/// How long a bar may be late before it is taken as one Binance does not have.
const GRACE_MS: i64 = 30 * 60_000;
/// Bars after the turn F1 waits for WaveTrend to cross.
const F1_BARS: usize = 6;
/// Unbroken bars before the third drive F1's WaveTrend needs: its averages then hold what a longer read gives.
const F1_WARM: usize = 200;
/// The open interest rise into the third push F3 asks for.
const F3_OI: f64 = 0.003;
/// The part of the third push's five-minute spot bars F3 needs, as in the study.
const F3_COVER: f64 = 0.9;
/// Reads of F3's inputs before they are taken as missing.
const F3_TRIES: i32 = 8;
/// How far back Binance keeps open interest's history, with a day to spare.
const OI_KEPT_MS: i64 = 29 * 86_400_000;
/// Tries of one request, a pause between them.
const TRIES: u32 = 3;
/// Rows a page of the admin's export.
const EXPORT_ROWS: i64 = 500;

/// The fork schema this release writes: `drives_forward.sql`.
const SCHEMA: &str = include_str!("drives_forward.sql");
const SCHEMA_NAME: &str = "drives_forward";
const SCHEMA_VERSION: i32 = 1;
const TABLES: [&str; 3] = ["drives_forward", "drives_forward_frame", "drives_forward_gap"];
/// Every column of `SCHEMA` as `information_schema` tells it: table, column, type, nullable.
const COLUMNS: &[(&str, &str, &str, bool)] = &[
    ("drives_forward", "atr", "double precision", false),
    ("drives_forward", "done", "boolean", false),
    ("drives_forward", "entry", "double precision", false),
    ("drives_forward", "entry_at", "bigint", false),
    ("drives_forward", "evaluated_to", "bigint", false),
    ("drives_forward", "extreme", "double precision", false),
    ("drives_forward", "f2", "boolean", false),
    ("drives_forward", "f3", "boolean", true),
    ("drives_forward", "f3_imb", "double precision", true),
    ("drives_forward", "f3_note", "text", true),
    ("drives_forward", "f3_oi", "double precision", true),
    ("drives_forward", "f3_status", "text", false),
    ("drives_forward", "f3_tries", "integer", false),
    ("drives_forward", "frame", "text", false),
    ("drives_forward", "logged_at", "bigint", false),
    ("drives_forward", "origin", "text", false),
    ("drives_forward", "outcomes", "jsonb", false),
    ("drives_forward", "passed", "boolean", false),
    ("drives_forward", "pullback", "double precision", false),
    ("drives_forward", "push_at", "bigint", true),
    ("drives_forward", "score", "integer", false),
    ("drives_forward", "second_at", "bigint", false),
    ("drives_forward", "side", "text", false),
    ("drives_forward", "sl", "double precision", false),
    ("drives_forward", "third_at", "bigint", false),
    ("drives_forward", "tp", "ARRAY", false),
    ("drives_forward", "turn_at", "bigint", false),
    ("drives_forward", "updated_at", "bigint", false),
    ("drives_forward_frame", "done_to", "bigint", true),
    ("drives_forward_frame", "frame", "text", false),
    ("drives_forward_frame", "started_at", "bigint", false),
    ("drives_forward_frame", "updated_at", "bigint", false),
    ("drives_forward_gap", "frame", "text", false),
    ("drives_forward_gap", "from_at", "bigint", false),
    ("drives_forward_gap", "seen_at", "bigint", false),
    ("drives_forward_gap", "to_at", "bigint", false),
];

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

    fn of(id: &str) -> Option<Frame> {
        Frame::ALL.into_iter().find(|f| f.id() == id)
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
    /// The first drive's bar: from it to the turn, every bar is needed.
    first: usize,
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
            out.push(Turn { side, at, first: f.drives[0].index, second: f.drives[1].index, third: f.drives[2].index, entry, extreme: f.extreme, pullback: f.pullback, atr: f.atr, score: f.score, lv, passed });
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
    let hlc3: Vec<f64> = bars.iter().map(|b| (b.high + b.low + b.close) / 3.0).collect();
    let esa = ema(&hlc3.iter().copied().map(Some).collect::<Vec<_>>(), 9);
    let dev: Vec<Option<f64>> = hlc3.iter().zip(&esa).map(|(h, e)| Some((h - (*e)?).abs())).collect();
    let d = ema(&dev, 9);
    let ci: Vec<Option<f64>> = (0..bars.len())
        .map(|i| {
            let (h, e, d) = (hlc3[i], esa[i]?, d[i]?);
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
    let mut out = vec![false; bars.len().min(signal.len())];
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

fn f1_trigger(side: Side, at: usize, third: usize, wave: &[Option<f64>], signal: &[Option<f64>]) -> Trigger {
    let bull = side == Side::Bull;
    let pair = |j: usize| Some((wave.get(j).copied()??, signal.get(j).copied()??));
    let on_side = |j: usize| pair(j).is_some_and(|(w, s)| if bull { w > s && s < 0.0 } else { w < s && s > 0.0 });
    let crossed = |k: usize| match (pair(k), k.checked_sub(1).and_then(pair)) {
        (Some((w, s)), Some((w0, s0))) => if bull { w > s && w0 <= s0 } else { w < s && w0 >= s0 },
        _ => false,
    };
    for j in at..=at + F1_BARS {
        if j >= wave.len().min(signal.len()) {
            return Trigger::Waiting;
        }
        if on_side(j) && (third.max(1)..=j).any(crossed) {
            return Trigger::At(j);
        }
    }
    Trigger::None
}

/// The third push's first bar: the low between the second and third drives,
/// or the high for a fall; the first of equals, as the study's `min` and `max`.
fn third_push(turn: &Turn, bars: &[Candle]) -> Option<usize> {
    let span = turn.second + 1..turn.third;
    if turn.side == Side::Bear { span.min_by(|&a, &b| bars[a].low.total_cmp(&bars[b].low)) } else { span.rev().max_by(|&a, &b| bars[a].high.total_cmp(&bars[b].high)) }
}

/// F3 from its two inputs: open interest's change over the third push, and spot takers' imbalance there.
fn f3_state(side: Side, oi_change: f64, imbalance: f64) -> bool {
    oi_change >= F3_OI && if side == Side::Bear { imbalance <= 0.0 } else { imbalance >= 0.0 }
}

/// Spot takers' imbalance over the five-minute bars opening in `from..to`:
/// bought less sold over all traded, none traded counting as even; `Err` with
/// the bars there and the bars due when fewer than nine in ten are there.
fn spot_imbalance(spot: &[(Candle, f64)], from: i64, to: i64) -> Result<f64, (usize, usize)> {
    let due = usize::try_from((to - from).max(0) / FIVE_MS).unwrap_or(0);
    let mut seen = HashSet::new();
    let have: Vec<&(Candle, f64)> = spot.iter().filter(|(b, _)| b.open_time >= from && b.open_time < to && (b.open_time - from) % FIVE_MS == 0 && seen.insert(b.open_time)).collect();
    if due == 0 || (have.len() as f64) < F3_COVER * due as f64 {
        return Err((have.len(), due));
    }
    let volume: f64 = have.iter().map(|(b, _)| b.volume).sum();
    Ok(if volume > 0.0 { have.iter().map(|(b, t)| 2.0 * t - b.volume).sum::<f64>() / volume } else { 0.0 })
}

/// Open interest as Binance gives it, if it is a number one can divide by.
fn open_interest(oi: f64) -> Option<f64> {
    (oi.is_finite() && oi > 0.0).then_some(oi)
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
    /// For a `void` one: the first of its bars Binance does not have.
    gap: Option<i64>,
}

const SHARES: [f64; 3] = [0.5, 0.25, 0.25];

/// The trade over `path`, the five-minute bars of its time that have closed
/// one after the other from its entry; `whole` when they are all of it. A bar
/// reaching the stop and a target both counts as the stop.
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
                    Exit { result: ["stop", "tp1", "tp2"][taken], parts, done: true, gap: None }
                }
                Plan::Single { .. } => {
                    let kind = if armed { "be" } else { "stop" };
                    Exit { result: kind, parts: vec![(1.0, stop, t, kind)], done: true, gap: None }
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
                    return Exit { result: "tp3", parts, done: true, gap: None };
                }
            }
            Plan::Single { target, even } => {
                if reached(with, target) {
                    return Exit { result: "target", parts: vec![(1.0, target, t, "tp")], done: true, gap: None };
                }
                if !armed && even.is_some_and(|e| reached(with, e)) {
                    armed = true;
                    stop = entry;
                }
            }
        }
    }
    let Some(last) = path.last().filter(|_| whole) else { return Exit { result: "open", parts, done: false, gap: None } };
    let rest = match plan {
        Plan::Partials(_) => SHARES[taken..].iter().sum(),
        Plan::Single { .. } => 1.0,
    };
    parts.push((rest, last.close, last.open_time, "time"));
    let result = match plan {
        Plan::Partials(_) => ["expired", "tp1", "tp2"][taken],
        Plan::Single { .. } => "time",
    };
    Exit { result, parts, done: true, gap: None }
}

/// The parts' result over the whole position, in R, before fees and funding.
fn gross_r(side: Side, entry: f64, sl: f64, parts: &[(f64, f64, i64, &str)]) -> f64 {
    let dir = if side == Side::Bear { -1.0 } else { 1.0 };
    parts.iter().map(|(share, price, _, _)| share * dir * (price - entry)).sum::<f64>() / (entry - sl).abs()
}

/// The study's plans: their bars, and how they close a trade entered at `entry`.
fn plans(side: Side, entry: f64, sl: f64, tp: [f64; 3]) -> [(&'static str, usize, Plan); 4] {
    let dir = if side == Side::Bear { -1.0 } else { 1.0 };
    let r = (entry - sl).abs();
    [
        ("M0", 24, Plan::Partials(tp)),
        ("V1", 24, Plan::Single { target: entry + dir * r, even: None }),
        ("V2", 48, Plan::Single { target: entry + 2.0 * dir * r, even: Some(entry + dir * r) }),
        ("V3", 48, Plan::Single { target: tp[2], even: Some(tp[1]) }),
    ]
}

/// F1's plan, V1, the management the study chose on its development period on both lengths.
fn f1_plan(side: Side, entry: f64, sl: f64, tp: [f64; 3]) -> (usize, Plan) {
    let [_, (_, count, plan), _, _] = plans(side, entry, sl, tp);
    (count, plan)
}

fn exit_json(side: Side, entry: f64, entry_at: i64, sl: f64, exit: &Exit) -> Value {
    let parts: Vec<Value> = exit.parts.iter().map(|(s, p, t, k)| json!([s, p, t, k])).collect();
    let mut v = json!({"result": exit.result, "entry": entry, "entry_at": entry_at, "r": gross_r(side, entry, sl, &exit.parts), "parts": parts, "done": exit.done});
    if let Some(g) = exit.gap {
        v["r"] = Value::Null;
        v["reason"] = json!("gap");
        v["gap_at"] = json!(g);
    }
    v
}

/// A turn as it is kept: what its plans are played from.
#[derive(Clone, Debug, PartialEq)]
struct Trade {
    frame: Frame,
    side: Side,
    third_at: i64,
    turn_at: i64,
    entry_at: i64,
    entry: f64,
    tp: [f64; 3],
    sl: f64,
    push_at: Option<i64>,
}

/// The five-minute bars of `five` (in order, one a time) that follow one another from `from` on.
fn unbroken(five: &[Candle], from: i64) -> Vec<Candle> {
    let mut next = from;
    five.iter()
        .skip_while(|b| b.open_time < from)
        .take_while(|b| {
            let due = next;
            next += FIVE_MS;
            b.open_time == due
        })
        .copied()
        .collect()
}

/// One plan over `path`, the unbroken five-minute bars from the turn's entry:
/// over `span`, from its entry's close to the close its time is up. Still open
/// with `gap`, a bar Binance does not have, before then: void.
fn run(side: Side, entry: f64, sl: f64, plan: Plan, path: &[Candle], span: std::ops::Range<i64>, gap: Option<i64>) -> Exit {
    let (from, end) = (span.start, span.end);
    let bars: Vec<Candle> = path.iter().filter(|b| b.open_time >= from && b.open_time < end).copied().collect();
    let whole = path.last().is_some_and(|b| b.open_time + FIVE_MS >= end) && path.first().is_some_and(|b| b.open_time <= from);
    let exit = play(side, entry, sl, plan, &bars, whole);
    match gap {
        Some(g) if !exit.done && g < end => Exit { result: "void", parts: Vec::new(), done: true, gap: Some(g) },
        _ => exit,
    }
}

/// Every plan's state for `trade` from its five-minute bars `five` (in order,
/// closed), F1's entry as `trigger` has it, and `gap` the first bar of them
/// Binance does not have, once that is certain. Returns them as kept, and
/// whether all are done.
fn evaluate(trade: &Trade, trigger: &Value, five: &[Candle], gap: Option<i64>) -> (Map<String, Value>, bool) {
    let step = trade.frame.step();
    let path = unbroken(five, trade.entry_at);
    let mut kept = Map::new();
    let mut done = true;
    for (id, count, plan) in plans(trade.side, trade.entry, trade.sl, trade.tp) {
        let exit = run(trade.side, trade.entry, trade.sl, plan, &path, trade.entry_at..trade.entry_at + count as i64 * step, gap);
        done &= exit.done;
        kept.insert(id.into(), exit_json(trade.side, trade.entry, trade.entry_at, trade.sl, &exit));
    }
    let f1 = match (trigger["result"].as_str(), trigger["entry"].as_f64(), trigger["entry_at"].as_i64()) {
        (Some("at"), Some(entry), Some(at)) => f1_play(trade, entry, at, &path, gap),
        (Some("none"), ..) => json!({"result": "none", "done": true}),
        (Some("void"), ..) => json!({"result": "void", "reason": trigger["reason"], "done": true}),
        _ => json!({"result": "waiting", "done": false}),
    };
    done &= f1["done"] == true;
    kept.insert("F1".into(), f1);
    kept.insert("F1_trigger".into(), trigger.clone());
    (kept, done)
}

/// F1 entered at `entry` at the close `at`: no entry if price reached the stop
/// or the first take-profit from the turn's entry to then.
fn f1_play(trade: &Trade, entry: f64, at: i64, path: &[Candle], gap: Option<i64>) -> Value {
    let reach = path.last().map_or(trade.entry_at, |b| b.open_time + FIVE_MS);
    if reach < at {
        return match gap {
            Some(g) if g < at => json!({"result": "void", "reason": "gap", "gap_at": g, "done": true}),
            _ => json!({"result": "waiting", "done": false}),
        };
    }
    let bear = trade.side == Side::Bear;
    let spoilt = path.iter().filter(|b| b.open_time < at).any(|b| if bear { b.high >= trade.sl || b.low <= trade.tp[0] } else { b.low <= trade.sl || b.high >= trade.tp[0] });
    if spoilt {
        return json!({"result": "none", "spoilt": true, "done": true});
    }
    let (count, plan) = f1_plan(trade.side, entry, trade.sl, trade.tp);
    let exit = run(trade.side, entry, trade.sl, plan, path, at..at + count as i64 * trade.frame.step(), gap);
    exit_json(trade.side, entry, at, trade.sl, &exit)
}

/// F1's trigger from the length's `bars` (in order) up to the open
/// `last_open`, the sixth bar after the turn's or the newest closed before it.
/// It is read from the bars that run unbroken from `F1_WARM` bars before the
/// third drive on, so a short answer does not make up a WaveTrend of its own
/// and a bar missing after a trigger does not undo it. A bar it needs that is not there
/// is waited for (`missing_at`); only once it was asked for again (`confirmed`)
/// and is past the grace is it taken as one Binance never had.
#[allow(clippy::too_many_arguments)]
fn trigger_state(side: Side, bars: &[Candle], third_at: i64, turn_at: i64, step: i64, last_open: i64, settled: i64, confirmed: bool) -> Value {
    let lost = |at: i64, reason: &str| {
        if confirmed && at + step + GRACE_MS <= settled {
            json!({"result": "void", "reason": reason, "gap_at": at})
        } else {
            json!({"result": "waiting", "missing_at": at})
        }
    };
    let Some(third) = bars.iter().position(|b| b.open_time == third_at) else { return lost(third_at, "bars") };
    let mut start = third;
    while start > 0 && bars[start - 1].open_time == bars[start].open_time - step {
        start -= 1;
    }
    if third - start < F1_WARM {
        return lost(bars[start].open_time - step, "warmup");
    }
    let mut end = third;
    while end + 1 < bars.len() && bars[end + 1].open_time == bars[end].open_time + step {
        end += 1;
    }
    let next = bars[end].open_time + step;
    let Some(at) = bars[third..=end].iter().position(|b| b.open_time == turn_at).map(|i| third + i) else { return lost(next.min(turn_at), "gap") };
    let run = &bars[..=end];
    let (wave, signal) = wavetrend(run);
    match f1_trigger(side, at, third, &wave, &signal) {
        Trigger::At(j) => json!({"result": "at", "entry": run[j].close, "entry_at": run[j].open_time + step, "bars": j - at}),
        Trigger::None => json!({"result": "none"}),
        // The next bar has closed and is not there.
        Trigger::Waiting if next <= last_open && next + step <= settled => lost(next, "gap"),
        Trigger::Waiting => json!({"result": "waiting"}),
    }
}

/// Whether the bar opening at `at` is one Binance never had: an answer asked from `from` on (so it
/// holds every bar Binance has from there, in order, up to its last) ran past it without it. An empty
/// answer, or one that stopped short of it, says nothing.
fn gone(answer: &[(Candle, f64)], from: i64, at: i64) -> bool {
    from <= at && answer.iter().any(|(b, _)| b.open_time > at) && !answer.iter().any(|(b, _)| b.open_time == at)
}

/// Bars in `bars` opening before `from`: a turn entered after the close `from` is only found with `LEAD` of them.
fn lead_before(bars: &[Candle], from: i64) -> usize {
    bars.iter().filter(|b| b.open_time < from).count()
}

/// Whether a bar from the turn's first drive to the turn itself is in one of `holes`.
fn over_gap(turn: &Turn, bars: &[Candle], step: i64, holes: &[(i64, i64)]) -> bool {
    let (from, to) = (bars[turn.first].open_time, bars[turn.at].open_time + step);
    holes.iter().any(|&(a, b)| a < to && b > from)
}

/// The close to read up to next: the one the record began at until a read of it went through, else the
/// next page after `done_to`, if one is due. A first read that fails for a while does not move the start on.
fn next_read(done_to: Option<i64>, started: i64, target: i64, step: i64) -> Option<i64> {
    match done_to {
        None => Some(started.min(target)),
        Some(d) if d >= target => None,
        Some(d) => Some(target.min(d + PAGE_BARS * step)),
    }
}

/// Where a turn entered at `entry_at` comes from, read in the bars to the
/// close `end` when `target` is the newest: before the record began, at its
/// own close, or later.
fn origin(entry_at: i64, started: i64, end: i64, target: i64) -> &'static str {
    if entry_at < started {
        "backfill"
    } else if end == target && entry_at == end {
        "live"
    } else {
        "caught_up"
    }
}

/// Runs of bars missing from `bars` (in order, one an open) on the grid of
/// `step` up to the close `end`: each run's first open and the open after it.
fn gaps(bars: &[Candle], step: i64, end: i64) -> Vec<(i64, i64)> {
    let mut out: Vec<(i64, i64)> = bars.windows(2).filter(|w| w[1].open_time > w[0].open_time + step).map(|w| (w[0].open_time + step, w[1].open_time)).collect();
    if let Some(last) = bars.last()
        && last.open_time + step < end
    {
        out.push((last.open_time + step, end));
    }
    out
}

/// In open-time order, one bar an open.
fn tidy(mut rows: Vec<(Candle, f64)>) -> Vec<(Candle, f64)> {
    rows.sort_by_key(|(b, _)| b.open_time);
    rows.dedup_by_key(|(b, _)| b.open_time);
    rows
}

/// A turn to keep.
#[derive(Clone, Debug, PartialEq)]
struct Found {
    turn: Turn,
    third_at: i64,
    second_at: i64,
    push_at: Option<i64>,
    turn_at: i64,
    entry_at: i64,
    origin: &'static str,
    f2: bool,
    f3: Option<bool>,
    f3_status: &'static str,
}

/// The turns of a read to the close `end`: those past the lead, entered
/// after `done_to`, with F2 and where F3 is to be read.
/// A turn over a bar Binance never had is not kept: its gap is, in `drives_forward_gap`.
#[allow(clippy::too_many_arguments)]
fn found(bars: &[Candle], taker: &[f64], step: i64, end: i64, target: i64, started: i64, done_to: Option<i64>, holes: &[(i64, i64)]) -> Vec<Found> {
    let (_, signal) = wavetrend(bars);
    let (bear, bull) = (divergences(bars, &signal, true), divergences(bars, &signal, false));
    let mut out = Vec::new();
    for turn in turns(bars, Some(taker)) {
        let entry_at = bars[turn.at].open_time + step;
        if turn.at < LEAD || done_to.is_some_and(|d| entry_at <= d) || over_gap(&turn, bars, step, holes) {
            continue;
        }
        let div = if turn.side == Side::Bear { &bear } else { &bull };
        let f2 = div.get(turn.third..=turn.at).is_some_and(|d| d.iter().any(|&d| d));
        let push = third_push(&turn, bars);
        // The study leaves a passed turn out, and counts a third drive with no bar before it as not kept.
        let (f3, f3_status) = if turn.passed {
            (None, "skipped")
        } else if push.is_none() {
            (Some(false), "no_push")
        } else {
            (None, "pending")
        };
        out.push(Found {
            third_at: bars[turn.third].open_time,
            second_at: bars[turn.second].open_time,
            push_at: push.map(|p| bars[p].open_time),
            turn_at: bars[turn.at].open_time,
            entry_at,
            origin: origin(entry_at, started, end, target),
            f2,
            f3,
            f3_status,
            turn,
        });
    }
    out
}

// --- the record --------------------------------------------------------------------

/// What the recorder found of its tables.
#[derive(Debug, PartialEq)]
enum Schema {
    Ready,
    /// Not as this release writes them: the recorder stays off.
    Other(String),
}

/// F3's inputs as far as Binance has them.
#[derive(Debug, PartialEq)]
enum Flow {
    /// Open interest's change and spot's imbalance over the third push.
    Ready(f64, f64),
    /// Not there and never will be.
    Missing(String),
    /// Not there yet.
    Later,
}

/// The connection the recorder has to itself, and how long a statement of it may run.
pub const CONNECTIONS: usize = 1;
pub const STATEMENT_MS: u64 = 5_000;

/// The record's loop, on `pool`, a pool of its own (`CONNECTIONS`, `STATEMENT_MS`).
pub fn start(pool: deadpool_postgres::Pool, doh: &Arc<Doh>) {
    let http = reqwest::Client::builder().dns_resolver(doh.resolver()).timeout(Duration::from_secs(20)).build().unwrap_or_default();
    tokio::spawn(async move {
        // A moment after a start for the database.
        tokio::time::sleep(Duration::from_secs(45)).await;
        let mut recorder = Recorder::new(pool, http, binance::PERP_REST, binance::SPOT_REST, Duration::from_secs(2));
        loop {
            match recorder.schema(now_ms()).await {
                Ok(Schema::Ready) => break,
                Ok(Schema::Other(why)) => {
                    tracing::error!(why, "drives forward: its tables are not as this release writes them, so it records nothing");
                    return;
                }
                Err(e) => tracing::warn!(error = format!("{e:#}"), "drives forward tables"),
            }
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
        loop {
            recorder.tick(now_ms()).await;
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}

struct Recorder {
    pool: deadpool_postgres::Pool,
    http: reqwest::Client,
    perp: String,
    spot: String,
    /// Between a request's tries, times the try.
    pause: Duration,
    /// The fifteen-minute close the open trades were last played on at.
    followed: i64,
}

const OPEN: &str = "SELECT frame, side, third_at, turn_at, entry_at, entry, tp, sl, push_at, outcomes, done, f3_status, f3_tries, evaluated_to FROM drives_forward WHERE NOT done OR f3_status = 'pending' ORDER BY entry_at LIMIT 100";

impl Recorder {
    fn new(pool: deadpool_postgres::Pool, http: reqwest::Client, perp: &str, spot: &str, pause: Duration) -> Self {
        Recorder { pool, http, perp: perp.to_string(), spot: spot.to_string(), pause, followed: i64::MIN }
    }

    async fn db(&self) -> anyhow::Result<deadpool_postgres::Object> {
        self.pool.get().await.map_err(|e| anyhow!("the database: {e}"))
    }

    /// Makes the fork's tables once, keeping a pilot table made before them, and checks them column by column.
    async fn schema(&self, now: i64) -> anyhow::Result<Schema> {
        let mut client = self.db().await?;
        let tx = client.transaction().await?;
        tx.batch_execute("SELECT pg_advisory_xact_lock(hashtext('fork_schema drives_forward')); CREATE TABLE IF NOT EXISTS fork_schema (name TEXT PRIMARY KEY, version INTEGER NOT NULL, applied_at BIGINT NOT NULL)").await?;
        let version: Option<i32> = tx.query_opt("SELECT version FROM fork_schema WHERE name = $1", &[&SCHEMA_NAME]).await?.map(|r| r.try_get(0)).transpose()?;
        match version {
            None => {
                let there: (bool, bool) = {
                    let row = tx.query_one("SELECT to_regclass('drives_forward') IS NOT NULL, to_regclass('drives_forward_pilot') IS NOT NULL", &[]).await?;
                    (row.try_get(0)?, row.try_get(1)?)
                };
                if there.0 {
                    if there.1 {
                        return Ok(Schema::Other("drives_forward and drives_forward_pilot are there, and no fork_schema row".into()));
                    }
                    tx.batch_execute("ALTER TABLE drives_forward RENAME TO drives_forward_pilot; ALTER INDEX IF EXISTS drives_forward_pkey RENAME TO drives_forward_pilot_pkey").await?;
                    tracing::info!("drives forward: the table made before its schema is kept as drives_forward_pilot");
                }
                tx.batch_execute(SCHEMA).await?;
                tx.execute("INSERT INTO fork_schema (name, version, applied_at) VALUES ($1, $2, $3)", &[&SCHEMA_NAME, &SCHEMA_VERSION, &now]).await?;
            }
            Some(v) if v == SCHEMA_VERSION => {}
            Some(v) => return Ok(Schema::Other(format!("fork schema {SCHEMA_NAME} is version {v}, this release writes {SCHEMA_VERSION}"))),
        }
        let tables: Vec<&str> = TABLES.to_vec();
        let rows = tx
            .query(
                "SELECT table_name::text, column_name::text, data_type::text, is_nullable = 'YES' FROM information_schema.columns WHERE table_schema = current_schema() AND table_name::text = ANY($1) ORDER BY 1, 2",
                &[&tables],
            )
            .await?;
        tx.commit().await?;
        let found = rows.iter().map(|r| Ok((r.try_get::<_, String>(0)?, r.try_get::<_, String>(1)?, r.try_get::<_, String>(2)?, r.try_get::<_, bool>(3)?))).collect::<anyhow::Result<Vec<_>>>()?;
        let want: Vec<(String, String, String, bool)> = COLUMNS.iter().map(|(t, c, d, n)| (t.to_string(), c.to_string(), d.to_string(), *n)).collect();
        if found == want {
            return Ok(Schema::Ready);
        }
        let odd: Vec<String> = found.iter().filter(|c| !want.contains(c)).chain(want.iter().filter(|c| !found.contains(c))).map(|(t, c, d, n)| format!("{t}.{c} {d}{}", if *n { " null" } else { "" })).collect();
        Ok(Schema::Other(format!("columns differ: {}", odd.join(", "))))
    }

    /// One minute's work: new closes read, open trades played on at each fifteen-minute close.
    async fn tick(&mut self, now: i64) {
        for frame in Frame::ALL {
            if let Err(e) = self.detect(frame, now).await {
                tracing::warn!(error = format!("{e:#}"), frame = frame.id(), "drives forward");
            }
        }
        let close = (now - SETTLE_MS).div_euclid(Frame::M15.step()) * Frame::M15.step();
        if close > self.followed {
            match self.follow(now).await {
                Ok(()) => self.followed = close,
                Err(e) => tracing::warn!(error = format!("{e:#}"), "drives forward trades"),
            }
        }
    }

    async fn get(&self, url: &str) -> anyhow::Result<String> {
        let mut last = anyhow!("not asked");
        for attempt in 0..TRIES {
            if attempt > 0 {
                tokio::time::sleep(self.pause * attempt).await;
            }
            match self.once(url).await {
                Ok(body) => return Ok(body),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    async fn once(&self, url: &str) -> anyhow::Result<String> {
        let resp = self.http.get(url).send_limited().await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            bail!("{status} from {url}");
        }
        Ok(body)
    }

    /// Bars of `market` closed by `until`, from `start` or the newest `limit` to the open `end_open`, with their taker buys, in order.
    #[allow(clippy::too_many_arguments)]
    async fn klines(&self, base: &str, market: &str, interval: Interval, step: i64, start: Option<i64>, end_open: Option<i64>, limit: u32, until: i64) -> anyhow::Result<Vec<(Candle, f64)>> {
        let m = MarketRef::parse(market).ok_or_else(|| anyhow!("{market} is not a market"))?;
        let body = self.get(&binance::klines_url(base, &m, interval, start, end_open, limit)).await?;
        let mut klines = binance::parse_klines(&body)?;
        klines.retain(|k| k.open_time.saturating_add(step) <= until);
        let (bars, taker) = crate::signals::candles_of(&klines)?;
        let taker = taker.ok_or_else(|| anyhow!("{market} without taker buys"))?;
        Ok(tidy(bars.into_iter().zip(taker).collect()))
    }

    /// The close the record of `frame` began at and the last it has read through; the first of them kept at the first look.
    async fn frame_state(&self, frame: Frame, target: i64, now: i64) -> anyhow::Result<(i64, Option<i64>)> {
        let client = self.db().await?;
        client.execute("INSERT INTO drives_forward_frame (frame, started_at, done_to, updated_at) VALUES ($1, $2, NULL, $3) ON CONFLICT DO NOTHING", &[&frame.id(), &target, &now]).await?;
        let row = client.query_one("SELECT started_at, done_to FROM drives_forward_frame WHERE frame = $1", &[&frame.id()]).await?;
        Ok((row.try_get(0)?, row.try_get(1)?))
    }

    /// Reads `frame` on from where it stands to its newest close, a page at a time.
    async fn detect(&self, frame: Frame, now: i64) -> anyhow::Result<()> {
        let step = frame.step();
        let target = (now - SETTLE_MS).div_euclid(step) * step;
        let (started, mut done_to) = self.frame_state(frame, target, now).await?;
        for _ in 0..PAGES {
            let Some(end) = next_read(done_to, started, target, step) else { break };
            self.read(frame, end, target, started, done_to, now).await?;
            done_to = Some(end);
        }
        Ok(())
    }

    /// One read: the bars to the close `end`, their turns kept, their gaps noted, and `end` as read through.
    async fn read(&self, frame: Frame, end: i64, target: i64, started: i64, done_to: Option<i64>, now: i64) -> anyhow::Result<()> {
        let step = frame.step();
        let mut rows = self.klines(&self.perp, PERP, frame.interval(), step, None, Some(end - step), BARS, end).await?;
        if rows.last().map(|(b, _)| b.open_time) != Some(end - step) && now < end + GRACE_MS {
            bail!("the bar closing at {end} is not there yet");
        }
        // Each close after `from` needs its lead of bars before its turn's: a short answer is read on further back.
        let from = done_to.unwrap_or(started - step);
        for _ in 0..2 {
            let Some(first) = rows.first().map(|(b, _)| b.open_time) else { break };
            if lead_before(&rows.iter().map(|(b, _)| *b).collect::<Vec<_>>(), from) >= LEAD {
                break;
            }
            let older = self.klines(&self.perp, PERP, frame.interval(), step, None, Some(first - step), BARS, end).await?;
            if older.is_empty() {
                break;
            }
            rows.extend(older);
            rows = tidy(rows);
        }
        // A bar missing inside the read is asked for again on its own.
        let last = rows.last().map_or(i64::MIN, |(b, _)| b.open_time);
        let bars_now: Vec<Candle> = rows.iter().map(|(b, _)| *b).collect();
        for (a, b) in gaps(&bars_now, step, end).into_iter().filter(|&(_, b)| b <= last).take(PAGES) {
            let n = u32::try_from((b - a) / step).unwrap_or(BARS).clamp(1, BARS);
            rows.extend(self.klines(&self.perp, PERP, frame.interval(), step, Some(a), Some(b - step), n, end).await?);
        }
        let rows = tidy(rows);
        let (bars, taker): (Vec<Candle>, Vec<f64>) = rows.into_iter().unzip();
        let lead = lead_before(&bars, from);
        if lead < LEAD {
            bail!("only {lead} bars before {from} in the read to {end}");
        }
        let holes = gaps(&bars, step, end);
        // Still missing, and its newest bar only just due: Binance may have them at the next look.
        if let Some((_, b)) = holes.iter().find(|&&(_, b)| b + GRACE_MS > now) {
            bail!("the bar closing at {b} is not there yet");
        }
        let kept = found(&bars, &taker, step, end, target, started, done_to, &holes);
        let mut client = self.db().await?;
        let tx = client.transaction().await?;
        for (from, to) in &holes {
            tx.execute(
                "INSERT INTO drives_forward_gap (frame, from_at, to_at, seen_at) VALUES ($1, $2, $3, $4) ON CONFLICT (frame, from_at) DO UPDATE SET to_at = GREATEST(drives_forward_gap.to_at, EXCLUDED.to_at)",
                &[&frame.id(), from, to, &now],
            )
            .await?;
        }
        for f in &kept {
            let t = &f.turn;
            tx.execute(
                "INSERT INTO drives_forward (frame, side, third_at, second_at, push_at, turn_at, entry_at, entry, extreme, pullback, atr, score, tp, sl, passed, origin, f2, f3, f3_status, done, logged_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $15, $20, $20) ON CONFLICT DO NOTHING",
                &[
                    &frame.id(),
                    &t.side.id(),
                    &f.third_at,
                    &f.second_at,
                    &f.push_at,
                    &f.turn_at,
                    &f.entry_at,
                    &t.entry,
                    &t.extreme,
                    &t.pullback,
                    &t.atr,
                    &i32::try_from(t.score).unwrap_or(i32::MAX),
                    &t.lv.tp.to_vec(),
                    &t.lv.sl,
                    &t.passed,
                    &f.origin,
                    &f.f2,
                    &f.f3,
                    &f.f3_status,
                    &now,
                ],
            )
            .await?;
        }
        tx.execute("UPDATE drives_forward_frame SET done_to = $2, updated_at = $3 WHERE frame = $1 AND (done_to IS NULL OR done_to < $2)", &[&frame.id(), &end, &now]).await?;
        tx.commit().await?;
        Ok(())
    }

    /// The trades not yet out and the filters not yet read, each on its own: one that fails waits for the next close.
    async fn follow(&self, now: i64) -> anyhow::Result<()> {
        let rows = self.db().await?.query(OPEN, &[]).await?;
        for row in &rows {
            let state = (|| {
                let frame: String = row.try_get(0)?;
                let side: String = row.try_get(1)?;
                let tp: Vec<f64> = row.try_get(6)?;
                let trade = Trade {
                    frame: Frame::of(&frame).ok_or_else(|| anyhow!("frame {frame}"))?,
                    side: if side == "bear" { Side::Bear } else { Side::Bull },
                    third_at: row.try_get(2)?,
                    turn_at: row.try_get(3)?,
                    entry_at: row.try_get(4)?,
                    entry: row.try_get(5)?,
                    tp: <[f64; 3]>::try_from(tp.as_slice()).map_err(|_| anyhow!("{} take-profits", tp.len()))?,
                    sl: row.try_get(7)?,
                    push_at: row.try_get(8)?,
                };
                anyhow::Ok((trade, row.try_get::<_, Value>(9)?, row.try_get::<_, bool>(10)?, row.try_get::<_, String>(11)?, row.try_get::<_, i32>(12)?, row.try_get::<_, i64>(13)?))
            })();
            let (trade, kept, done, f3_status, f3_tries, evaluated_to) = match state {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!(error = format!("{e:#}"), "drives forward row");
                    continue;
                }
            };
            if !done && let Err(e) = self.play_on(&trade, &kept, evaluated_to, now).await {
                tracing::warn!(error = format!("{e:#}"), frame = trade.frame.id(), third_at = trade.third_at, "drives forward trade");
            }
            if f3_status == "pending" && let Err(e) = self.flow(&trade, f3_tries, now).await {
                tracing::warn!(error = format!("{e:#}"), frame = trade.frame.id(), third_at = trade.third_at, "drives forward flow");
            }
        }
        Ok(())
    }

    /// Plays a trade on to the newest closed five-minute bar.
    async fn play_on(&self, trade: &Trade, kept: &Value, evaluated_to: i64, now: i64) -> anyhow::Result<()> {
        let step = trade.frame.step();
        let settled = now - SETTLE_MS;
        // Five-minute bars opening before it have closed.
        let closed = settled.div_euclid(FIVE_MS) * FIVE_MS;
        let before = kept.get("F1_trigger").cloned().unwrap_or_else(|| json!({"result": "waiting"}));
        let trigger = if before["result"] == "waiting" { self.trigger(trade, settled).await? } else { before.clone() };
        let horizon = plans(trade.side, trade.entry, trade.sl, trade.tp).iter().map(|p| trade.entry_at + p.1 as i64 * step).max().unwrap_or(trade.entry_at);
        let f1_end = trigger["entry_at"].as_i64().map_or(i64::MIN, |at| at + f1_plan(trade.side, trade.entry, trade.sl, trade.tp).0 as i64 * step);
        let to = horizon.max(f1_end).min(closed);
        // Nothing new since the last look: only a trade short of a bar is asked about again.
        if to == closed && to <= evaluated_to && trigger == before {
            return Ok(());
        }
        let five: Vec<Candle> = if to > trade.entry_at {
            let limit = u32::try_from((to - trade.entry_at) / FIVE_MS).unwrap_or(BARS).clamp(1, BARS);
            self.klines(&self.perp, PERP, Interval::M5, FIVE_MS, Some(trade.entry_at), Some(to - FIVE_MS), limit, settled).await?.into_iter().map(|(b, _)| b).collect()
        } else {
            Vec::new()
        };
        let first_missing = trade.entry_at + unbroken(&five, trade.entry_at).len() as i64 * FIVE_MS;
        let gap = if first_missing < to && first_missing + FIVE_MS + GRACE_MS <= settled { self.missing(first_missing, settled).await? } else { None };
        let (outcomes, done) = evaluate(trade, &trigger, &five, gap);
        let client = self.db().await?;
        if let Some(g) = gap {
            let after = five.iter().map(|b| b.open_time).find(|&t| t > g).unwrap_or(to);
            client
                .execute("INSERT INTO drives_forward_gap (frame, from_at, to_at, seen_at) VALUES ('5m', $1, $2, $3) ON CONFLICT (frame, from_at) DO UPDATE SET to_at = GREATEST(drives_forward_gap.to_at, EXCLUDED.to_at)", &[&g, &after, &now])
                .await?;
        }
        // Monotone: a slower look, here or on another server, cannot reopen or set back what a later one kept.
        client
            .execute(
                "UPDATE drives_forward SET outcomes = $4, done = $5, evaluated_to = $6, updated_at = $7 WHERE frame = $1 AND side = $2 AND third_at = $3 AND NOT done AND evaluated_to <= $6",
                &[&trade.frame.id(), &trade.side.id(), &trade.third_at, &Value::Object(outcomes), &done, &to, &now],
            )
            .await?;
        Ok(())
    }

    /// Whether the five-minute bar opening at `at` is one Binance does not have: asked for again on its own.
    async fn missing(&self, at: i64, settled: i64) -> anyhow::Result<Option<i64>> {
        let again = self.klines(&self.perp, PERP, Interval::M5, FIVE_MS, Some(at), Some(at + 11 * FIVE_MS), 12, settled).await?;
        Ok(match again.first() {
            Some((b, _)) => (b.open_time > at).then_some(at),
            None => (at + 2 * 3_600_000 <= settled).then_some(at),
        })
    }

    /// F1's trigger, read from the length's bars around the turn.
    async fn trigger(&self, trade: &Trade, settled: i64) -> anyhow::Result<Value> {
        let step = trade.frame.step();
        let last_open = trade.turn_at + F1_BARS as i64 * step;
        let newest = settled.div_euclid(step) * step - step;
        let end_open = last_open.min(newest);
        let mut rows = self.klines(&self.perp, PERP, trade.frame.interval(), step, None, Some(end_open), BARS, end_open + step).await?;
        let candles = |rows: &[(Candle, f64)]| rows.iter().map(|(b, _)| *b).collect::<Vec<_>>();
        let state = trigger_state(trade.side, &candles(&rows), trade.third_at, trade.turn_at, step, last_open, settled, false);
        if state.get("missing_at").is_none() {
            return Ok(state);
        }
        // A bar it needs is not there: asked for again from a bar before its WaveTrend's lead on to the
        // newest close, the two answers put together.
        let missing_at = state["missing_at"].as_i64().unwrap_or(trade.third_at);
        let from = (trade.third_at - (F1_WARM as i64 + 1) * step).min(missing_at - step);
        let n = u32::try_from((newest - from) / step + 1).unwrap_or(BARS).clamp(1, BARS);
        let again = self.klines(&self.perp, PERP, trade.frame.interval(), step, Some(from), Some(newest), n, newest + step).await?;
        rows.extend(again.iter().copied());
        let rows = tidy(rows);
        let state = trigger_state(trade.side, &candles(&rows), trade.third_at, trade.turn_at, step, last_open, settled, false);
        let Some(at) = state["missing_at"].as_i64() else { return Ok(state) };
        Ok(trigger_state(trade.side, &candles(&rows), trade.third_at, trade.turn_at, step, last_open, settled, gone(&again, from, at)))
    }

    /// Reads F3's inputs and keeps what came of it: after `F3_TRIES` failures, missing.
    async fn flow(&self, trade: &Trade, tries: i32, now: i64) -> anyhow::Result<()> {
        let (status, f3, oi, imb, note, tries) = match self.f3_inputs(trade, now).await {
            Ok(Flow::Ready(oi, imb)) => ("ok", Some(f3_state(trade.side, oi, imb)), Some(oi), Some(imb), None, tries),
            Ok(Flow::Missing(why)) => ("missing", None, None, None, Some(why), tries),
            Ok(Flow::Later) => return Ok(()),
            Err(e) => (if tries + 1 >= F3_TRIES { "missing" } else { "pending" }, None, None, None, Some(format!("{e:#}")), tries + 1),
        };
        self.db()
            .await?
            .execute(
                "UPDATE drives_forward SET f3_status = $4, f3 = $5, f3_oi = $6, f3_imb = $7, f3_note = $8, f3_tries = $9, updated_at = $10 WHERE frame = $1 AND side = $2 AND third_at = $3 AND f3_status = 'pending' AND f3_tries <= $9",
                &[&trade.frame.id(), &trade.side.id(), &trade.third_at, &status, &f3, &oi, &imb, &note, &tries, &now],
            )
            .await?;
        Ok(())
    }

    /// Binance's open interest at the five minutes of `at`, or the ten before.
    async fn oi_at(&self, at: i64) -> anyhow::Result<Option<f64>> {
        let body = self.get(&format!("{}/futures/data/openInterestHist?symbol=BTCUSDT&period=5m&limit=3&startTime={}&endTime={at}", self.perp, at - 2 * FIVE_MS)).await?;
        let rows = crate::open_interest::parse_binance_history(&serde_json::from_str(&body)?);
        Ok(rows.iter().filter(|(t, _)| *t <= at && *t >= at - 2 * FIVE_MS).max_by_key(|(t, _)| *t).and_then(|(_, oi)| open_interest(*oi)))
    }

    /// F3's inputs for a trade: open interest from the close of the third
    /// push's first bar to the third drive's, and spot's five-minute bars between.
    async fn f3_inputs(&self, trade: &Trade, now: i64) -> anyhow::Result<Flow> {
        let Some(push_at) = trade.push_at else { return Ok(Flow::Missing("no third push".into())) };
        let step = trade.frame.step();
        let settled = now - SETTLE_MS;
        let (from, to) = (push_at + step, trade.third_at + step);
        if to + 2 * FIVE_MS > settled {
            return Ok(Flow::Later);
        }
        if from < now - OI_KEPT_MS {
            return Ok(Flow::Missing("open interest past Binance's thirty days".into()));
        }
        let (Some(o0), Some(o1)) = (self.oi_at(from).await?, self.oi_at(to).await?) else { bail!("no open interest at {from} or {to}") };
        // Spot's five-minute bars of the push: at most 240 hours, some three pages.
        let mut spot = Vec::new();
        let mut start = push_at;
        for _ in 0..4 {
            if start >= to {
                break;
            }
            let page = self.klines(&self.spot, SPOT, Interval::M5, FIVE_MS, Some(start), Some(to - FIVE_MS), BARS, settled).await?;
            let Some((last, _)) = page.last() else { break };
            start = last.open_time + FIVE_MS;
            spot.extend(page);
        }
        match spot_imbalance(&spot, push_at, to) {
            Ok(imb) => Ok(Flow::Ready(o1 / o0 - 1.0, imb)),
            Err(_) if to + 3_600_000 > settled => Ok(Flow::Later),
            // Too few bars in an answer that came: asked again at the next closes, as one that did not come, up to `F3_TRIES`.
            Err((have, due)) => Err(anyhow!("spot {have} of {due} five-minute bars")),
        }
    }
}

// --- the admin's export ---------------------------------------------------------------

#[derive(Deserialize)]
pub struct Page {
    /// `entry_at:frame:side:third_at` of the last row of the page before.
    after: Option<String>,
    limit: Option<i64>,
}

fn cursor(after: &str) -> Option<(i64, String, String, i64)> {
    let mut p = after.split(':');
    let (entry_at, frame, side, third_at) = (p.next()?.parse().ok()?, p.next()?, p.next()?, p.next()?.parse().ok()?);
    (p.next().is_none() && Frame::of(frame).is_some() && matches!(side, "bear" | "bull")).then(|| (entry_at, frame.to_string(), side.to_string(), third_at))
}

/// `GET /api/admin/drives-forward?after=&limit=`: the record as it stands, to
/// evaluate the study by (`scripts/drives-forward-eval.py`): its schema, where
/// each length began and has read to, the gaps, and the rows in entry order,
/// 500 at most a page, `next` the `after` of the one after.
pub async fn admin(State(state): State<AppState>, headers: HeaderMap, Query(q): Query<Page>) -> Response {
    if let Some(answer) = crate::presence::refused(&state, &headers).await {
        return answer;
    }
    let after = match q.after.as_deref().map(cursor) {
        None => None,
        Some(Some(c)) => Some(c),
        Some(None) => return (StatusCode::BAD_REQUEST, "after is entry_at:frame:side:third_at").into_response(),
    };
    match export(&state.pool, after, q.limit.unwrap_or(EXPORT_ROWS).clamp(1, EXPORT_ROWS)).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => {
            tracing::warn!(error = format!("{e:#}"), "drives forward export");
            (StatusCode::INTERNAL_SERVER_ERROR, "the record could not be read").into_response()
        }
    }
}

async fn export(pool: &deadpool_postgres::Pool, after: Option<(i64, String, String, i64)>, limit: i64) -> anyhow::Result<Value> {
    let client = pool.get().await?;
    let registry: bool = client.query_one("SELECT to_regclass('fork_schema') IS NOT NULL", &[]).await?.try_get(0)?;
    let version: Option<i32> = if registry { client.query_opt("SELECT version FROM fork_schema WHERE name = $1", &[&SCHEMA_NAME]).await?.map(|r| r.try_get(0)).transpose()? } else { None };
    if version != Some(SCHEMA_VERSION) {
        return Ok(json!({"schema": version, "frames": [], "gaps": [], "rows": [], "next": null}));
    }
    let (entry_at, frame, side, third_at) = after.unwrap_or((i64::MIN, String::new(), String::new(), i64::MIN));
    let all = |rows: Vec<tokio_postgres::Row>| rows.iter().map(|r| r.try_get::<_, Value>(0)).collect::<Result<Vec<Value>, _>>();
    let frames = all(client.query("SELECT to_jsonb(f) FROM drives_forward_frame f ORDER BY frame", &[]).await?)?;
    let gaps = all(client.query("SELECT to_jsonb(g) FROM drives_forward_gap g ORDER BY frame, from_at LIMIT 2000", &[]).await?)?;
    let rows = all(
        client
            .query(
                "SELECT to_jsonb(d) FROM drives_forward d WHERE (entry_at, frame, side, third_at) > ($1, $2, $3, $4) ORDER BY entry_at, frame, side, third_at LIMIT $5",
                &[&entry_at, &frame, &side, &third_at, &limit],
            )
            .await?,
    )?;
    let next = (rows.len() as i64 == limit).then(|| rows.last().map(|r| format!("{}:{}:{}:{}", r["entry_at"], r["frame"].as_str().unwrap_or(""), r["side"].as_str().unwrap_or(""), r["third_at"]))).flatten();
    Ok(json!({"schema": version, "frames": frames, "gaps": gaps, "rows": rows, "next": next}))
}

#[cfg(test)]
#[path = "drives_forward_tests.rs"]
mod tests;
