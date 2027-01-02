// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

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

#[test]
fn one_r_closes_whole_at_the_target_and_the_stop_comes_first_in_a_bar_with_both() {
    let [_, (_, _, v1), _, _] = plans(Side::Bull, 100.0, 98.0, [101.0, 102.0, 104.0]);
    let up = [bar(0, 100.5, 99.5, 100.0), bar(1, 102.1, 100.0, 102.0)];
    let won = play(Side::Bull, 100.0, 98.0, v1, &up, false);
    assert_eq!((won.result, won.parts.clone(), won.done), ("target", vec![(1.0, 102.0, FIVE_MS, "tp")], true));
    assert_eq!(gross_r(Side::Bull, 100.0, 98.0, &won.parts), 1.0);
    let both = [bar(0, 102.5, 97.5, 100.0)];
    assert_eq!(play(Side::Bull, 100.0, 98.0, v1, &both, false).result, "stop");
}

#[test]
fn two_r_moves_the_stop_to_the_entry_from_the_bar_after_one_r() {
    let [_, _, (_, _, v2), _] = plans(Side::Bear, 100.0, 102.0, [99.0, 98.0, 96.0]);
    // One R down, back up through the entry in the same bar: still the old stop; the next bar's rise is the even stop.
    let path = [bar(0, 100.5, 97.9, 100.2), bar(1, 100.1, 99.0, 100.0)];
    let exit = play(Side::Bear, 100.0, 102.0, v2, &path, true);
    assert_eq!((exit.result, exit.parts[0].1), ("be", 100.0));
    assert_eq!(gross_r(Side::Bear, 100.0, 102.0, &exit.parts), 0.0);
}

#[test]
fn the_product_plan_takes_partials_and_a_trade_left_open_is_closed_only_when_its_time_is_up() {
    let [(_, _, m0), _, _, (_, _, v3)] = plans(Side::Bull, 100.0, 98.0, [101.0, 102.0, 104.0]);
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
    let (below, above) = (Some(-10.0), Some(-5.0));
    let mut wave = vec![below; 20];
    let signal = vec![Some(-8.0); 20];
    wave[13] = above;
    wave[14] = above;
    assert_eq!(f1_trigger(Side::Bull, 10, 8, &wave, &signal), Trigger::At(13));
    assert_eq!(f1_trigger(Side::Bull, 10, 8, &wave[..12], &signal[..12]), Trigger::Waiting);
    let flat = vec![below; 20];
    assert_eq!(f1_trigger(Side::Bull, 10, 8, &flat, &signal), Trigger::None);
    // Above its signal but the signal over zero: not the trade's side.
    let high = vec![Some(8.0); 20];
    let mut wave = vec![Some(5.0); 20];
    wave[12] = Some(9.0);
    assert_eq!(f1_trigger(Side::Bull, 10, 8, &wave, &high), Trigger::None);
}

#[test]
fn f3_asks_for_leverage_in_and_spot_against_the_push() {
    assert!(f3_state(Side::Bear, 0.004, -0.01));
    assert!(!f3_state(Side::Bear, 0.004, 0.01));
    assert!(!f3_state(Side::Bear, 0.002, -0.01));
    assert!(f3_state(Side::Bull, 0.003, 0.02));
}

#[test]
fn f3_reads_spot_on_five_minutes_with_nine_in_ten_there_and_none_traded_as_even() {
    let five = |i: i64, volume: f64, taker: f64| (Candle { open_time: i * FIVE_MS, open: 1.0, high: 1.0, low: 1.0, close: 1.0, volume, quote_volume: None, taker_buy: None }, taker);
    // Ten bars due, all there: (2·0.25 − 1) · 10 / 10.
    let all: Vec<_> = (0..10).map(|i| five(i, 1.0, 0.25)).collect();
    assert_eq!(spot_imbalance(&all, 0, 10 * FIVE_MS), Ok(-0.5));
    // Nine of ten is enough, eight is not, as the study's 90 %.
    assert!(spot_imbalance(&all[..9], 0, 10 * FIVE_MS).is_ok());
    assert_eq!(spot_imbalance(&all[..8], 0, 10 * FIVE_MS), Err((8, 10)));
    // A bar twice, or off the grid, counts once or not at all.
    let mut odd = all[..8].to_vec();
    odd.push(five(7, 1.0, 0.25));
    odd.push((Candle { open_time: 8 * FIVE_MS + 1, ..all[8].0 }, 0.25));
    assert_eq!(spot_imbalance(&odd, 0, 10 * FIVE_MS), Err((8, 10)));
    // Bars there but nothing traded: even, as the study has it.
    let quiet: Vec<_> = (0..10).map(|i| five(i, 0.0, 0.0)).collect();
    assert_eq!(spot_imbalance(&quiet, 0, 10 * FIVE_MS), Ok(0.0));
    // Open interest Binance gives as nothing to divide by is none.
    assert_eq!((open_interest(0.0), open_interest(f64::NAN), open_interest(-1.0), open_interest(5.0)), (None, None, None, Some(5.0)));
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
fn the_third_push_starts_at_the_first_of_equal_extremes_as_in_the_study() {
    let flat: Vec<Candle> = (0..10).map(|i| Candle { open_time: i * M15, open: 1.0, high: 2.0, low: 1.0, close: 1.0, volume: 1.0, quote_volume: None, taker_buy: None }).collect();
    let mut t = turns(&three_up(), None).remove(0);
    (t.second, t.third) = (1, 8);
    t.side = Side::Bull;
    assert_eq!(third_push(&t, &flat), Some(2), "the first high of equals, as Python's max");
    t.side = Side::Bear;
    assert_eq!(third_push(&t, &flat), Some(2), "the first low of equals, as Python's min");
}

/// Quiet bars before `three_up`, so that its turn lies past the lead, and a slow fall after it.
fn series(base: i64) -> Vec<Candle> {
    let mut closes: Vec<f64> = (0..600).map(|i| 95.0 + 0.2 * (i as f64 / 3.0).sin()).collect();
    closes.extend(three_up().iter().map(|b| b.close));
    let last = *closes.last().unwrap();
    closes.extend((1..=300).map(|i| last - 0.01 * i as f64));
    closes.iter().enumerate().map(|(i, &c)| Candle { open_time: base + i as i64 * M15, open: c, high: c + 0.5, low: c - 0.5, close: c, volume: 100.0, quote_volume: None, taker_buy: None }).collect()
}

/// Where `series` turns: its turn bar, third drive, and the third push's first bar.
const TURN: usize = 722;
const THIRD: usize = 720;
const PUSH: usize = 705;

#[test]
fn a_read_keeps_the_turns_past_its_lead_and_tells_where_each_comes_from() {
    let bars = series(0);
    let taker = vec![50.0; bars.len()];
    let window = &bars[..=TURN];
    let end = window[TURN].open_time + M15;
    // Read at the turn's own close, the newest: live.
    let live = found(window, &taker[..=TURN], M15, end, end, 0, Some(end - M15), &[]);
    assert_eq!(live.len(), 1, "{live:?}");
    let f = &live[0];
    assert_eq!((f.turn.side, f.turn.at, f.entry_at, f.origin), (Side::Bear, TURN, end, "live"));
    assert_eq!((f.third_at, f.push_at, f.f3, f.f3_status), (bars[THIRD].open_time, Some(bars[PUSH].open_time), None, "pending"));
    // The same read on a first look that began later: from before the record, not a forward case.
    assert_eq!(found(window, &taker[..=TURN], M15, end, end, end + M15, None, &[])[0].origin, "backfill");
    // Read later, catching up after a pause: a forward case read late.
    let later = &bars[..TURN + 20];
    let end_later = later[TURN + 19].open_time + M15;
    let caught = found(later, &taker[..TURN + 20], M15, end_later, end_later + 10 * M15, 0, Some(end - M15), &[]);
    assert_eq!(caught.iter().map(|f| f.origin).collect::<Vec<_>>(), ["caught_up"]);
    // Read through already: nothing again. Before the lead: nothing.
    assert!(found(later, &taker[..TURN + 20], M15, end_later, end_later, 0, Some(end), &[]).is_empty());
    assert!(found(&bars[TURN - LEAD + 1..=TURN], &taker[TURN - LEAD + 1..=TURN], M15, end, end, 0, None, &[]).is_empty());
}

#[test]
fn the_record_begins_at_the_first_close_looked_at_and_walks_on_a_page_at_a_time() {
    assert_eq!(next_read(None, 10 * M15, 10 * M15, M15), Some(10 * M15), "the first look reads to the newest close");
    assert_eq!(next_read(Some(10 * M15), 0, 10 * M15, M15), None);
    assert_eq!(next_read(Some(10 * M15), 0, 11 * M15, M15), Some(11 * M15));
    assert_eq!(next_read(Some(0), 0, 2000 * M15, M15), Some(PAGE_BARS * M15), "after a pause: a page");
    assert_eq!(next_read(None, 10 * M15, 900 * M15, M15), Some(10 * M15), "a first read that failed for a while still reads to where the record began");
    // Entered at the first close looked at: a forward case, though not read at its own close.
    assert_eq!(origin(100, 100, 100, 100), "live");
    assert_eq!(origin(100, 100, 200, 300), "caught_up");
    assert_eq!(origin(99, 100, 100, 100), "backfill");
}

#[test]
fn gaps_are_the_runs_of_missing_bars_to_the_close() {
    let at = |i: i64| Candle { open_time: i * M15, open: 1.0, high: 1.0, low: 1.0, close: 1.0, volume: 1.0, quote_volume: None, taker_buy: None };
    let bars = [at(0), at(1), at(4), at(5)];
    assert_eq!(gaps(&bars, M15, 6 * M15), vec![(2 * M15, 4 * M15)]);
    assert_eq!(gaps(&bars, M15, 8 * M15), vec![(2 * M15, 4 * M15), (6 * M15, 8 * M15)]);
    let rows = vec![(at(2), 1.0), (at(1), 2.0), (at(2), 3.0)];
    assert_eq!(tidy(rows).iter().map(|(b, _)| b.open_time).collect::<Vec<_>>(), [M15, 2 * M15]);
}

fn trade() -> Trade {
    Trade { frame: Frame::M15, side: Side::Bull, third_at: 0, turn_at: M15, entry_at: 2 * M15, entry: 100.0, tp: [101.0, 102.0, 104.0], sl: 98.0, push_at: None }
}

fn five_at(at: i64, high: f64, low: f64, close: f64) -> Candle {
    Candle { open_time: at, open: close, high, low, close, volume: 1.0, quote_volume: None, taker_buy: None }
}

/// Quiet five-minute bars from the trade's entry, `n` of them.
fn quiet(t: &Trade, n: i64) -> Vec<Candle> {
    (0..n).map(|k| five_at(t.entry_at + k * FIVE_MS, 100.2, 99.8, 100.0)).collect()
}

#[test]
fn a_trade_with_only_its_first_bar_there_is_not_closed_on_it() {
    let t = trade();
    // V1 runs 24 fifteen-minute bars, 72 five-minute ones; only the first is there, the clock long past.
    let (kept, done) = evaluate(&t, &json!({"result": "none"}), &quiet(&t, 1), None);
    assert!(!done);
    assert_eq!((kept["V1"]["result"].as_str(), kept["V1"]["done"].as_bool()), (Some("open"), Some(false)), "{kept:?}");
    // Known for certain not to come: void, not a time exit on the one bar.
    let (kept, done) = evaluate(&t, &json!({"result": "none"}), &quiet(&t, 1), Some(t.entry_at + FIVE_MS));
    assert!(done);
    for id in ["M0", "V1", "V2", "V3"] {
        assert_eq!((kept[id]["result"].as_str(), kept[id]["reason"].as_str(), kept[id]["r"].is_null()), (Some("void"), Some("gap"), true), "{id}: {kept:?}");
    }
}

#[test]
fn a_stop_after_a_missing_bar_is_not_played_past_it_and_an_exit_before_it_stands() {
    let t = trade();
    // A gap at the fourth bar; the stop is reached on the bar after it.
    let mut five = quiet(&t, 3);
    five.push(five_at(t.entry_at + 4 * FIVE_MS, 100.0, 97.0, 97.5));
    five.extend((5..200).map(|k| five_at(t.entry_at + k * FIVE_MS, 100.2, 99.8, 100.0)));
    let (kept, _) = evaluate(&t, &json!({"result": "none"}), &five, None);
    assert_eq!(kept["V1"]["result"], "open", "the stop past the gap is not seen until the gap is filled");
    let gap = Some(t.entry_at + 3 * FIVE_MS);
    let (kept, done) = evaluate(&t, &json!({"result": "none"}), &five, gap);
    assert!(done);
    assert_eq!((kept["V1"]["result"].as_str(), kept["V1"]["gap_at"].as_i64()), (Some("void"), gap));
    // Out before the gap: the exit stands.
    let mut won = vec![five_at(t.entry_at, 102.5, 99.9, 102.0)];
    won.extend((2..200).map(|k| five_at(t.entry_at + k * FIVE_MS, 100.2, 99.8, 100.0)));
    let (kept, _) = evaluate(&t, &json!({"result": "none"}), &won, Some(t.entry_at + FIVE_MS));
    assert_eq!(kept["V1"]["result"], "target");
    assert_eq!(kept["V2"]["result"], "void", "V2 was still open at the gap");
}

#[test]
fn every_plan_is_closed_in_time_when_its_bars_are_all_there() {
    let t = trade();
    let (kept, done) = evaluate(&t, &json!({"result": "none"}), &quiet(&t, 48 * 3), None);
    assert!(done, "{kept:?}");
    assert_eq!((kept["V1"]["result"].as_str(), kept["V1"]["parts"][0][2].as_i64()), (Some("time"), Some(t.entry_at + 71 * FIVE_MS)));
    assert_eq!((kept["V2"]["result"].as_str(), kept["V2"]["parts"][0][2].as_i64()), (Some("time"), Some(t.entry_at + 143 * FIVE_MS)));
    assert_eq!(kept["M0"]["result"], "expired");
    assert_eq!(kept["F1"]["result"], "none");
    // One bar short of V2's time: V1 and M0 are out, V2 and V3 are not.
    let (kept, done) = evaluate(&t, &json!({"result": "none"}), &quiet(&t, 48 * 3 - 1), None);
    assert!(!done);
    assert_eq!((kept["V1"]["done"].as_bool(), kept["V2"]["done"].as_bool()), (Some(true), Some(false)));
}

#[test]
fn f1_needs_every_bar_from_the_turn_to_its_entry() {
    let t = trade();
    let trigger = json!({"result": "at", "entry": 100.1, "entry_at": t.entry_at + 2 * M15, "bars": 2});
    // Its entry two bars on; only the first five-minute bar is there.
    let (kept, _) = evaluate(&t, &trigger, &quiet(&t, 1), None);
    assert_eq!(kept["F1"]["result"], "waiting");
    let (kept, _) = evaluate(&t, &trigger, &quiet(&t, 1), Some(t.entry_at + FIVE_MS));
    assert_eq!(kept["F1"]["result"], "void");
    // All there and quiet: entered at the trigger's close, V1 from there.
    let (kept, _) = evaluate(&t, &trigger, &quiet(&t, 100), None);
    assert_eq!((kept["F1"]["entry"].as_f64(), kept["F1"]["entry_at"].as_i64(), kept["F1"]["result"].as_str()), (Some(100.1), Some(t.entry_at + 2 * M15), Some("time")));
    // The first take-profit reached on the way: no entry.
    let mut spoilt = quiet(&t, 100);
    spoilt[3].high = 101.5;
    let (kept, _) = evaluate(&t, &trigger, &spoilt, None);
    assert_eq!((kept["F1"]["result"].as_str(), kept["F1"]["spoilt"].as_bool()), (Some("none"), Some(true)));
    assert_eq!(kept["F1_trigger"], trigger, "the trigger is kept for the next look");
}

#[test]
fn the_trigger_is_read_from_unbroken_bars_and_a_bar_that_never_came_ends_it() {
    let bars = series(0);
    let turn_at = bars[TURN].open_time;
    let third_at = bars[THIRD].open_time;
    let last_open = turn_at + F1_BARS as i64 * M15;
    let upto = |n: usize| bars[..=n].to_vec();
    let state = trigger_state(Side::Bear, &upto(TURN + F1_BARS), third_at, turn_at, M15, last_open, last_open + M15 + SETTLE_MS, false);
    assert!(matches!(state["result"].as_str(), Some("at" | "none")), "{state}");
    // Two bars closed: it waits.
    let short = upto(TURN + 2);
    let waiting = trigger_state(Side::Bear, &short, third_at, turn_at, M15, last_open, bars[TURN + 3].open_time + SETTLE_MS, false);
    if state["result"] == "none" || state["bars"].as_u64() > Some(2) {
        assert_eq!(waiting["result"], "waiting");
        assert!(waiting.get("missing_at").is_none(), "nothing due is missing: {waiting}");
        // The next bar due and not there: waited for until asked again and past the grace.
        let late = last_open + M15 + GRACE_MS;
        let once = trigger_state(Side::Bear, &short, third_at, turn_at, M15, last_open, late, false);
        assert_eq!((once["result"].as_str(), once["missing_at"].as_i64()), (Some("waiting"), Some(bars[TURN + 3].open_time)));
        let gone = trigger_state(Side::Bear, &short, third_at, turn_at, M15, last_open, late, true);
        assert_eq!((gone["result"].as_str(), gone["gap_at"].as_i64()), (Some("void"), Some(bars[TURN + 3].open_time)));
        let soon = trigger_state(Side::Bear, &short, third_at, turn_at, M15, last_open, bars[TURN + 4].open_time + SETTLE_MS, true);
        assert_eq!(soon["result"], "waiting", "asked again but not past the grace");
    }
    // A bar missing between the third drive and the turn: waited for, then void with where it was.
    let mut holed = upto(TURN + F1_BARS);
    holed.remove(THIRD + 1);
    assert_eq!(trigger_state(Side::Bear, &holed, third_at, turn_at, M15, last_open, last_open + M15, false)["result"], "waiting");
    let void = trigger_state(Side::Bear, &holed, third_at, turn_at, M15, last_open, last_open + M15 + GRACE_MS, true);
    assert_eq!((void["result"].as_str(), void["gap_at"].as_i64()), (Some("void"), Some(bars[THIRD + 1].open_time)));
    // The turn's bar not in an answer a minute after the close: it waits, it is not void.
    let before = upto(TURN - 1);
    let first = trigger_state(Side::Bear, &before, third_at, turn_at, M15, last_open, turn_at + M15 + SETTLE_MS, false);
    assert_eq!(first["result"], "waiting", "{first}");
    assert_eq!(trigger_state(Side::Bear, &before, third_at, turn_at, M15, last_open, turn_at + M15 + SETTLE_MS, true)["result"], "waiting");
    // An answer that begins at the third drive: no WaveTrend of its own, it waits for the lead; void only once confirmed.
    let cut = bars[THIRD..=TURN + F1_BARS].to_vec();
    let lead = trigger_state(Side::Bear, &cut, third_at, turn_at, M15, last_open, last_open + M15 + GRACE_MS, false);
    assert_eq!((lead["result"].as_str(), lead["missing_at"].as_i64()), (Some("waiting"), Some(bars[THIRD - 1].open_time)));
    let gone = trigger_state(Side::Bear, &cut, third_at, turn_at, M15, last_open, last_open + M15 + GRACE_MS, true);
    assert_eq!((gone["result"].as_str(), gone["reason"].as_str()), (Some("void"), Some("warmup")));
    assert_eq!(trigger_state(Side::Bear, &bars[THIRD - F1_WARM..=TURN + F1_BARS], third_at, turn_at, M15, last_open, last_open + M15 + SETTLE_MS, false), state, "its lead is enough");
    // A bar missing after a trigger does not undo it.
    if let Some(n) = state["bars"].as_u64().filter(|&n| (n as usize) < F1_BARS) {
        let mut after = upto(TURN + F1_BARS);
        after.remove(TURN + n as usize + 1);
        assert_eq!(trigger_state(Side::Bear, &after, third_at, turn_at, M15, last_open, last_open + M15 + GRACE_MS, true), state);
    }
}

#[test]
fn a_read_needs_its_lead_before_each_new_close_and_a_turn_over_a_missing_bar_is_not_kept() {
    let bars = series(0);
    let taker = vec![50.0; bars.len()];
    // The review's read: 481 bars to the close after the turn, the one before it read through.
    let window = &bars[TURN - LEAD + 1..=TURN + 1];
    assert!(lead_before(window, bars[TURN].open_time) < LEAD, "too short: read further back, not walked on");
    assert_eq!(lead_before(&bars[..=TURN + 1], bars[TURN].open_time), TURN);
    // A bar of the third push missing for good: the gap is noted, the turn is not kept as a case.
    let end = bars[TURN].open_time + M15;
    let mut holed: Vec<Candle> = bars[..=TURN].to_vec();
    holed.remove(THIRD - 10);
    let holes = gaps(&holed, M15, end);
    assert_eq!(holes, vec![(bars[THIRD - 10].open_time, bars[THIRD - 9].open_time)]);
    let taker = &taker[..holed.len()];
    assert_eq!(found(&holed, taker, M15, end, end, 0, Some(end - M15), &[]).len(), 1, "without its gaps it would be kept");
    assert!(found(&holed, taker, M15, end, end, 0, Some(end - M15), &holes).is_empty());
    // A gap before the first drive leaves it.
    let first = turns(&bars[..=TURN], Some(&vec![50.0; TURN + 1])).into_iter().find(|t| t.at == TURN).unwrap().first;
    let early = [(bars[first - 5].open_time, bars[first - 4].open_time)];
    assert_eq!(found(&bars[..=TURN], &vec![50.0; TURN + 1], M15, end, end, 0, Some(end - M15), &early).len(), 1);
}

#[test]
fn the_export_cursor_is_read_strictly() {
    assert_eq!(cursor("5:15m:bear:3"), Some((5, "15m".into(), "bear".into(), 3)));
    assert_eq!(cursor("5:4h:bear:3"), None);
    assert_eq!(cursor("5:15m:up:3"), None);
    assert_eq!(cursor("5:15m:bear:3:9"), None);
    assert_eq!(cursor("x:15m:bear:3"), None);
}

// --- through the recorder's own write path, on CI's database --------------------------

mod recorded {
    use super::*;
    use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
    use std::sync::Mutex;

    /// The tests of the write path share the tables: one at a time.
    static TABLES_IN_USE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    async fn fresh(pool: &deadpool_postgres::Pool) {
        pool.get().await.unwrap().batch_execute("DROP TABLE IF EXISTS drives_forward, drives_forward_frame, drives_forward_gap, drives_forward_pilot; DELETE FROM fork_schema WHERE name = 'drives_forward'").await.ok();
    }

    /// 01.01.2025, a Wednesday at midnight UTC.
    const BASE: i64 = 1_735_689_600_000;

    /// What the pretend Binance answers from, and how.
    struct Market {
        m15: Vec<(Candle, f64)>,
        h1: Vec<(Candle, f64)>,
        m5: Vec<(Candle, f64)>,
        now: AtomicI64,
        /// Fifteen-minute bars from this open on are not there yet.
        late_from: AtomicI64,
        /// Open interest answers this many times with an error.
        oi_fails: AtomicUsize,
        /// Fifteen-minute answers hold at most this many bars, when not 0.
        short: AtomicUsize,
        /// Spot answers this many times with no bars, as a 200.
        spot_empty: AtomicUsize,
        /// Fifteen-minute bars opening at these are not in any answer.
        gone: Mutex<Vec<i64>>,
        asked: Mutex<Vec<String>>,
    }

    fn rows(bars: &[(Candle, f64)], step: i64, q: &std::collections::HashMap<String, String>, now: i64, late: i64, cap: usize, gone: &[i64]) -> Value {
        let n = |k: &str| q.get(k).and_then(|v| v.parse::<i64>().ok());
        let (start, end) = (n("startTime"), n("endTime"));
        let limit = (n("limit").unwrap_or(500) as usize).min(if cap > 0 { cap } else { usize::MAX });
        let there: Vec<&(Candle, f64)> = bars.iter().filter(|(b, _)| b.open_time <= now && b.open_time < late && !gone.contains(&b.open_time) && start.is_none_or(|s| b.open_time >= s) && end.is_none_or(|e| b.open_time <= e)).collect();
        let page: Vec<&(Candle, f64)> = if start.is_some() { there.into_iter().take(limit).collect() } else { there[there.len().saturating_sub(limit)..].to_vec() };
        Value::Array(
            page.iter()
                .map(|(b, t)| json!([b.open_time, b.open.to_string(), b.high.to_string(), b.low.to_string(), b.close.to_string(), b.volume.to_string(), b.open_time + step - 1, "0", 1, t.to_string(), "0", "0"]))
                .collect(),
        )
    }

    async fn pretend(market: Arc<Market>) -> String {
        use axum::extract::Query;
        use std::collections::HashMap;
        let perp = {
            let market = market.clone();
            move |Query(q): Query<HashMap<String, String>>| {
                let market = market.clone();
                async move {
                    let now = market.now.load(Ordering::SeqCst);
                    let interval = q.get("interval").cloned().unwrap_or_default();
                    market.asked.lock().unwrap().push(format!("perp {interval}"));
                    let (bars, step, late, cap) = match interval.as_str() {
                        "15m" => (&market.m15, M15, market.late_from.load(Ordering::SeqCst), market.short.load(Ordering::SeqCst)),
                        "1h" => (&market.h1, 4 * M15, i64::MAX, 0),
                        _ => (&market.m5, FIVE_MS, i64::MAX, 0),
                    };
                    let gone = if interval == "15m" { market.gone.lock().unwrap().clone() } else { Vec::new() };
                    Json(rows(bars, step, &q, now, late, cap, &gone))
                }
            }
        };
        let spot = {
            let market = market.clone();
            move |Query(q): Query<HashMap<String, String>>| {
                let market = market.clone();
                async move {
                    market.asked.lock().unwrap().push("spot".into());
                    if market.spot_empty.load(Ordering::SeqCst) > 0 {
                        market.spot_empty.fetch_sub(1, Ordering::SeqCst);
                        return Json(json!([]));
                    }
                    Json(rows(&market.m5, FIVE_MS, &q, market.now.load(Ordering::SeqCst), i64::MAX, 0, &[]))
                }
            }
        };
        let oi = {
            let market = market.clone();
            move |Query(q): Query<HashMap<String, String>>| {
                let market = market.clone();
                async move {
                    market.asked.lock().unwrap().push("oi".into());
                    if market.oi_fails.load(Ordering::SeqCst) > 0 {
                        market.oi_fails.fetch_sub(1, Ordering::SeqCst);
                        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({}))).into_response();
                    }
                    let n = |k: &str| q.get(k).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
                    let list: Vec<Value> = (n("startTime")..=n("endTime")).step_by(FIVE_MS as usize).filter(|t| t % FIVE_MS == 0).map(|t| json!({"symbol": "BTCUSDT", "sumOpenInterest": format!("{}", 1000.0 + (t - BASE) as f64 / FIVE_MS as f64 * 0.1), "timestamp": t})).collect();
                    Json(Value::Array(list)).into_response()
                }
            }
        };
        let app = axum::Router::new().route("/fapi/v1/klines", axum::routing::get(perp)).route("/api/v3/klines", axum::routing::get(spot)).route("/futures/data/openInterestHist", axum::routing::get(oi));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        base
    }

    fn market() -> Market {
        let m15: Vec<(Candle, f64)> = series(BASE).into_iter().map(|b| (b, 50.0)).collect();
        let h1 = m15
            .chunks(4)
            .filter(|c| c.len() == 4)
            .map(|c| {
                let (hi, lo) = c.iter().fold((f64::MIN, f64::MAX), |(h, l), (b, _)| (h.max(b.high), l.min(b.low)));
                (Candle { open_time: c[0].0.open_time, open: c[0].0.open, high: hi, low: lo, close: c[3].0.close, volume: 400.0, quote_volume: None, taker_buy: None }, 200.0)
            })
            .collect();
        // Each fifteen minutes as three bars of five with its range; spot takers sell a little.
        let m5 = m15.iter().flat_map(|(b, _)| (0..3).map(move |k| (Candle { open_time: b.open_time + k * FIVE_MS, volume: 10.0, ..*b }, 4.0))).collect();
        Market { m15, h1, m5, now: AtomicI64::new(0), late_from: AtomicI64::new(i64::MAX), oi_fails: AtomicUsize::new(0), short: AtomicUsize::new(0), spot_empty: AtomicUsize::new(0), gone: Mutex::new(Vec::new()), asked: Mutex::new(Vec::new()) }
    }

    async fn the_turn(pool: &deadpool_postgres::Pool, third_at: i64) -> Option<tokio_postgres::Row> {
        pool.get().await.unwrap().query_opt("SELECT origin, f3_status, f3_tries, f3, f3_oi, f3_imb, done, outcomes, evaluated_to, logged_at FROM drives_forward WHERE frame = '15m' AND side = 'bear' AND third_at = $1", &[&third_at]).await.unwrap()
    }

    async fn frame(pool: &deadpool_postgres::Pool, id: &str) -> Option<(i64, Option<i64>)> {
        pool.get().await.unwrap().query_opt("SELECT started_at, done_to FROM drives_forward_frame WHERE frame = $1", &[&id]).await.unwrap().map(|r| (r.get(0), r.get(1)))
    }

    #[tokio::test]
    async fn the_recorder_keeps_a_turn_once_from_its_first_look_through_a_late_bar_a_failed_read_and_a_restart() {
        let Some(pool) = crate::test_database().await else { return };
        let _one = TABLES_IN_USE.lock().await;
        // Its tables, from a database on upstream's migrations (V84): a table of the pilot first, kept aside.
        {
            let client = pool.get().await.unwrap();
            client.batch_execute("DROP TABLE IF EXISTS drives_forward, drives_forward_frame, drives_forward_gap, drives_forward_pilot; DELETE FROM fork_schema WHERE name = 'drives_forward'").await.ok();
            client.batch_execute("CREATE TABLE drives_forward (frame TEXT NOT NULL, side TEXT NOT NULL, third_at BIGINT NOT NULL, PRIMARY KEY (frame, side, third_at)); INSERT INTO drives_forward VALUES ('15m', 'bear', 1)").await.unwrap();
        }
        let data = Arc::new(market());
        let base = pretend(data.clone()).await;
        let http = reqwest::Client::new();
        let mut first = Recorder::new(pool.clone(), http.clone(), &base, &base, Duration::ZERO);
        assert_eq!(first.schema(BASE).await.unwrap(), Schema::Ready);
        assert_eq!(first.schema(BASE).await.unwrap(), Schema::Ready, "once made, checked");
        let client = pool.get().await.unwrap();
        assert_eq!(client.query_one("SELECT count(*) FROM drives_forward_pilot", &[]).await.unwrap().get::<_, i64>(0), 1, "the pilot's rows are kept");
        assert_eq!(client.query_one("SELECT version FROM fork_schema WHERE name = 'drives_forward'", &[]).await.unwrap().get::<_, i32>(0), SCHEMA_VERSION);
        // A column not as written: the recorder says so and stays off.
        client.batch_execute("ALTER TABLE drives_forward ADD COLUMN stray INT").await.unwrap();
        assert!(matches!(first.schema(BASE).await.unwrap(), Schema::Other(why) if why.contains("stray")));
        client.batch_execute("ALTER TABLE drives_forward DROP COLUMN stray").await.unwrap();
        drop(client);

        let bars = series(BASE);
        let close = |i: usize| bars[i].open_time + M15;
        let at = |i: usize| close(i) + SETTLE_MS + 1_000;
        let third_at = bars[THIRD].open_time;

        // The first look, before the turn: no row, but where the record began is kept.
        data.now.store(at(700), Ordering::SeqCst);
        first.tick(at(700)).await;
        assert_eq!(frame(&pool, "15m").await, Some((close(700), Some(close(700)))));
        assert_eq!(frame(&pool, "1h").await.map(|f| f.0), Some(close(700).div_euclid(4 * M15) * 4 * M15), "begun, though its read had too few bars");
        assert!(the_turn(&pool, third_at).await.is_none());

        // At the turn's close its bar is late: nothing read past the last close, nothing kept.
        data.now.store(at(TURN), Ordering::SeqCst);
        data.late_from.store(bars[TURN].open_time, Ordering::SeqCst);
        first.tick(at(TURN)).await;
        assert_eq!(frame(&pool, "15m").await, Some((close(700), Some(close(700)))));
        assert!(the_turn(&pool, third_at).await.is_none());
        // It comes within the minute: the turn is kept, read at its own close.
        data.late_from.store(i64::MAX, Ordering::SeqCst);
        first.tick(at(TURN)).await;
        let row = the_turn(&pool, third_at).await.expect("the turn");
        assert_eq!((row.get::<_, String>(0), row.get::<_, String>(1), row.get::<_, bool>(6)), ("live".into(), "pending".into(), false));
        assert_eq!(frame(&pool, "15m").await, Some((close(700), Some(close(TURN)))));

        // Open interest does not answer at the next close: F3 waits, a try counted.
        data.now.store(at(TURN + 1), Ordering::SeqCst);
        data.oi_fails.store(TRIES as usize, Ordering::SeqCst);
        first.tick(at(TURN + 1)).await;
        let row = the_turn(&pool, third_at).await.unwrap();
        assert_eq!((row.get::<_, String>(1), row.get::<_, i32>(2)), ("pending".into(), 1));
        let evaluated: i64 = row.get(8);
        assert!(evaluated > close(TURN), "played on meanwhile");
        // It answers at the one after: F3 from open interest over the push and spot's five minutes.
        data.now.store(at(TURN + 2), Ordering::SeqCst);
        first.tick(at(TURN + 2)).await;
        let row = the_turn(&pool, third_at).await.unwrap();
        assert_eq!((row.get::<_, String>(1), row.get::<_, i32>(2)), ("ok".into(), 1));
        let oi_change = (1000.0 + (close(THIRD) - BASE) as f64 / FIVE_MS as f64 * 0.1) / (1000.0 + (close(PUSH) - BASE) as f64 / FIVE_MS as f64 * 0.1) - 1.0;
        assert!((row.get::<_, f64>(4) - oi_change).abs() < 1e-12);
        assert!((row.get::<_, f64>(5) - (2.0 * 4.0 - 10.0) / 10.0).abs() < 1e-12);
        assert_eq!(row.get::<_, Option<bool>>(3), Some(f3_state(Side::Bear, oi_change, -0.2)));

        // A restart two days on: the record walks on from where it stood, and every plan is out.
        let mut second = Recorder::new(pool.clone(), http, &base, &base, Duration::ZERO);
        assert_eq!(second.schema(BASE).await.unwrap(), Schema::Ready);
        let later = TURN + 48 * 4 + 8;
        data.now.store(at(later), Ordering::SeqCst);
        second.tick(at(later)).await;
        assert_eq!(frame(&pool, "15m").await, Some((close(700), Some(close(later)))));
        let row = the_turn(&pool, third_at).await.unwrap();
        let kept: Value = row.get(7);
        assert!(row.get::<_, bool>(6), "{kept}");
        for id in ["M0", "V1", "V2", "V3", "F1"] {
            assert_eq!(kept[id]["done"], true, "{id}: {kept}");
        }
        let (logged, outcomes) = (row.get::<_, i64>(9), kept.clone());
        // Once more, and a slow look from before: one row, nothing reopened or set back.
        second.tick(at(later)).await;
        first.followed = i64::MIN;
        first.tick(at(TURN + 2)).await;
        let client = pool.get().await.unwrap();
        // A look that read the row while it was open and writes only now.
        let r = client.query_one("SELECT turn_at, entry_at, entry, tp, sl, push_at FROM drives_forward WHERE frame = '15m' AND side = 'bear' AND third_at = $1", &[&third_at]).await.unwrap();
        let tp: Vec<f64> = r.get(3);
        let stale = Trade { frame: Frame::M15, side: Side::Bear, third_at, turn_at: r.get(0), entry_at: r.get(1), entry: r.get(2), tp: [tp[0], tp[1], tp[2]], sl: r.get(4), push_at: r.get(5) };
        first.play_on(&stale, &json!({}), evaluated, at(TURN + 2)).await.unwrap();
        assert_eq!(client.query_one("SELECT count(*) FROM drives_forward WHERE frame = '15m' AND side = 'bear' AND third_at = $1", &[&third_at]).await.unwrap().get::<_, i64>(0), 1);
        let row = the_turn(&pool, third_at).await.unwrap();
        assert_eq!((row.get::<_, bool>(6), row.get::<_, Value>(7), row.get::<_, i64>(9)), (true, outcomes, logged));
        assert_eq!(frame(&pool, "15m").await, Some((close(700), Some(close(later)))));
        // The admin's export: where each length began, and the rows a page at a time in entry order.
        let all = export(&pool, None, EXPORT_ROWS).await.unwrap();
        assert_eq!((all["schema"].as_i64(), all["next"].is_null(), all["frames"].as_array().map(Vec::len)), (Some(SCHEMA_VERSION as i64), true, Some(2)));
        let ours = all["rows"].as_array().unwrap().iter().find(|r| r["third_at"] == third_at).expect("the turn exported");
        assert_eq!((ours["origin"].as_str(), ours["f3_status"].as_str(), ours["outcomes"]["V1"]["done"].as_bool()), (Some("live"), Some("ok"), Some(true)));
        let mut paged = Vec::new();
        let mut after = None;
        loop {
            let page = export(&pool, after.clone(), 1).await.unwrap();
            paged.extend(page["rows"].as_array().unwrap().iter().cloned());
            let Some(next) = page["next"].as_str() else { break };
            after = Some(cursor(next).unwrap());
        }
        assert_eq!(paged, all["rows"].as_array().unwrap().clone(), "a page at a time, each row once");
        client.batch_execute("DROP TABLE drives_forward, drives_forward_frame, drives_forward_gap, drives_forward_pilot; DELETE FROM fork_schema WHERE name = 'drives_forward'").await.unwrap();
    }

    #[tokio::test]
    async fn a_short_answer_is_read_on_further_back_and_a_spot_answer_without_bars_is_asked_again() {
        let Some(pool) = crate::test_database().await else { return };
        let _one = TABLES_IN_USE.lock().await;
        fresh(&pool).await;
        let data = Arc::new(market());
        let base = pretend(data.clone()).await;
        let mut rec = Recorder::new(pool.clone(), reqwest::Client::new(), &base, &base, Duration::ZERO);
        assert_eq!(rec.schema(BASE).await.unwrap(), Schema::Ready);
        let bars = series(BASE);
        let close = |i: usize| bars[i].open_time + M15;
        let at = |i: usize| close(i) + SETTLE_MS + 1_000;
        let third_at = bars[THIRD].open_time;
        data.now.store(at(700), Ordering::SeqCst);
        rec.tick(at(700)).await;
        assert_eq!(frame(&pool, "15m").await, Some((close(700), Some(close(700)))));

        // Binance answers with 100 bars: too few before the close read through, however far back; nothing moves on.
        data.short.store(100, Ordering::SeqCst);
        data.now.store(at(TURN + 1), Ordering::SeqCst);
        rec.tick(at(TURN + 1)).await;
        assert_eq!(frame(&pool, "15m").await, Some((close(700), Some(close(700)))));
        assert!(the_turn(&pool, third_at).await.is_none());
        // With 481, the turn sits before the answer's lead: read on further back, it is kept and not passed over.
        data.short.store(LEAD + 1, Ordering::SeqCst);
        rec.tick(at(TURN + 1)).await;
        let row = the_turn(&pool, third_at).await.expect("the turn, not skipped");
        assert_eq!((row.get::<_, String>(0), row.get::<_, String>(1)), ("caught_up".into(), "pending".into()));
        assert_eq!(frame(&pool, "15m").await, Some((close(700), Some(close(TURN + 1)))));
        data.short.store(0, Ordering::SeqCst);

        // Spot answers with no bars an hour after the push: a try counted, not missing.
        data.spot_empty.store(usize::MAX / 2, Ordering::SeqCst);
        data.now.store(at(TURN + 2), Ordering::SeqCst);
        rec.tick(at(TURN + 2)).await;
        let row = the_turn(&pool, third_at).await.unwrap();
        assert_eq!((row.get::<_, String>(1), row.get::<_, i32>(2)), ("pending".into(), 1));
        // It answers in full at the next close.
        data.spot_empty.store(0, Ordering::SeqCst);
        data.now.store(at(TURN + 3), Ordering::SeqCst);
        rec.tick(at(TURN + 3)).await;
        let row = the_turn(&pool, third_at).await.unwrap();
        assert_eq!((row.get::<_, String>(1), row.get::<_, i32>(2)), ("ok".into(), 1));
        fresh(&pool).await;
    }

    async fn rows_of(pool: &deadpool_postgres::Pool, third_at: i64) -> i64 {
        pool.get().await.unwrap().query_one("SELECT count(*) FROM drives_forward WHERE frame = '15m' AND side = 'bear' AND third_at = $1", &[&third_at]).await.unwrap().get(0)
    }

    #[tokio::test]
    async fn two_bars_missing_wait_for_the_newest_and_the_turn_is_kept_once_they_come() {
        let Some(pool) = crate::test_database().await else { return };
        let _one = TABLES_IN_USE.lock().await;
        fresh(&pool).await;
        let data = Arc::new(market());
        let base = pretend(data.clone()).await;
        let mut rec = Recorder::new(pool.clone(), reqwest::Client::new(), &base, &base, Duration::ZERO);
        assert_eq!(rec.schema(BASE).await.unwrap(), Schema::Ready);
        let bars = series(BASE);
        let close = |i: usize| bars[i].open_time + M15;
        let at = |i: usize| close(i) + SETTLE_MS + 1_000;
        let third_at = bars[THIRD].open_time;
        data.now.store(at(700), Ordering::SeqCst);
        rec.tick(at(700)).await;
        // The review's probe: the turn's bar and the one before missing, read 61 s after the next close.
        *data.gone.lock().unwrap() = vec![bars[TURN - 1].open_time, bars[TURN].open_time];
        data.now.store(at(TURN + 1), Ordering::SeqCst);
        rec.tick(at(TURN + 1)).await;
        assert_eq!(frame(&pool, "15m").await, Some((close(700), Some(close(700)))), "the newest missing close is 961 s old: not read through");
        assert_eq!(rows_of(&pool, third_at).await, 0);
        // Both come: the turn is kept once, a forward case read late.
        data.gone.lock().unwrap().clear();
        data.now.store(at(TURN + 2), Ordering::SeqCst);
        rec.tick(at(TURN + 2)).await;
        assert_eq!(rows_of(&pool, third_at).await, 1);
        assert_eq!(the_turn(&pool, third_at).await.unwrap().get::<_, String>(0), "caught_up");
        assert_eq!(frame(&pool, "15m").await, Some((close(700), Some(close(TURN + 2)))));
        rec.tick(at(TURN + 2)).await;
        assert_eq!(rows_of(&pool, third_at).await, 1);
        fresh(&pool).await;
    }

    #[tokio::test]
    async fn f1_from_short_answers_waits_and_comes_out_as_from_the_whole_series() {
        let Some(pool) = crate::test_database().await else { return };
        let _one = TABLES_IN_USE.lock().await;
        fresh(&pool).await;
        let data = Arc::new(market());
        let base = pretend(data.clone()).await;
        let mut rec = Recorder::new(pool.clone(), reqwest::Client::new(), &base, &base, Duration::ZERO);
        assert_eq!(rec.schema(BASE).await.unwrap(), Schema::Ready);
        let bars = series(BASE);
        let close = |i: usize| bars[i].open_time + M15;
        let at = |i: usize| close(i) + SETTLE_MS + 1_000;
        let third_at = bars[THIRD].open_time;
        let (turn_at, last_open) = (bars[TURN].open_time, bars[TURN + F1_BARS].open_time);
        let whole = trigger_state(Side::Bear, &bars[..=TURN + F1_BARS], third_at, turn_at, M15, last_open, last_open + M15 + GRACE_MS, false);
        assert_eq!(whole["result"], "at", "{whole}");
        data.now.store(at(700), Ordering::SeqCst);
        rec.tick(at(700)).await;
        // The turn found from whole answers; its trigger read only after, from nine bars an answer (the review's probe).
        data.now.store(at(TURN), Ordering::SeqCst);
        rec.detect(Frame::M15, at(TURN)).await.unwrap();
        assert!(the_turn(&pool, third_at).await.is_some());
        data.short.store(9, Ordering::SeqCst);
        data.now.store(at(TURN), Ordering::SeqCst);
        rec.tick(at(TURN)).await;
        for i in [TURN + F1_BARS + 1, TURN + F1_BARS + 4 * 4, TURN + 48] {
            data.now.store(at(i), Ordering::SeqCst);
            rec.tick(at(i)).await;
            let kept: Value = the_turn(&pool, third_at).await.unwrap().get(7);
            assert_eq!(kept["F1_trigger"]["result"], "waiting", "{kept}");
            assert_ne!(kept["F1"]["done"], true, "{kept}");
        }
        // Whole answers again: F1 as from the whole series.
        data.short.store(0, Ordering::SeqCst);
        data.now.store(at(TURN + 49), Ordering::SeqCst);
        rec.tick(at(TURN + 49)).await;
        let kept: Value = the_turn(&pool, third_at).await.unwrap().get(7);
        assert_eq!((&kept["F1_trigger"]["result"], &kept["F1_trigger"]["entry"], &kept["F1_trigger"]["entry_at"]), (&whole["result"], &whole["entry"], &whole["entry_at"]), "{kept}");
        assert_ne!(kept["F1"]["result"], "none", "{kept}");
        fresh(&pool).await;
    }

    /// A turn found at its close from whole answers, its trigger then read through `answers`, one look at each close given.
    async fn f1_through(gone: Vec<i64>, late_first: Option<i64>, looks: &[usize]) -> Vec<Value> {
        let Some(pool) = crate::test_database().await else { return Vec::new() };
        let _one = TABLES_IN_USE.lock().await;
        fresh(&pool).await;
        let data = Arc::new(market());
        *data.gone.lock().unwrap() = gone;
        let base = pretend(data.clone()).await;
        let mut rec = Recorder::new(pool.clone(), reqwest::Client::new(), &base, &base, Duration::ZERO);
        assert_eq!(rec.schema(BASE).await.unwrap(), Schema::Ready);
        let bars = series(BASE);
        let at = |i: usize| bars[i].open_time + M15 + SETTLE_MS + 1_000;
        let third_at = bars[THIRD].open_time;
        data.now.store(at(700), Ordering::SeqCst);
        rec.tick(at(700)).await;
        data.now.store(at(TURN), Ordering::SeqCst);
        rec.detect(Frame::M15, at(TURN)).await.unwrap();
        assert!(the_turn(&pool, third_at).await.is_some(), "the turn is found");
        let mut kept = Vec::new();
        for (k, &i) in looks.iter().enumerate() {
            data.late_from.store(if k == 0 { late_first.unwrap_or(i64::MAX) } else { i64::MAX }, Ordering::SeqCst);
            data.now.store(at(i), Ordering::SeqCst);
            rec.tick(at(i)).await;
            kept.push(the_turn(&pool, third_at).await.unwrap().get::<_, Value>(7));
        }
        fresh(&pool).await;
        kept
    }

    fn whole_trigger() -> Value {
        let bars = series(BASE);
        let last_open = bars[TURN + F1_BARS].open_time;
        trigger_state(Side::Bear, &bars[..=TURN + F1_BARS], bars[THIRD].open_time, bars[TURN].open_time, M15, last_open, last_open + M15 + GRACE_MS, false)
    }

    #[tokio::test]
    async fn empty_or_short_answers_of_the_third_drive_leave_f1_waiting_for_whole_ones() {
        let whole = whole_trigger();
        assert_eq!(whole["result"], "at");
        // The review's probes: the first trigger read gets no bars at all, or none from the third drive on.
        for late in [BASE, series(BASE)[THIRD].open_time] {
            let kept = f1_through(Vec::new(), Some(late), &[TURN, TURN + 1, TURN + 48]).await;
            let Some(first) = kept.first() else { return };
            assert_eq!(first["F1_trigger"]["result"], "waiting", "{late}: {first}");
            let last = kept.last().unwrap();
            assert_eq!((&last["F1_trigger"]["result"], &last["F1_trigger"]["entry"]), (&whole["result"], &whole["entry"]), "{late}: {last}");
            assert_eq!((last["F1"]["result"].as_str(), last["F1"]["done"].as_bool()), (Some("target"), Some(true)), "{late}: {last}");
        }
    }

    #[tokio::test]
    async fn a_bar_gone_at_the_edge_of_f1s_lead_ends_it_as_one_gone_inside() {
        let bars = series(BASE);
        // The review's probe: the bar THIRD - F1_WARM never there (it waited for good); and, as before, the one after it.
        for gap in [THIRD - F1_WARM, THIRD - F1_WARM + 1] {
            let kept = f1_through(vec![bars[gap].open_time], None, &[TURN, TURN + 1, TURN + 48]).await;
            let Some(last) = kept.last() else { return };
            // One short of its lead either way: void, and done, not left waiting.
            assert_eq!((last["F1_trigger"]["result"].as_str(), last["F1_trigger"]["reason"].as_str()), (Some("void"), Some("warmup")), "{gap}: {last}");
            assert_eq!(last["F1"]["done"], true, "{gap}: {last}");
        }
    }

    #[test]
    fn a_bar_is_gone_only_where_an_answer_from_before_it_ran_past_it() {
        let bars = series(0);
        let rows = |r: std::ops::Range<usize>| bars[r].iter().map(|b| (*b, 1.0)).collect::<Vec<_>>();
        let at = bars[10].open_time;
        let mut holed = rows(5..20);
        holed.retain(|(b, _)| b.open_time != at);
        assert!(gone(&holed, bars[5].open_time, at));
        assert!(gone(&rows(11..20), bars[9].open_time, at), "asked from before it, it is not there: gone, though the answer's first bar is after it");
        assert!(!gone(&[], bars[5].open_time, at), "an empty answer says nothing");
        assert!(!gone(&rows(5..9), bars[5].open_time, at), "one that stopped short of it says nothing");
        assert!(!gone(&rows(11..20), bars[11].open_time, at), "one asked from after it says nothing");
        assert!(!gone(&rows(5..20), bars[5].open_time, at), "it came");
    }
}
