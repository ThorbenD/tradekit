// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

//! The built-in indicators' sources, run over the same bars as the indicators
//! themselves and held to the same numbers; and the limits, each tried.
use super::*;
use tradoor_core::indicators::{self, Series};
use tradoor_core::studies::{compute_study, parse_studies};
use tradoor_core::Candle;

const HOUR: i64 = 3_600_000;

/// Three thousand hourly bars of a walk that trends, chops and gaps, with volume that varies.
fn candles() -> Vec<Candle> {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % 10_000) as f64 / 10_000.0
    };
    let mut price = 60_000.0;
    // A Monday, so the weeks turn inside the bars.
    let start = 1_798_934_400_000 - 3 * 24 * HOUR;
    (0..3_000)
        .map(|i| {
            let drift = if (i / 400) % 2 == 0 { 8.0 } else { -6.0 };
            let open = price + (next() - 0.5) * 40.0;
            let close = open + drift + (next() - 0.5) * 300.0;
            let high = open.max(close) + next() * 120.0;
            let low = open.min(close) - next() * 120.0;
            price = close;
            Candle { open_time: start + i as i64 * HOUR, open, high, low, close, volume: 50.0 + next() * 400.0, quote_volume: None, taker_buy: None }
        })
        .collect()
}

struct Columns {
    time: Vec<f64>,
    open: Vec<f64>,
    high: Vec<f64>,
    low: Vec<f64>,
    close: Vec<f64>,
    volume: Vec<f64>,
}

fn columns(c: &[Candle]) -> Columns {
    Columns {
        time: c.iter().map(|c| c.open_time as f64).collect(),
        open: c.iter().map(|c| c.open).collect(),
        high: c.iter().map(|c| c.high).collect(),
        low: c.iter().map(|c| c.low).collect(),
        close: c.iter().map(|c| c.close).collect(),
        volume: c.iter().map(|c| c.volume).collect(),
    }
}

fn source(name: &str) -> &'static str {
    match name {
        "sma" => include_str!("../sources/sma.frost"),
        "ema" => include_str!("../sources/ema.frost"),
        "bb" => include_str!("../sources/bb.frost"),
        "keltner" => include_str!("../sources/keltner.frost"),
        "rsi" => include_str!("../sources/rsi.frost"),
        "stochrsi" => include_str!("../sources/stochrsi.frost"),
        "macd" => include_str!("../sources/macd.frost"),
        "atr" => include_str!("../sources/atr.frost"),
        "vwap" => include_str!("../sources/vwap.frost"),
        "supertrend" => include_str!("../sources/supertrend.frost"),
        "swingmap" => include_str!("../sources/swingmap.frost"),
        "keylevels" => include_str!("../sources/keylevels.frost"),
        "htflevels" => include_str!("../sources/htflevels.frost"),
        "marketstate" => include_str!("../sources/marketstate.frost"),
        "spotperpbalance" => include_str!("../sources/spotperpbalance.frost"),
        "cvdsplit" => include_str!("../sources/cvdsplit.frost"),
        "volbasis" => include_str!("../sources/volbasis.frost"),
        "ribbon" => include_str!("../sources/ribbon.frost"),
        "ema200" => include_str!("../sources/ema200.frost"),
        "volume" => include_str!("../sources/volume.frost"),
        "ichimoku" => include_str!("../sources/ichimoku.frost"),
        "avwap" => include_str!("../sources/avwap.frost"),
        "moon" => include_str!("../sources/moon.frost"),
        "sessions" => include_str!("../sources/sessions.frost"),
        "cvd" => include_str!("../sources/cvd.frost"),
        "volumedelta" => include_str!("../sources/volumedelta.frost"),
        "cvdaggregated" => include_str!("../sources/cvdaggregated.frost"),
        "cvdbysize" => include_str!("../sources/cvdbysize.frost"),
        "obv" => include_str!("../sources/obv.frost"),
        "emacross" => include_str!("../sources/emacross.frost"),
        "smacross" => include_str!("../sources/smacross.frost"),
        "flowmarks" => include_str!("../sources/flowmarks.frost"),
        "fvg" => include_str!("../sources/fvg.frost"),
        "aggregatedvolume" => include_str!("../sources/aggregatedvolume.frost"),
        "velovolume" => include_str!("../sources/velovolume.frost"),
        "velofunding" => include_str!("../sources/velofunding.frost"),
        "velopremium" => include_str!("../sources/velopremium.frost"),
        "veloliquidations" => include_str!("../sources/veloliquidations.frost"),
        "aggregatedliquidations" => include_str!("../sources/aggregatedliquidations.frost"),
        "aggregatedfunding" => include_str!("../sources/aggregatedfunding.frost"),
        "obdepth" => include_str!("../sources/obdepth.frost"),
        "longshortratio" => include_str!("../sources/longshortratio.frost"),
        "coinbasepremium" => include_str!("../sources/coinbasepremium.frost"),
        "fedspread" => include_str!("../sources/fedspread.frost"),
        "spaghetti" => include_str!("../sources/spaghetti.frost"),
        _ => panic!("no source {name}"),
    }
}

fn run_source(name: &str, inputs: &[f64], c: &[Candle]) -> Output {
    let k = columns(c);
    let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
    run(source(name), inputs, &bars, 2).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn line<'a>(out: &'a Output, title: &str) -> &'a [f64] {
    &out.plots.iter().find(|p| p.title == title).unwrap_or_else(|| panic!("no line {title}")).values
}

/// The formula's line against the indicator's: no value in the same bars, and the
/// same number in the rest — to the last bit where `exact`, else to a billionth.
fn same(name: &str, got: &[f64], want: &Series, exact: bool) {
    assert_eq!(got.len(), want.len(), "{name}: bars");
    let mut compared = 0;
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        match w {
            None => assert!(g.is_nan(), "{name}: bar {i} has {g}, the indicator none"),
            Some(w) => {
                let ok = if exact { g == w } else { (g - w).abs() <= 1e-9 * w.abs().max(1.0) };
                assert!(ok, "{name}: bar {i} is {g}, the indicator {w}");
                compared += 1;
            }
        }
    }
    assert!(compared > 1_000, "{name}: only {compared} bars to compare");
}

fn closes(c: &[Candle]) -> Series {
    c.iter().map(|c| Some(c.close)).collect()
}

#[test]
fn the_averages_are_the_charts_own() {
    let c = candles();
    same("sma", line(&run_source("sma", &[20.0], &c), "SMA"), &indicators::sma(&closes(&c), 20), false);
    same("ema", line(&run_source("ema", &[50.0], &c), "EMA"), &indicators::ema(&closes(&c), 50), true);
    same("ema 200", line(&run_source("ema", &[200.0], &c), "EMA"), &indicators::ema(&closes(&c), 200), true);
}

#[test]
fn bollinger_and_keltner_bands_are_the_charts_own() {
    let c = candles();
    let out = run_source("bb", &[20.0, 2.0], &c);
    let b = indicators::bollinger(&closes(&c), 20, 2.0);
    same("bb upper", line(&out, "Upper"), &b.upper, true);
    same("bb basis", line(&out, "Basis"), &b.basis, true);
    same("bb lower", line(&out, "Lower"), &b.lower, true);
    assert_eq!(out.fills, vec![Fill { upper: 0, lower: 2, color: 0x2962_ffff }]);

    let out = run_source("keltner", &[20.0, 2.0, 10.0], &c);
    let kc = compute_study(&parse_studies("keltner:20:2:10", 12)[0], &c);
    let kline = |key: &str| kc.lines.iter().find(|l| l.key == key).unwrap().values.clone();
    same("kc upper", line(&out, "Upper"), &kline("upper"), true);
    same("kc basis", line(&out, "Basis"), &kline("basis"), true);
    same("kc lower", line(&out, "Lower"), &kline("lower"), true);
}

#[test]
fn rsi_stoch_rsi_macd_and_atr_are_the_charts_own() {
    let c = candles();
    let out = run_source("rsi", &[14.0], &c);
    assert!(out.own_pane);
    same("rsi", line(&out, "RSI"), &indicators::rsi(&closes(&c), 14), true);

    let out = run_source("stochrsi", &[14.0, 14.0, 3.0, 3.0], &c);
    let s = indicators::stoch_rsi(&closes(&c), 14, 14, 3, 3);
    same("%k", line(&out, "%K"), &s.k, true);
    same("%d", line(&out, "%D"), &s.d, true);

    let out = run_source("macd", &[12.0, 26.0, 9.0], &c);
    let m = indicators::macd(&closes(&c), 12, 26, 9);
    same("macd", line(&out, "MACD"), &m.macd, true);
    same("signal", line(&out, "Signal"), &m.signal, true);
    same("histogram", line(&out, "Histogram"), &m.histogram, true);
    assert_eq!(out.plots[0].kind, PlotKind::Histogram);

    same("atr", line(&run_source("atr", &[14.0], &c), "ATR"), &indicators::atr(&c, 14), true);
}

#[test]
fn the_weeks_vwap_is_the_charts_own_from_its_first_whole_week() {
    let c = candles();
    let out = run_source("vwap", &[1.0], &c);
    let v = compute_study(&parse_studies("vwap:1:1:0:0", 12)[0], &c);
    let vline = |key: &str| v.lines.iter().find(|l| l.key == key).unwrap().values.clone();
    // The chart leaves out a week the bars begin inside of; the formula draws it, from its first bar.
    let from = vline("vwap").iter().position(Option::is_some).unwrap();
    for (title, key) in [("VWAP", "vwap"), ("Value Area High", "upper1"), ("Value Area Low", "lower1")] {
        let want: Series = vline(key)[from..].to_vec();
        same(title, &line(&out, title)[from..], &want, true);
    }
}

#[test]
fn supertrend_is_the_charts_own() {
    let c = candles();
    for (inputs, id) in [(&[10.0, 3.0][..], "supertrend:10:3:5:0"), (&[7.0, 2.5, 0.0, 1.0][..], "supertrend:7:2.5:4:1")] {
        let out = run_source("supertrend", inputs, &c);
        let study = compute_study(&parse_studies(id, 12)[0], &c);
        let want = |key: &str| study.lines.iter().find(|l| l.key == key).unwrap().values.clone();
        same("Up trend", line(&out, "Up trend"), &want("up"), true);
        same("Down trend", line(&out, "Down trend"), &want("down"), true);
        let index = |t: i64| c.iter().position(|k| k.open_time == t).unwrap();
        let turns: Vec<(usize, bool)> = study.markers.iter().map(|m| (index(m.time), m.text == "Buy")).collect();
        let turns: Vec<(usize, bool, Option<f64>)> = study.markers.iter().zip(turns).map(|(m, (i, buy))| (i, buy, m.price)).collect();
        let marked: Vec<(usize, bool, Option<f64>)> = out.labels.iter().map(|l| (l.x as usize, l.text == "Buy", Some(l.y))).collect();
        assert!(turns.len() > 6, "{} turns to compare", turns.len());
        assert_eq!(marked, turns, "{id}");
    }
    let out = run_source("supertrend", &[10.0, 3.0, 4.0, 0.0, 0.0], &c);
    assert!(out.labels.is_empty(), "no labels with the signals off");
}

#[test]
fn fvg_blocks_stand_where_no_close_has_gone_through_them() {
    let c = candles();
    let out = run_source("fvg", &[0.0, 1.0, 6.0, 0.0, 0.0], &c);
    let n = c.len() as f64;
    // Gaps end five bars on; blocks run past the newest bar.
    let blocks: Vec<_> = out.boxes.iter().filter(|b| b.x2 > n).collect();
    let gaps = out.boxes.len() - blocks.len();
    assert!(gaps > 10 && gaps <= 60, "{gaps} gaps");
    assert!(!blocks.is_empty() && blocks.len() <= 12, "{} blocks, six each way at most", blocks.len());
    for b in &blocks {
        let (top, bottom) = (b.y1.max(b.y2), b.y1.min(b.y2));
        let from = b.x1 as usize + 2;
        let rising = b.border == 0x14be_94ff;
        for k in &c[from..] {
            assert!(if rising { k.close >= bottom } else { k.close <= top }, "a close through a block breaks it");
        }
    }
    // One text a block, by its right edge, and one a gap.
    assert_eq!(out.labels.len(), out.boxes.len());
    let off = run_source("fvg", &[0.0, 0.0, 6.0, 0.0, 0.0], &c);
    assert!(off.boxes.iter().all(|b| b.x2 > n), "gaps hidden: blocks alone");
}

#[test]
fn the_swing_map_finds_the_charts_own_swings_and_tags_them_alike() {
    let c = candles();
    let out = run_source("swingmap", &[], &c);
    let study = compute_study(&parse_studies("swingmap:5:5", 12)[0], &c);
    let index = |t: i64| c.iter().position(|k| k.open_time == t).unwrap();
    let want: Vec<(usize, f64, String)> = study
        .markers
        .iter()
        .map(|m| {
            let i = index(m.time);
            (i, if m.above { c[i].high } else { c[i].low }, m.text.split(' ').next().unwrap().to_string())
        })
        .collect();
    let got: Vec<(usize, f64, String)> = out.labels.iter().filter(|l| !l.text.contains("(live)")).map(|l| (l.x as usize, l.y, l.text.lines().next().unwrap().to_string())).collect();
    assert!(want.len() > 50, "{} swings to compare", want.len());
    assert_eq!(got, want);
    // Every leg a line, the two ends of the range, and the swing still forming.
    let legs = out.lines.iter().filter(|l| l.x1 != l.x2).count();
    assert!(legs >= want.len() - 1, "{legs} legs for {} points", want.len());
    let table = out.table.as_ref().unwrap();
    assert_eq!((table.down, table.across), (0, 2));
    let stat = |row: u8| table.cells.iter().find(|cell| cell.col == 1 && cell.row == row).unwrap().text.clone();
    let rise = study.stats.iter().find(|s| s.0 == "Avg rise").unwrap().1.clone();
    assert_eq!(stat(1).trim_end_matches('0').trim_end_matches('.'), rise.trim_end_matches('%').trim_end_matches('0').trim_end_matches('.').to_string() + "%");
    assert_eq!(stat(2), study.stats.iter().find(|s| s.0 == "Avg rise time").unwrap().1);
}

#[test]
fn key_levels_draw_each_open_where_the_chart_does() {
    let c = candles();
    let out = run_source("keylevels", &[], &c);
    let study = compute_study(&parse_studies("keylevels", 12)[0], &c);
    let index = |t: i64| c.iter().position(|k| k.open_time == t).unwrap() as f64;
    let mut want: Vec<(f64, f64, f64)> = study.segments.iter().filter(|s| ["wo", "mo", "yo"].contains(&s.key)).map(|s| (index(s.from), index(s.to), s.price)).collect();
    let monday: Vec<f64> = study.segments.iter().filter(|s| s.key.starts_with("mon")).map(|s| s.price).collect();
    let mut got: Vec<(f64, f64, f64)> = out.lines.iter().filter(|l| l.y1 == l.y2 && !monday.contains(&l.y1)).map(|l| (l.x1, l.x2, l.y1)).collect();
    let order = |a: &(f64, f64, f64), b: &(f64, f64, f64)| a.partial_cmp(b).unwrap();
    want.sort_by(order);
    got.sort_by(order);
    assert!(want.len() > 10, "{} opens to compare", want.len());
    assert_eq!(got, want);
    // This week's Monday, high and low, run a week of bars ahead.
    let mut drawn: Vec<f64> = out.lines.iter().filter(|l| monday.contains(&l.y1)).map(|l| l.y1).collect();
    drawn.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut monday = monday.clone();
    monday.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(drawn, monday);
    assert!(out.labels.iter().any(|l| l.text.starts_with("WO ") && l.plain));
}

#[test]
fn the_ribbon_ema_200_and_volume_are_the_charts_own() {
    let c = candles();
    let engine = tradoor_core::chart::engine_series(&c);
    let out = run_source("ribbon", &[], &c);
    let joined = |a: &str, b: &str| -> Vec<f64> { line(&out, a).iter().zip(line(&out, b)).map(|(x, y)| if x.is_nan() { *y } else { *x }).collect() };
    same("ema 12", &joined("Fast, rising", "Fast, falling"), &engine.ema12, true);
    same("ema 25", &joined("Slow, rising", "Slow, falling"), &engine.ema25, true);
    let marked = |m: usize| out.marks[m].hits.iter().enumerate().filter(|(_, h)| **h).map(|(i, _)| i).collect::<Vec<_>>();
    assert_eq!(marked(0), engine.crosses.iter().filter(|x| x.bull).map(|x| x.index).collect::<Vec<_>>());
    assert_eq!(marked(1), engine.crosses.iter().filter(|x| !x.bull).map(|x| x.index).collect::<Vec<_>>());
    same("ema 200", line(&run_source("ema200", &[], &c), "EMA 200"), &tradoor_core::indicators::ema(&c.iter().map(|k| Some(k.close)).collect::<Vec<_>>(), 200), true);
    let volume: Series = c.iter().map(|k| Some(k.volume)).collect();
    let out = run_source("volume", &[], &c);
    same("volume", line(&out, "Volume"), &volume, true);
    assert!(out.plots[0].colors.as_ref().unwrap().iter().zip(&c).all(|(col, k)| (*col == 0x26a6_9a99) == (k.close >= k.open)), "green where it closed up");
}

#[test]
fn ema_and_sma_cross_draw_the_averages_mark_their_crosses_and_tell_them() {
    use tradoor_core::indicators::{cross_over, cross_under, ema, sma};
    let c = candles();
    let close: Series = c.iter().map(|k| Some(k.close)).collect();
    for (name, (fast, slow), average, titles) in [("emacross", (9, 21), ema as fn(&[Option<f64>], usize) -> Series, ("Fast EMA", "Slow EMA")), ("smacross", (50, 200), sma, ("Fast SMA", "Slow SMA"))] {
        let out = run_source(name, &[], &c);
        let (f, s) = (average(&close, fast), average(&close, slow));
        same(titles.0, line(&out, titles.0), &f, true);
        same(titles.1, line(&out, titles.1), &s, true);
        let at = |hits: &[Option<bool>]| hits.iter().enumerate().filter(|(_, h)| **h == Some(true)).map(|(i, _)| i).collect::<Vec<_>>();
        let marked = |m: usize| out.marks[m].hits.iter().enumerate().filter(|(_, h)| **h).map(|(i, _)| i).collect::<Vec<_>>();
        assert_eq!(marked(0), at(&cross_over(&f, &s)), "{name}: up where the fast one goes above");
        assert_eq!(marked(1), at(&cross_under(&f, &s)), "{name}: down where it goes below");
        assert!(!marked(0).is_empty() && !marked(1).is_empty(), "{name}: the test bars cross both ways");
        // Both crosses are alerts, each with its own mark where it held.
        assert_eq!(out.alerts.len(), 2, "{name}");
        assert_eq!(out.marks[out.alerts[0].mark].hits, out.marks[0].hits, "{name}: the up alert holds where Up is marked");
        let lengths = run_source(name, &[5.0, 30.0], &c);
        same("set lengths", line(&lengths, titles.0), &average(&close, 5), true);
    }
}

#[test]
fn ichimoku_and_anchored_vwap_are_the_charts_own() {
    let c = candles();
    let out = run_source("ichimoku", &[], &c);
    let study = compute_study(&parse_studies("ichimoku", 12)[0], &c);
    let built = |key: &str| study.lines.iter().find(|l| l.key == key).unwrap().values.clone();
    // Moved as the chart moves them: the leading spans ahead by 25 bars, the lagging line back by 25.
    let moved = |title: &str| -> Vec<f64> {
        let p = out.plots.iter().find(|p| p.title == title).unwrap();
        let k = p.offset.unsigned_abs() as usize;
        if p.offset >= 0 { std::iter::repeat_n(f64::NAN, k).chain(p.values.iter().copied()).collect() } else { p.values.iter().copied().skip(k).chain(std::iter::repeat_n(f64::NAN, k)).collect() }
    };
    for (title, key) in [("Conversion", "conversion"), ("Base", "base"), ("Lagging", "lagging"), ("Lead A", "leadA"), ("Lead B", "leadB")] {
        same(title, &moved(title), &built(key), true);
    }
    let out = run_source("avwap", &[], &c);
    let study = compute_study(&parse_studies("avwap", 12)[0], &c);
    for (title, key) in [("Session", "session"), ("Weekly", "weekly"), ("Monthly", "monthly"), ("Yearly", "yearly")] {
        same(title, line(&out, title), &study.lines.iter().find(|l| l.key == key).unwrap().values, true);
    }
}

#[test]
fn moon_phases_and_sessions_fall_where_the_charts_do() {
    let c = candles();
    let out = run_source("moon", &[], &c);
    let study = compute_study(&parse_studies("moon", 12)[0], &c);
    let index = |t: i64| c.iter().position(|k| k.open_time == t).unwrap();
    for (m, full) in [(0, true), (1, false)] {
        let got: Vec<usize> = out.marks[m].hits.iter().enumerate().filter(|(_, h)| **h).map(|(i, _)| i).collect();
        let want: Vec<usize> = study.markers.iter().filter(|x| x.above == full).map(|x| index(x.time)).collect();
        assert!(want.len() >= 3, "{} {} moons", want.len(), if full { "full" } else { "new" });
        assert_eq!(got, want, "{} moons", if full { "full" } else { "new" });
    }
    let out = run_source("sessions", &[], &c);
    let study = compute_study(&parse_studies("sessions", 12)[0], &c);
    let mut want: Vec<(usize, usize, f64, f64)> = study.boxes.iter().map(|b| (index(b.from), index(b.to), b.top, b.bottom)).collect();
    let mut got: Vec<(usize, usize, f64, f64)> = out.boxes.iter().map(|b| (b.x1 as usize, b.x2 as usize, b.y1, b.y2)).collect();
    let order = |a: &(usize, usize, f64, f64), b: &(usize, usize, f64, f64)| a.partial_cmp(b).unwrap();
    want.sort_by(order);
    got.sort_by(order);
    assert!(want.len() > 100, "{} sessions", want.len());
    assert_eq!(got.len(), want.len().min(crate::MAX_BOXES));
    assert_eq!(got, want[want.len() - got.len()..].to_vec(), "the newest of them, the oldest let go past the limit");
}

#[test]
fn a_description_lists_the_settings_and_lines() {
    let d = describe(source("stochrsi")).unwrap();
    assert!(d.own_pane);
    assert_eq!(d.inputs.iter().map(|i| (i.name.as_str(), i.default)).collect::<Vec<_>>(), [("rsiLength", 14.0), ("stochLength", 14.0), ("kSmoothing", 3.0), ("dSmoothing", 3.0)]);
    assert_eq!(d.inputs[0].label, "RSI length");
    assert_eq!(d.plots.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["%K", "%D", "Upper", "Lower"]);
    let bb = describe(source("bb")).unwrap();
    assert_eq!((bb.inputs[1].step, bb.inputs[1].min, bb.inputs[1].max), (0.1, Some(0.1), Some(10.0)));
}

fn check(src: &str) -> Result<Output, Error> {
    let c = candles();
    let k = columns(&c[..300]);
    run(src, &[], &Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] }, 2)
}

fn fails(src: &str, line: u32, says: &str) {
    match check(src) {
        Ok(_) => panic!("ran: {src}"),
        Err(e) => {
            assert_eq!(e.line, line, "{src}: {e}");
            assert!(e.message.contains(says), "{src}: {e}");
        }
    }
}

#[test]
fn mistakes_say_where_and_what() {
    fails("plot(foo, \"x\")", 1, "foo is not known");
    fails("x = 1\nplot(x, \"A\")\nplot(x, \"A\")", 3, "two lines are called");
    fails("x = ema(close)", 1, "ema(value, length)");
    fails("x = ema(close, close)", 1, "a length is a number or a setting");
    fails("x = ema(close, 0)", 1, "a length is from 1");
    fails("if close > open {\n  x = ema(close, 5)\n}", 2, "outside if, for and while");
    fails("if close > open {\n  plot(close, \"C\")\n}", 2, "outside if, for, while and functions");
    fails("close = 1", 1, "is built in");
    fails("input length = 5\nlength = 3", 2, "is a setting");
    fails("plot(close, \"C\", magenta)", 1, "magenta is not known");
    fails("plot(close, \"C\", #12345)", 1, "a colour is written");
    fails("x = (1 + 2", 1, ") was expected");
    fails("x = 1 y = 2", 1, "one statement a line");
    fails("input n = 50 min 60", 1, "between min and max");
    fails("state s = sma(close, 3)", 1, "plain value");
    fails("x = close[-1]\nplot(x, \"X\")", 1, "0 or more");
    fails("ema(close, 5)", 1, "name it");
    fails("x = \"text\" * 2", 1, "texts join with +");
    fails("x = 1\nx = \"text\"", 2, "holds a number");
    fails("fn f(a) {\n  return f(a)\n}\nx = f(1)", 2, "calls itself");
    fails("fn f() {\n  input n = 3\n}", 2, "go at the top level");
    fails("break", 1, "inside for or while");
    fails("xs = list()\ny = xs.get(0)\nplot(y, \"Y\")", 2, "not a place in this list");
}

#[test]
fn every_limit_holds() {
    // Brackets nested past the limit: an error, never a parser out of stack.
    let deep = format!("x = {}1{}", "(".repeat(1_000), ")".repeat(1_000));
    assert!(check(&deep).unwrap_err().message.contains("nested more than"));
    let deep_minus = format!("x = {}1", "-".repeat(1_000));
    assert!(check(&deep_minus).is_err());
    let deep_blocks = format!("{}x = 1{}", "if close > 0 {\n".repeat(200), "\n}".repeat(200));
    assert!(check(&deep_blocks).unwrap_err().message.contains("nested more than"));
    // Too long, too many words.
    assert!(check(&"x = 1\n".repeat(MAX_SOURCE / 6 + 10)).unwrap_err().message.contains("characters at most"));
    // A loop past its rounds, and loops that together ask too much.
    fails("for i = 1 to 50000 {\n  x = i\n}", 1, "10000 times at most");
    fails("i = 0\nwhile true {\n  i = i + 1\n}", 2, "10000 times at most");
    let slow = "total = 0\nfor i = 1 to 1000 {\n  for j = 1 to 1000 {\n    total = total + j\n  }\n}\nplot(total, \"T\")";
    let e = check(slow).unwrap_err();
    assert!(e.message.contains("takes too long") && e.message.contains("this loop") && e.message.contains("on bar 10 of 300"), "{}", e.message);
    assert_eq!(e.line, 3, "the inner loop named");
    fails("x = close[6000]\nplot(x, \"X\")", 1, "5000 bars at most");
    let many = (0..=MAX_PLOTS).map(|i| format!("plot(close, \"P{i}\")")).collect::<Vec<_>>().join("\n");
    assert!(check(&many).unwrap_err().message.contains(&format!("{MAX_PLOTS} lines at most")));
    let most = (0..MAX_PLOTS).map(|i| format!("plot(close, \"P{i}\")")).collect::<Vec<_>>().join("\n");
    assert_eq!(check(&most).unwrap().plots.len(), MAX_PLOTS);
    let settings = |n: usize| (0..n).map(|i| format!("input s{i} = {i} \"S{i}\"")).collect::<Vec<_>>().join("\n") + "\nplot(close, \"C\")";
    assert_eq!(describe(&settings(MAX_INPUTS)).unwrap().inputs.len(), MAX_INPUTS);
    assert!(describe(&settings(MAX_INPUTS + 1)).unwrap_err().message.contains(&format!("{MAX_INPUTS} settings at most")));
    // A list past its size lets its oldest go; shapes past theirs too.
    let out = check("state xs = list()\nxs.push(bar)\nplot(xs.size(), \"N\")\nplot(xs.first(), \"F\")").unwrap();
    assert_eq!(line(&out, "N")[299], 300.0);
    let out = check("l = label(bar, close, \"x\")").unwrap();
    assert_eq!(out.labels.len(), 300);
    let lines = check("l = line(bar, close, bar + 1, close)").unwrap();
    assert_eq!(lines.lines.len(), 300);
    // Functions written out at every call: a script that grows too large is refused, not run.
    let grow = format!("fn a(x) {{\n  return x + 1\n}}\n{}", (0..12).map(|i| format!("fn f{i}(x) {{\n  return {}\n}}", if i == 0 { "a(x) + a(x) + a(x) + a(x)".to_string() } else { format!("f{}(x) + f{}(x) + f{}(x) + f{}(x)", i - 1, i - 1, i - 1, i - 1) })).collect::<Vec<_>>().join("\n"));
    let refused = check(&format!("{grow}\nplot(f11(close), \"G\")")).unwrap_err().message;
    assert!(refused.contains("grows too large") || refused.contains("variables at most"), "{refused}");
}

#[test]
fn no_value_stays_no_value_and_division_by_zero_gives_none() {
    let out = check("a = close[1]\nb = max(a, 0)\nc = close / 0\nd = nz(a, -1)\nplot(b, \"B\")\nplot(c, \"C\")\nplot(d, \"D\")").unwrap();
    assert!(line(&out, "B")[0].is_nan(), "max(na, 0) is not 0");
    assert!(line(&out, "C").iter().all(|v| v.is_nan()));
    assert_eq!(line(&out, "D")[0], -1.0);
    assert!(line(&out, "B")[1] > 0.0);
}

#[test]
fn no_script_runs_the_checker_out_of_stack_memory_or_time() {
    // On a thread with room for a debug build's frames, many times a release build's.
    std::thread::Builder::new().stack_size(256 << 20).spawn(hostile_scripts_are_stopped).unwrap().join().unwrap();
}

fn hostile_scripts_are_stopped() {
    // A chain as long as the text allows is refused as it is read, before its tree is deep.
    let chain = format!("t = {}\nplot(close, \"C\")", vec!["\"ab\""; 5000].join(" + "));
    fails(&chain, 1, "more than 100 deep");
    // Functions that nest each other's results: refused at the limit.
    let nest = |n: usize| {
        let mut src = String::from("fn g0(x) {\n  return x + 1\n}\n");
        for i in 1..n {
            src += &format!("fn g{i}(x) {{\n  return {}g{}(x){}\n}}\n", "(".repeat(30), i - 1, " + 1)".repeat(30));
        }
        src + &format!("plot(g{}(close), \"G\")", n - 1)
    };
    assert!(check(&nest(64)).unwrap_err().message.contains("nests more than 200 deep"));
    assert_eq!(check(&nest(6)).map(|o| o.plots.len()), Ok(1));
    // As many long windows as a script can write: refused for what they would keep.
    let body = (0..40).map(|i| format!("median(x + {i}, 5000)")).collect::<Vec<_>>().join(" + ");
    let calls = (0..40).map(|j| format!("w(close + {j})")).collect::<Vec<_>>().join(" + ");
    fails(&format!("fn w(x) {{\n  return {body}\n}}\na = {calls}\nplot(a, \"A\")"), 2, "keeps more past values");
    // A list pushed while full lets its oldest go at no cost; a text grown costs what it copies,
    // so a loop of them stops at the step limit.
    assert_eq!(check("state xs = list()\nfor i = 0 to 9999 {\n  xs.push(i)\n}\nplot(xs.size(), \"N\")").map(|o| o.plots[0].values[5]), Ok(5000.0));
    assert!(check("state t = \"\"\nfor i = 0 to 9999 {\n  t = t + \"abcdefghij\"\n}\nplot(close, \"C\")").unwrap_err().message.contains("too long"));
    // x[1] keeps one bar, not five thousand: many of them fit.
    let ones = (0..400).map(|i| format!("v{i} = close + {i}\nw{i} = v{i}[1]")).collect::<Vec<_>>().join("\n") + "\nplot(w1, \"W\")";
    assert!(check(&ones).is_ok());
}

#[test]
fn a_variable_may_share_a_functions_name_but_not_a_bar_values() {
    // As scripts written before rising(…), label(…) and the rest were added do.
    let out = check("rising = close > close[1] and close[1] > close[2]\nsum = 0\nlabel = 2\nfor i = 0 to 2 {\n  sum = sum + close[i]\n}\nplot(rising, \"R\")\nplot(sum, \"S\")\nplot(rising(close, 2), \"F\")\nplot(label, \"L\")").unwrap();
    let c = candles();
    assert_eq!(line(&out, "R")[2], f64::from(u8::from(c[2].close > c[1].close && c[1].close > c[0].close)));
    assert!((line(&out, "S")[5] - (c[5].close + c[4].close + c[3].close)).abs() < 1e-9);
    assert_eq!(line(&out, "F")[2], line(&out, "R")[2]);
    assert_eq!(line(&out, "L")[0], 2.0);
    assert!(check("input change = 3\nfn f(label) {\n  return label * change\n}\ntable = f(2)\nplot(table, \"T\")").is_ok());
    fails("fn rising(x) {\n  return x\n}", 1, "is taken");
    fails("hour = 1", 1, "is built in");
    fails("input blue = 1", 1, "is taken");
}

#[test]
fn state_carries_from_bar_to_bar_and_a_loop_reads_back() {
    let out = check("state count = 0\ncount = count + 1\ntotal = 0\nfor i = 0 to 2 {\n  total = total + close[i]\n}\nplot(count, \"N\")\nplot(total, \"T\")").unwrap();
    assert_eq!(&line(&out, "N")[..3], &[1.0, 2.0, 3.0]);
    let c = candles();
    assert!(line(&out, "T")[1].is_nan(), "two bars back is before the first");
    assert!((line(&out, "T")[5] - (c[5].close + c[4].close + c[3].close)).abs() < 1e-9);
}

#[test]
fn a_function_that_remembers_hears_every_bar_even_on_the_side_not_taken() {
    // ema() sits in the branch not taken on odd bars, and still counts them.
    let out = check("e = bar % 2 == 0 ? ema(close, 10) : 0\nplot(e, \"E\")").unwrap();
    let want = indicators::ema(&closes(&candles()[..300]), 10);
    assert_eq!(line(&out, "E")[20], want[20].unwrap());
}

fn run_with_buyers(src: &str, inputs: &[f64], c: &[Candle]) -> Output {
    let k = columns(c);
    let buy: Vec<f64> = c.iter().map(|c| c.taker_buy.unwrap_or(-1.0)).collect();
    run(src, inputs, &Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &buy, others: &[] }, 2).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn delta_and_cvd_read_the_buyers_and_match_the_cvd_study() {
    // Every third bar with no buyers reported, as a market that leaves some out: those are estimated.
    let c: Vec<Candle> = candles().into_iter().enumerate().map(|(i, c)| Candle { taker_buy: (i % 3 != 0).then_some(c.volume * (0.3 + (i % 5) as f64 * 0.1)), ..c }).collect();
    for (reset, choice) in [(0, 0.0), (1, 1.0), (2, 2.0), (3, 3.0), (4, 4.0), (5, 5.0)] {
        let out = run_with_buyers(source("cvd"), &[choice], &c);
        let study = compute_study(&parse_studies(&format!("cvd:{reset}"), 12)[0], &c);
        let want = &study.lines.iter().find(|l| l.key == "cvd").unwrap().values;
        same(&format!("cvd reset {reset}"), line(&out, "CVD"), want, false);
    }
    let smoothed = run_with_buyers(source("cvd"), &[0.0, 1.0, 9.0], &c);
    let study = compute_study(&parse_studies("cvd:0:0:9", 12)[0], &c);
    same("cvd ema", line(&smoothed, "EMA"), &study.lines.iter().find(|l| l.key == "ema").unwrap().values, false);
    assert!(line(&run_with_buyers(source("cvd"), &[], &c), "EMA").iter().all(|v| v.is_nan()), "no average unless asked");

    let out = run_with_buyers(source("volumedelta"), &[], &c);
    let study = compute_study(&parse_studies("volumedelta", 12)[0], &c);
    same("volume delta", line(&out, "Delta"), &study.lines[0].values, false);

    // With no buyers column at all, every bar is estimated, as the study does without them.
    let bare: Vec<Candle> = c.iter().map(|c| Candle { taker_buy: None, ..*c }).collect();
    let out = run_source("cvd", &[], &bare);
    let study = compute_study(&parse_studies("cvd", 12)[0], &bare);
    same("cvd estimated", line(&out, "CVD"), &study.lines.iter().find(|l| l.key == "cvd").unwrap().values, false);
}

#[test]
fn cvd_starts_again_where_its_condition_holds_and_delta_is_still_a_name() {
    let t0 = 1_700_000_000_000.0;
    let time: Vec<f64> = (0..4).map(|i| t0 + f64::from(i) * 3_600_000.0).collect();
    let (open, high, low, close, volume) = (vec![100.0; 4], vec![110.0; 4], vec![90.0; 4], vec![100.0; 4], vec![10.0; 4]);
    let buy = [7.0, 2.0, 8.0, -1.0];
    let bars = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &buy, others: &[] };
    let src = "pane own\ndelta = 1\nplot(delta(), \"D\")\nplot(cvd(), \"All\")\nplot(cvd(bar == 2), \"Again\")\nplot(delta, \"Name\")";
    let out = run(src, &[], &bars, 2).unwrap();
    assert_eq!(line(&out, "D"), [4.0, -6.0, 6.0, 0.0], "the last bar's close is mid-range: no buyers reported, none estimated");
    assert_eq!(line(&out, "All"), [4.0, -2.0, 4.0, 4.0]);
    assert_eq!(line(&out, "Again"), [4.0, -2.0, 6.0, 6.0]);
    assert_eq!(line(&out, "Name"), [1.0; 4], "a variable may still be called delta");
    fails("if close > 0 {\n  x = cvd()\n}", 2, "outside if");
}

/// Four hourly bars, and a second market's at the same times.
fn two_markets() -> (Vec<f64>, [Vec<f64>; 5], [Vec<f64>; 6]) {
    let t0 = 1_700_000_000_000.0;
    let time: Vec<f64> = (0..4).map(|i| t0 + f64::from(i) * 3_600_000.0).collect();
    let own = [vec![100.0; 4], vec![110.0; 4], vec![90.0; 4], vec![100.0; 4], vec![10.0; 4]];
    // Its buyers reported on three bars; the last bar it has none at all.
    let theirs = [vec![50.0, 50.0, 50.0, f64::NAN], vec![60.0, 60.0, 60.0, f64::NAN], vec![40.0, 40.0, 40.0, f64::NAN], vec![50.0, 55.0, 45.0, f64::NAN], vec![2.0, 4.0, 6.0, f64::NAN], vec![2.0, -1.0, 1.0, f64::NAN]];
    (time, own, theirs)
}

#[test]
fn another_market_is_asked_for_then_read_at_the_charts_bars() {
    let (time, [open, high, low, close, volume], t) = two_markets();
    let src = "pane own\nplot(cvd(\"bybit-perp\"), \"C\")\nplot(cvd(\"bybit-perp\", bar == 2), \"Again\")\nplot(delta(\"bybit-perp\"), \"D\")\nplot(close(\"okx-spot:\" + \"ETH\"), \"P\")\nplot(volume(\"\"), \"None\")\nplot(close, \"Own\")";
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let first = run(src, &[], &bare, 2).unwrap();
    assert_eq!(first.wanted, ["bybit-perp", "okx-spot:ETH"], "asked for once each, in order; an empty name is no market");
    assert!(line(&first, "C").iter().all(|v| *v == 0.0) && line(&first, "D").iter().all(|v| v.is_nan()));
    assert_eq!(line(&first, "Own"), [100.0; 4], "the chart's own bars as ever");

    let bybit = Other { market: "bybit-perp", open: &t[0], high: &t[1], low: &t[2], close: &t[3], volume: &t[4], buy: &t[5] };
    let unlisted = Other { market: "okx-spot:ETH", open: &[], high: &[], low: &[], close: &[], volume: &[], buy: &[] };
    let given = [bybit, unlisted];
    let bars = Bars { others: &given, ..bare };
    let out = run(src, &[], &bars, 2).unwrap();
    assert!(out.wanted.is_empty());
    assert_eq!(out.read, ["bybit-perp", "okx-spot:ETH"]);
    // 2*2-2; unreported, so estimated: closed three quarters up its range, half its 4 net bought; 2*1-6; no bar.
    let d = line(&out, "D");
    assert_eq!(&d[..3], [2.0, 2.0, -4.0]);
    assert!(d[3].is_nan());
    assert_eq!(line(&out, "C"), [2.0, 4.0, 0.0, 0.0], "a bar it lacks adds nothing");
    assert_eq!(line(&out, "Again"), [2.0, 4.0, -4.0, -4.0]);
    assert!(line(&out, "P").iter().all(|v| v.is_nan()), "a market not listed reads as na");

    let many: String = (0..=crate::MAX_MARKETS).map(|k| format!("x{k} = close(\"binance-perp:C{k}USDT\")\n")).collect();
    let err = run(&many, &[], &bare, 2).unwrap_err();
    assert!(err.message.contains("other markets at most"), "{}", err.message);
}

#[test]
fn cvd_aggregated_asks_for_each_ticked_exchange_and_adds_them_up() {
    let (time, [open, high, low, close, volume], t) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let src = source("cvdaggregated");
    let out = run(src, &[], &bare, 2).unwrap();
    assert_eq!(out.wanted, ["binance-perp", "bybit-perp", "okx-perp", "bitget-perp", "hyperliquid-perp"], "Coinbase lists no perpetual, so none is asked for");
    // Both kinds, ETH, Kraken on, Binance off.
    let out = run(src, &[2.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0], &bare, 2).unwrap();
    assert_eq!(&out.wanted[..3], ["bybit-perp:ETH", "bybit-spot:ETH", "okx-perp:ETH"]);
    assert!(out.wanted.contains(&"kraken-spot:ETH".to_string()) && !out.wanted.iter().any(|w| w.starts_with("binance")));

    let named: Vec<String> = run(src, &[], &bare, 2).unwrap().wanted;
    let given: Vec<Other> = named.iter().map(|m| if m == "bybit-perp" { Other { market: m, open: &t[0], high: &t[1], low: &t[2], close: &t[3], volume: &t[4], buy: &t[5] } } else { Other { market: m, open: &[], high: &[], low: &[], close: &[], volume: &[], buy: &[] } }).collect();
    let bars = Bars { others: &given, ..bare };
    let out = run(src, &[], &bars, 2).unwrap();
    assert!(out.wanted.is_empty());
    assert_eq!(line(&out, "Bybit"), [2.0, 4.0, 0.0, 0.0]);
    assert!(line(&out, "Binance").iter().all(|v| v.is_nan()), "an exchange with no bars draws nothing");
    assert!(line(&out, "Total").iter().all(|v| v.is_nan()), "each exchange alone by default");
    // Counted in dollars, the total shown too, starting again each UTC day: the third bar opens one.
    let out = run(src, &[0.0, 0.0, 1.0, 2.0, 1.0], &bars, 2).unwrap();
    assert_eq!(line(&out, "Bybit"), [100.0, 210.0, -180.0, -180.0], "each bar's delta at its own close: 2*50, 2*55, then -4*45 afresh");
    assert_eq!(line(&out, "Total"), line(&out, "Bybit"));
}

#[test]
fn cvd_aggregated_reads_thirty_nine_markets_over_a_long_chart_within_its_steps() {
    // Every exchange ticked, perpetuals and spot, in dollars, a total and a daily reset: the most it does.
    let n = 30_000;
    let time: Vec<f64> = (0..n).map(|i| 1_700_000_000_000.0 + i as f64 * 60_000.0).collect();
    let wave: Vec<f64> = (0..n).map(|i| 100.0 + (i as f64 / 50.0).sin()).collect();
    let (high, low): (Vec<f64>, Vec<f64>) = (wave.iter().map(|v| v + 1.0).collect(), wave.iter().map(|v| v - 1.0).collect());
    let volume = vec![10.0; n];
    let buy: Vec<f64> = (0..n).map(|i| if i % 2 == 0 { 6.0 } else { -1.0 }).collect();
    let bare = Bars { time: &time, open: &wave, high: &high, low: &low, close: &wave, volume: &volume, buy: &[], others: &[] };
    let mut inputs = vec![2.0, 0.0, 1.0, 2.0, 1.0];
    inputs.extend([1.0; 25]);
    let src = source("cvdaggregated");
    let named = run(src, &inputs, &bare, 2).unwrap().wanted;
    assert_eq!(named.len(), 39, "each exchange's own kinds, Binance's spot pricing the won");
    let given: Vec<Other> = named.iter().map(|m| Other { market: m, open: &wave, high: &high, low: &low, close: &wave, volume: &volume, buy: &buy }).collect();
    let out = run(src, &inputs, &Bars { others: &given, ..bare }, 2).unwrap_or_else(|e| panic!("{e}"));
    assert!(out.wanted.is_empty() && out.read.len() == 39);
    let total = line(&out, "Total");
    assert!(total.iter().all(|v| v.is_finite()), "every exchange has every bar");
    let each = line(&out, "Binance")[n - 1];
    assert!((total[n - 1] - each * 39.0 / 2.0).abs() < 1e-6 * each.abs(), "thirty-nine markets alike, Binance two of them");
}

#[test]
fn fixed_texts_are_joined_and_compared_once() {
    let out = check("input c = \"ETH\" from \"Chart\", \"ETH\" \"Coin\"\nm = \"okx-spot\" + (c == \"Chart\" ? \"\" : \":\" + c)\nplot(m == \"okx-spot:ETH\" ? 1 : 0, \"Same\")\nplot(\"a\" + \"b\" != \"ab\" ? 1 : 0, \"Differs\")\nplot(str(close) + \"x\" == \"x\" ? 1 : 0, \"Moving\")").unwrap();
    assert!(line(&out, "Same").iter().all(|v| *v == 1.0));
    assert!(line(&out, "Differs").iter().all(|v| *v == 0.0));
    assert!(line(&out, "Moving").iter().all(|v| *v == 0.0), "a text over the bars still worked out on each");
}

#[test]
fn cum_starts_again_where_its_condition_holds_and_waits_for_a_value() {
    let out = check("x = bar < 2 ? na : 1\nplot(cum(x), \"All\")\nplot(cum(x, bar == 5), \"Since\")").unwrap();
    assert_eq!(&line(&out, "All")[..7], [0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0], "cum(x) as ever: na counts as nothing");
    let since = line(&out, "Since");
    assert!(since[0].is_nan() && since[1].is_nan(), "na until x has a value");
    assert_eq!(&since[2..7], [1.0, 2.0, 3.0, 1.0, 2.0]);
}

#[test]
fn a_script_can_ask_to_stand_behind_the_candles() {
    let src = "behind()\nplot(close, \"C\")";
    assert!(check(src).unwrap().behind && describe(src).unwrap().behind);
    assert!(!check("plot(close, \"C\")").unwrap().behind);
    // The word is new: a script that has a value of that name goes on as it was.
    assert!(!check("behind = close < open\nplot(behind ? close : na, \"C\")").unwrap().behind);
    fails("behind(1)\nplot(close, \"C\")", 1, "behind");
    fails("if close > open {\n  behind()\n}\nplot(close, \"C\")", 2, "top level");
}

#[test]
fn a_shape_can_stand_behind_the_candles_alone_or_over_them_alone() {
    let out = check("up = close > open\nif bar == 5 {\n  box(1, 2, 3, 1, behind = true)\n  box(1, 2, 3, 1)\n  line(1, 1, 2, 2, behind = up)\n  label(1, 1, \"A\", behind = false)\n  drawing(\"rect\", 1, 2, 3, 1, behind = true)\n  line(1, 1, 2, 2, red, 2, dashed, right, false, true)\n}").unwrap();
    assert_eq!(out.boxes.iter().map(|b| b.behind).collect::<Vec<_>>(), [Some(true), None], "the one asked, not the other");
    let c = &candles()[5];
    assert_eq!(out.lines[0].behind, Some(c.close > c.open), "worked out as the shape is made");
    assert_eq!((out.lines[1].behind, out.lines[1].width, out.lines[1].style, out.lines[1].extend), (Some(true), 2.0, 1, 2), "in its place, unnamed");
    assert_eq!((out.labels[0].behind, out.labels[0].plain), (Some(false), false));
    assert_eq!(out.drawings[0].behind, Some(true));
    assert!(!out.behind, "the script itself is over them");
    fails("plot(close, \"C\", behind = true)", 1, "behind");
}

#[test]
fn lines_labels_and_boxes_are_changed_and_read_as_they_were_made() {
    let out = check("if bar == 5 {\n  l = line(1, 2, 3, 4)\n  set_xy2(l, 7, 8)\n  set_x1(l, get_x2(l) - 1)\n  set_width(l, 3)\n  n = label(1, 2, \"A\", red)\n  set_x2(n, 50)\n  set_xy(n, 4, 5)\n  set_text(n, get_text(n) + str(get_y2(n)))\n  b = box(1, 4, 3, 2)\n  set_y2(b, get_y2(l))\n  set_textcolor(b, red)\n  gone = box(1, 4, 3, 2)\n  delete(gone)\n}").unwrap();
    let (l, n, b) = (&out.lines[0], &out.labels[0], &out.boxes[0]);
    assert_eq!((l.x1, l.y1, l.x2, l.y2, l.width), (6.0, 2.0, 7.0, 8.0, 3.0));
    assert_eq!((n.x, n.y, n.text.as_str()), (4.0, 5.0, "A5"), "a label has the one point");
    assert_eq!((b.y1, b.y2, b.border, out.boxes.len()), (4.0, 8.0, n.color, 1));
}

#[test]
fn an_overlay_lies_along_the_candles_foot_or_a_setting_sends_it_to_its_own_pane() {
    let src = "input place = \"Under\" from \"Under\", \"Own pane\" \"Place\"\noverlay(place == \"Own pane\" ? na : 30, 5)\nplot(close, \"C\")";
    let under = check(src).unwrap();
    assert_eq!((under.overlay, under.own_pane), (Some((30.0, 5.0)), true));
    let own = run_with_buyers(src, &[1.0], &candles()[..50]);
    assert_eq!((own.overlay, own.own_pane), (None, false), "na: as the script's pane says");
    assert_eq!(check("overlay(25)\nplot(close, \"C\")").unwrap().overlay, Some((25.0, 5.0)), "a gap of 5 unless given");
    fails("overlay(90, 5)\nplot(close, \"C\")", 1, "10 to 80");
    fails("overlay(30, 5)\noverlay(30, 5)\nplot(close, \"C\")", 2, "once a script");
    assert_eq!(run_with_buyers(source("cvdaggregated"), &[], &candles()[..50]).overlay, Some((30.0, 5.0)), "CVD Aggregated starts under the candles");
}

#[test]
fn a_title_names_the_script_in_the_legend_from_its_settings() {
    let c = &candles()[..50];
    assert_eq!(run_with_buyers(source("cvdaggregated"), &[], c).title.as_deref(), Some("CVD Aggregated · Perp · Coin"));
    assert_eq!(run_with_buyers(source("cvdaggregated"), &[1.0, 2.0, 1.0], c).title.as_deref(), Some("CVD Aggregated · Spot · ETH · USD"));
    assert_eq!(run_with_buyers(source("cvdaggregated"), &[2.0], c).title.as_deref(), Some("CVD Aggregated · Both · Coin"));
    assert_eq!(check("plot(close, \"C\")").unwrap().title, None, "a script without one keeps its name");
    fails("title(\"A\")\ntitle(\"B\")\nplot(close, \"C\")", 2, "once a script");
}

#[test]
fn a_title_is_the_last_bar_s_whatever_it_reads() {
    let c = candles();
    // Worked out on the last bar alone, or on each where it adds up, remembers or keeps what came before: never another text.
    for (title, drawn) in [
        ("str(close, 2)", "close"),
        ("str(close[3], 2)", "close[3]"),
        ("str(ema(close, 20), 4)", "ema(close, 20)"),
        ("str(cum(volume), 2)", "cum(volume)"),
        ("str(x[5], 2)", "x[5]"),
        ("str(twice(close), 2)", "twice(close)"),
        ("str(ups(close), 0)", "ups(close)"),
        ("str(bar, 0)", "bar"),
    ] {
        let source = format!("fn twice(v) {{\n  w = v * 2\n  return w\n}}\nfn ups(v) {{\n  state n = 0\n  if v > v[1] {{\n    n = n + 1\n  }}\n  return n\n}}\nx = close * 3\ntitle(\"T \" + {title})\nplot({drawn}, \"L\")");
        let out = run_with_buyers(&source, &[], &c);
        let want = line(&out, "L").last().copied().unwrap();
        let said: f64 = out.title.as_deref().and_then(|t| t.strip_prefix("T ")).unwrap().parse().unwrap();
        assert!((said - want).abs() < 0.01, "{title}: {said}, its line {want}");
    }
    // One that changes what the script keeps does so on every bar, as it always did.
    let out = run_with_buyers("state l = list()\nl.push(bar)\nl.push(bar)\ntitle(\"T \" + str(l.shift(), 0))\nplot(l.size(), \"L\")", &[], &c[..40]);
    assert_eq!((out.title.as_deref(), line(&out, "L")[39]), (Some("T 19"), 40.0));
}

#[test]
fn obv_adds_the_volume_of_a_bar_that_closes_up_and_takes_away_one_that_closes_down() {
    let c = &candles()[..400];
    // By hand: the first bar has none before it, a close the same as the last adds nothing.
    let mut total = 0.0;
    let want: Vec<f64> = c
        .iter()
        .enumerate()
        .map(|(i, k)| {
            if i > 0 {
                let prev = c[i - 1].close;
                total += if k.close > prev { k.volume } else if k.close < prev { -k.volume } else { 0.0 };
            }
            total
        })
        .collect();
    let out = run_with_buyers(source("obv"), &[], c);
    let got = line(&out, "OBV");
    assert!(got.iter().zip(&want).all(|(g, w)| (g - w).abs() < 1e-6 * w.abs().max(1.0)), "the running total, bar by bar");
    assert!(line(&out, "Average").iter().all(|v| v.is_nan()), "no average unless asked");
    assert_eq!(out.title.as_deref(), Some("OBV"));

    let ema = run_with_buyers(source("obv"), &[2.0, 10.0], c);
    let study = indicators::ema(&got.iter().map(|v| Some(*v)).collect::<Vec<_>>(), 10);
    assert!((line(&ema, "Average")[399] - study[399].unwrap()).abs() < 1e-6 * study[399].unwrap().abs().max(1.0), "an EMA of it");
    assert_eq!(ema.title.as_deref(), Some("OBV · EMA 10"));

    let usd = run_with_buyers(source("obv"), &[1.0, 20.0, 1.0], c);
    let up = (1..400).find(|i| c[*i].close > c[i - 1].close).unwrap();
    let step = line(&usd, "OBV")[up] - line(&usd, "OBV")[up - 1];
    assert!((step - c[up].volume * c[up].close).abs() < 1e-6 * step.abs(), "in dollars, each bar's volume at its close");
    assert_eq!(usd.title.as_deref(), Some("OBV · SMA 20 · USD"));
}

#[test]
fn candles_and_ohlc_bars_draw_four_values_a_bar_in_the_colours_given() {
    let c = candles();
    let out = check("pane own\nup = close >= open\ncandles(open - 100, high - 100, low - 100, bar % 2 == 0 ? na : close - 100, \"Shifted\", up ? green : red, wickcolor = gray, bordercolor = up ? na : black)").unwrap();
    let k = out.candles.unwrap();
    assert!(!k.ohlc);
    assert_eq!(k.title, "Shifted");
    assert_eq!(k.bars[1], [c[1].open - 100.0, c[1].high - 100.0, c[1].low - 100.0, c[1].close - 100.0]);
    assert!(k.bars[0][3].is_nan());
    let [colors, wicks, borders] = k.paint.map(Option::unwrap);
    let up = c[1].close >= c[1].open;
    assert_ne!(colors[1], 0);
    assert_eq!(wicks[1], wicks[2]);
    assert_eq!(borders[1] == 0, up);
    // Not coloured: the chart's up and down, and no wick or border of their own.
    let bare = check("ohlc(open, high, low, close)").unwrap().candles.unwrap();
    assert!(bare.ohlc && bare.paint.iter().all(Option::is_none));
    assert_eq!(bare.title, "Bars");
    assert!(check("ohlc(open, high, low, close, \"B\", blue, wickcolor = red)").is_err());
    fails("candles(open, high, low, close)\nohlc(open, high, low, close)", 2, "once a script");
    fails("candles(open, high, low)", 1, "candles(open, high, low, close");
    fails("if close > open {\n  candles(open, high, low, close)\n}", 2, "outside if");
}

#[test]
fn flow_marks_mark_the_bars_whose_dollars_ran_past_the_size_larger_as_they_double() {
    // Each bar's buyers a share of its volume: delta = volume × (2 × share − 1).
    let c: Vec<Candle> = candles().into_iter().enumerate().map(|(i, c)| Candle { taker_buy: Some(c.volume * [0.5, 0.9, 0.1, 0.99][i % 4]), ..c }).collect();
    let usd: Vec<f64> = c.iter().map(|c| (2.0 * c.taker_buy.unwrap() - c.volume) * c.close).collect();
    let size = usd.iter().map(|u| u.abs()).filter(|u| *u > 0.0).fold(f64::INFINITY, f64::min) * 1.5;
    // Size, grow off: as the minute it would be, whatever the bar.
    let out = run_with_buyers(source("flowmarks"), &[size, 0.0], &c);
    // Not the built-in's name, which the list of indicators has beside it.
    assert!(out.title.as_deref().unwrap().starts_with("Net Taker Flow per Candle · "), "{:?}", out.title);
    let shown = |title: &str| line(&out, title).iter().filter(|v| v.is_finite()).count();
    let count = |lo: f64, hi: f64, up: bool| usd.iter().filter(|u| (**u > 0.0) == up && u.abs() / size >= lo && u.abs() / size < hi).count();
    assert_eq!(shown("Bought"), count(1.0, 2.0, true));
    assert_eq!(shown("Sold 2x") + shown("Sold 4x") + shown("Sold 8x"), count(2.0, f64::INFINITY, false));
    assert!(shown("Bought") + shown("Bought 2x") + shown("Bought 4x") + shown("Bought 8x") > 0 && shown("Sold") + shown("Sold 2x") + shown("Sold 4x") + shown("Sold 8x") > 0);
    assert!(line(&out, "Bought").iter().zip(&usd).all(|(v, u)| v.is_nan() || *u > 0.0), "a bought mark only where buyers took more");
    // A bar that ran neither way is never marked.
    assert!((0..c.len()).filter(|i| i % 4 == 0).all(|i| out.plots.iter().all(|p| p.values[i].is_nan())));
    // Sold off: no red at all.
    let quiet = run_with_buyers(source("flowmarks"), &[size, 0.0, 1.0, 0.0], &c);
    assert!(["Sold", "Sold 2x", "Sold 4x", "Sold 8x"].iter().all(|t| line(&quiet, t).iter().all(|v| v.is_nan())));
    // Each with its size beside it, the newest 500 of them: bought above, sold below. Off, none.
    let marked: Vec<usize> = (0..c.len()).filter(|i| usd[*i].abs() / size >= 1.0).collect();
    assert_eq!(out.labels.iter().map(|l| l.x as usize).collect::<Vec<_>>(), marked[marked.len().saturating_sub(500)..]);
    assert!(out.labels.iter().all(|l| (l.place == 0) == (usd[l.x as usize] > 0.0)));
    assert!(run_with_buyers(source("flowmarks"), &[size, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 50.0, 0.0], &c).labels.is_empty());
    // In coins, by a size of coins.
    let delta: Vec<f64> = c.iter().map(|c| 2.0 * c.taker_buy.unwrap() - c.volume).collect();
    let least = delta.iter().map(|d| d.abs()).filter(|d| *d > 0.0).fold(f64::INFINITY, f64::min) * 1.5;
    let coins = run_with_buyers(source("flowmarks"), &[size, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, least, 1.0], &c);
    let up = ["Bought", "Bought 2x", "Bought 4x", "Bought 8x"].iter().map(|t| line(&coins, t).iter().filter(|v| v.is_finite()).count()).sum::<usize>();
    assert_eq!(up, delta.iter().filter(|d| **d >= least).count());
}

#[test]
fn a_flow_mark_s_size_is_written_short() {
    // One bar all bought, counted in coins from the smallest there is: the figure it is given.
    for (coins, want) in [(2_410_000.0, "2.4M"), (999_600.0, "1.0M"), (516_300.0, "516K"), (12_400_000_000.0, "12.4B"), (48.25, "48.3"), (482.4, "482"), (0.0525, "0.053")] {
        let c = vec![Candle { open_time: 0, open: 1.0, high: 1.0, low: 1.0, close: 1.0, volume: coins, taker_buy: Some(coins), ..candles()[0] }];
        let out = run_with_buyers(source("flowmarks"), &[5e6, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.001], &c);
        assert_eq!(out.labels.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), [want]);
    }
}

#[test]
fn an_alert_draws_a_mark_where_it_holds_and_its_text_on_the_newest_bar() {
    let src = "up = close > open\nalert(up and not up[1], \"Up at \" + str(close))\nalert(close < 0, \"Never\")";
    let out = check(src).unwrap();
    assert_eq!((out.marks.len(), out.marks[0].text.as_str(), out.marks[0].above), (2, "", true));
    assert_eq!(out.alerts.iter().map(|a| a.mark).collect::<Vec<_>>(), [0, 1]);
    let hits = &out.marks[0].hits;
    assert!(hits.iter().any(|h| *h) && !out.marks[1].hits.iter().any(|h| *h));
    assert_eq!(out.alerts[0].text.is_some(), hits[299], "told on the newest bar alone");
    assert_eq!(out.alerts[1].text, None);
    let d = describe(src).unwrap();
    assert_eq!((d.alerts, d.marks.len()), (2, 2));

    let every = check("alert(close > 0, str(bar))").unwrap();
    assert_eq!(every.alerts[0].text.as_deref(), Some("299"));
    fails("if close > open {\n  alert(true, \"x\")\n}", 2, "outside if");
    fails("alert()", 1, "alert(condition");
    let many = (0..=MAX_ALERTS).map(|i| format!("alert(close > {i}, \"A\")")).collect::<Vec<_>>().join("\n");
    fails(&many, MAX_ALERTS as u32 + 1, "alerts at most");
}

#[test]
fn an_alert_run_ends_at_its_own_step_limit_and_reads_its_market_alone() {
    let c = candles();
    let k = columns(&c[..300]);
    let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
    let heavy = "s = 0\nfor i = 0 to 999 {\n  s = s + i\n}\nalert(s > 0, \"x\")";
    assert!(run(heavy, &[], &bars, 2).is_ok(), "the chart's limit is far above");
    assert!(run_alerts(heavy, &[], &bars, 2, 100_000).unwrap_err().message.contains("too long"));
    assert!(run_alerts("alert(close > 0)", &[], &bars, 2, ALERT_STEPS).is_ok());
    assert!(run_alerts("plot(close, \"C\")", &[], &bars, 2, ALERT_STEPS).unwrap_err().message.contains("no alert"));
    assert!(run_alerts("o = close(\"okx-spot\")\nalert(o > 0)", &[], &bars, 2, ALERT_STEPS).unwrap_err().message.contains("its own market"));
}

/// Each of tradoor's scripts that reads other markets, given `given` for every one it asks for.
fn run_given(name: &str, inputs: &[f64], bare: &Bars, given: impl Fn(&str) -> [Vec<f64>; 6]) -> Output {
    let named = run(source(name), inputs, bare, 2).unwrap_or_else(|e| panic!("{name}: {e}")).wanted;
    let cols: Vec<[Vec<f64>; 6]> = named.iter().map(|m| given(m)).collect();
    let others: Vec<Other> = named.iter().zip(&cols).map(|(m, c)| Other { market: m, open: &c[0], high: &c[1], low: &c[2], close: &c[3], volume: &c[4], buy: &c[5] }).collect();
    run(source(name), inputs, &Bars { others: &others, ..*bare }, 2).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn aggregated_volume_adds_up_each_ticked_exchange_coloured_by_their_delta() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let first = run(source("aggregatedvolume"), &[], &bare, 2).unwrap();
    assert_eq!(first.wanted, ["binance-perp", "bybit-perp", "okx-perp", "bitget-perp", "coinbase-perp", "hyperliquid-perp"]);
    assert_eq!(first.title.as_deref(), Some("Aggregated Volume · Perp · Coin"));
    let spot = run(source("aggregatedvolume"), &[1.0, 1.0], &bare, 2).unwrap();
    assert!(spot.wanted.contains(&"coinbase-spot:BTC@USD".to_string()) && spot.wanted.contains(&"binance-spot:BTC".to_string()), "{:?}", spot.wanted);
    let n = time.len();
    // Every market 10 a bar, 3 of it bought: sellers ahead.
    let out = run_given("aggregatedvolume", &[], &bare, |_| [vec![1.0; n], vec![2.0; n], vec![0.5; n], vec![1.5; n], vec![10.0; n], vec![3.0; n]]);
    assert_eq!(line(&out, "Volume"), vec![60.0; n]);
    let usd = run_given("aggregatedvolume", &[0.0, 0.0, 1.0], &bare, |m| if m == "bybit-perp" { [vec![1.0; n], vec![2.0; n], vec![0.5; n], vec![2.0; n], vec![10.0; n], vec![3.0; n]] } else { [vec![], vec![], vec![], vec![], vec![], vec![]] });
    assert_eq!(line(&usd, "Volume"), vec![20.0; n], "Bybit alone listed, in dollars");
}

#[test]
fn velo_volume_draws_perp_and_spot_as_two_series() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let first = run(source("velovolume"), &[], &bare, 2).unwrap();
    // Two answers of the server, each summed over Velo's markets: no market loaded in the browser.
    assert_eq!(first.wanted, ["volume-usd@,binance-usdt,bybit-usdt,okx-usdt,deribit-usd,hyperliquid-usd,binance-usd,bybit-usd,okx-usd", "volume-usd@,binance-spot,coinbase-spot,bybit-spot,okx-spot"]);
    assert_eq!(first.title.as_deref(), Some("Velo · Aggregated Volume · USD"));
    let n = time.len();
    let given = |m: &str| {
        let v = if m.contains("spot") { 40.0 } else { 100.0 };
        [vec![v; n], vec![v; n], vec![v; n], vec![v; n], vec![v; n], vec![f64::NAN; n]]
    };
    let out = run_given("velovolume", &[], &bare, given);
    assert_eq!((line(&out, "Volume").to_vec(), line(&out, "Spot Volume").to_vec()), (vec![100.0; n], vec![40.0; n]));
    // Coins, and Deribit and Coinbase left out: the 13th input after eight perp and four spot boxes.
    let mut inputs = vec![1.0; 12];
    inputs[3] = 0.0;
    inputs[9] = 0.0;
    inputs.push(1.0);
    let coins = run(source("velovolume"), &inputs, &bare, 2).unwrap();
    assert_eq!(coins.wanted, ["volume@,binance-usdt,bybit-usdt,okx-usdt,hyperliquid-usd,binance-usd,bybit-usd,okx-usd", "volume@,binance-spot,bybit-spot,okx-spot"]);
    assert_eq!(coins.title.as_deref(), Some("Velo · Aggregated Volume · Coin"));
}

const CVD_PERPS: &str = "cvd@,binance-usdt,bybit-usdt,okx-usdt,deribit-usd,hyperliquid-usd";
const CVD_SPOTS: &str = "cvd@,binance-spot,coinbase-spot,bybit-spot,okx-spot";
const CVD_PERP_VOLUME: &str = "cvd-volume@,binance-usdt,bybit-usdt,okx-usdt,deribit-usd,hyperliquid-usd";
const CVD_SPOT_VOLUME: &str = "cvd-volume@,binance-spot,coinbase-spot,bybit-spot,okx-spot";

#[test]
fn velo_cumulative_delta_uses_recorded_venues_and_continues_across_monday() {
    let k = columns(&shaped(&[100.0; 5]));
    // Sunday 22:00 through Monday 02:00 UTC.
    let time = [94.0, 95.0, 96.0, 97.0, 98.0].map(|hour| hour * 3_600_000.0);
    let bare = Bars { time: &time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
    let inputs = [1.0; 14]; // Measure Coins has no effect on recorded USD delta.
    let first = run(source("velovolume"), &inputs, &bare, 2).unwrap();
    assert_eq!(first.wanted, [CVD_PERPS, CVD_SPOTS]);
    let out = run_given("velovolume", &inputs, &bare, |m| {
        let delta = if m == CVD_PERPS {
            [f64::NAN, 4.0, -6.0, f64::NAN, 1.0]
        } else {
            assert_eq!(m, CVD_SPOTS);
            [f64::NAN, f64::NAN, -2.0, 3.0, -1.0]
        };
        std::array::from_fn(|_| delta.to_vec())
    });
    assert_eq!(out.title.as_deref(), Some("Velo · Cumulative Delta · USD"));
    assert_eq!(out.scales, [(1, 1)]);
    assert!(line(&out, "Volume")[0].is_nan());
    assert!(line(&out, "Spot Volume")[..2].iter().all(|v| v.is_nan()));
    assert_eq!(line(&out, "Volume")[1..], [4.0, -2.0, -2.0, -1.0]);
    assert_eq!(line(&out, "Spot Volume")[2..], [-2.0, 1.0, 0.0]);
}

#[test]
fn cvdsplit_wants_two_served_names() {
    let k = columns(&shaped(&[100.0; 48]));
    let bare = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
    let out = run(source("cvdsplit"), &[], &bare, 2).unwrap();
    assert_eq!(out.wanted, [CVD_PERPS, CVD_SPOTS]);
    assert_eq!(check(source("cvdsplit")).unwrap().scales, [(1, 1)], "spot on the left, perpetuals on the right");
}

#[test]
fn spot_perp_balance_is_volume_weighted_over_the_elapsed_window() {
    let c = shaped(&[100.0; 7]);
    let k = columns(&c);
    const NAN: f64 = f64::NAN;
    let feeds = [
        volume_other(CVD_PERPS, &[40.0, -20.0, 0.0, 0.0, 80.0, NAN, 0.0]),
        volume_other(CVD_SPOTS, &[10.0, NAN, 0.0, 0.0, -20.0, NAN, NAN]),
        volume_other(CVD_PERP_VOLUME, &[100.0, 200.0, 100.0, 100.0, 200.0, NAN, 100.0]),
        volume_other(CVD_SPOT_VOLUME, &[20.0, NAN, 10.0, 10.0, 20.0, NAN, NAN]),
    ];
    let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &feeds };
    let result = run(source("spotperpbalance"), &[], &bars, 2).unwrap();
    assert!(result.scales.is_empty(), "both lines and the histogram use the same scale");
    let spot = line(&result, "Spot (%)");
    let perp = line(&result, "Perp (%)");
    assert!(spot[..3].iter().all(|v| v.is_nan()));
    assert_eq!(spot[3], 25.0);
    assert_eq!(perp[3], 4.0);
    assert_eq!(line(&result, "Spot − Perp (pp)")[3], 21.0);
    assert_eq!(spot[4..6], [-50.0, -50.0]);
    assert!(spot[6].is_nan());
    assert!(line(&result, "Spot − Perp (pp)")[6].is_nan());
    assert_eq!(perp[4..], [10.0, 20.0, 20.0]);
    let shorter = run(source("spotperpbalance"), &[2.0], &bars, 2).unwrap();
    assert!(line(&shorter, "Spot (%)")[0].is_nan());
    assert!(line(&shorter, "Spot (%)")[1].is_nan());
    assert_eq!(line(&shorter, "Perp (%)")[1], 20.0 / 3.0);
}

#[test]
fn volbasis_wants_dvol_and_front_basis() {
    let k = columns(&shaped(&[100.0; 8]));
    let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
    let src = source("volbasis");
    let out = run(src, &[], &bars, 2).unwrap();
    assert_eq!(out.wanted, ["dvol", "basis~front"]);
    assert_eq!(check(src).unwrap().scales, [(0, 1)], "DVOL is on the left axis");
    let out = run_given("volbasis", &[], &bars, |name| {
        let value = if name == "dvol" { 64.0 } else { -5.0 };
        let mut close = vec![value; 8];
        close[1] = f64::NAN;
        std::array::from_fn(|_| close.clone())
    });
    assert_eq!(line(&out, "DVOL")[0], 64.0);
    assert_eq!(line(&out, "Basis % p.a.")[0], -5.0);
    assert!(line(&out, "DVOL")[1].is_nan() && line(&out, "Basis % p.a.")[1].is_nan());
}

#[test]
fn volbasis_marks_historical_single_venue_samples_in_its_legend_and_colors() {
    let k = columns(&shaped(&[100.0; 6]));
    let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
    let out = run_given("volbasis", &[], &bars, |_| {
        let mut cols = std::array::from_fn(|_| vec![5.0; 6]);
        cols[2] = vec![1.0, 2.0, 0.0, 1.0, 2.0, 0.0];
        cols[3][3..].fill(-5.0);
        cols
    });
    let basis = out.plots.iter().find(|p| p.title == "Basis % p.a.").unwrap();
    let colors = basis.colors.as_ref().unwrap();
    assert!(out.title.as_deref().is_some_and(|s| s.contains("Historisch · Einzelbörse")));
    assert_eq!(colors[0], colors[1]);
    assert_eq!(colors[3], colors[4]);
    assert!((colors[0] & 255) < (colors[2] & 255));
    assert!((colors[3] & 255) < (colors[5] & 255));
}

#[test]
fn bars_before_recording_are_na_not_zero() {
    // 48 hourly bars from a UTC midnight: the server's record begins at bar 10, a delta of 1 a bar on the perps, -2 on spot.
    let c = shaped(&[100.0; 48]);
    let k = columns(&c);
    let bare = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
    let given = |m: &str| {
        let v: Vec<f64> = (0..48).map(|i| if i < 10 { f64::NAN } else if m.contains("spot") { -2.0 } else { 1.0 }).collect();
        [v.clone(), v.clone(), v.clone(), v.clone(), v, vec![f64::NAN; 48]]
    };
    // Reset None: one sum from the record's start.
    let mut none = vec![1.0; 9];
    none.push(0.0);
    let out = run_given("cvdsplit", &none, &bare, given);
    let perp = line(&out, "Perp CVD");
    assert!(perp[..10].iter().all(|v| v.is_nan()), "before the record: no figure, not 0");
    assert_eq!((perp[10], perp[11], perp[47]), (1.0, 2.0, 38.0));
    assert_eq!(line(&out, "Spot CVD")[47], -76.0);
    // Reset per session (UTC day): the second day starts from its own first bar.
    let mut session = vec![1.0; 9];
    session.push(1.0);
    let day = run_given("cvdsplit", &session, &bare, given);
    let day0 = (c[0].open_time / 86_400_000 + 1) * 86_400_000;
    let first = c.iter().position(|b| b.open_time >= day0).unwrap();
    assert_eq!(line(&day, "Perp CVD")[first], 1.0, "a new day starts again");
    let since = out.labels.iter().find(|l| l.text.starts_with("since ")).expect("the record's start named");
    assert_eq!((since.x, since.y), (10.0, 1.0), "where the line begins, on its first figure");
}

#[test]
fn velo_volume_overlays_its_two_lines_on_two_scales() {
    // As on Velo: perpetuals in yellow on the pane's own right scale, spot in grey on the left.
    let out = check(source("velovolume")).unwrap();
    assert_eq!(out.scales, [(1, 1)], "Spot Volume on the left, Volume on the right");
}

#[test]
fn aggregated_liquidations_put_shorts_above_and_longs_below() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let n = time.len();
    // 10 closed out a bar, 7 of them shorts (the forced buys).
    let given = |m: &str| {
        assert_eq!(m, "liquidations-usd");
        [vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![7.0; n]]
    };
    let out = run_given("aggregatedliquidations", &[], &bare, given);
    assert_eq!(line(&out, "Shorts"), vec![7.0; n]);
    assert_eq!(line(&out, "Longs"), vec![-3.0; n]);
    assert!(line(&out, "Net").iter().all(|v| v.is_nan()));
    assert_eq!(out.title.as_deref(), Some("Aggregated Liquidations · USD"));
    let net = run_given("aggregatedliquidations", &[3.0, 1.0, 3.0], &bare, |m| {
        assert_eq!(m, "liquidations:SOL");
        [vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![7.0; n]]
    });
    assert_eq!(line(&net, "Net"), vec![4.0; n]);
}

#[test]
fn cvd_by_trade_size_adds_up_each_part_apart_and_asks_for_no_other() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let n = time.len();
    // The small buy 6 of 10 a bar, the large 1 of 10, those between 5 of 10.
    let given = |m: &str| {
        let buy = if m.contains("-0-10K") { 6.0 } else if m.contains("-100K-max") { 1.0 } else { 5.0 };
        [vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![buy; n]]
    };
    let first = run(source("cvdbysize"), &[], &bare, 2).unwrap();
    assert_eq!(first.wanted, ["trades-usd-0-10K+binance-perp", "trades-usd-100K-max+binance-perp"]);
    assert_eq!(first.title.as_deref(), Some("CVD by Trade Size · Perp · Relative"));
    // Each in its own average bar of 10, whatever that is worth.
    let relative = run_given("cvdbysize", &[], &bare, given);
    assert!(line(&relative, "Small").iter().zip(line(&relative, "Large")).enumerate().all(|(i, (s, l))| (s - 0.2 * (i + 1) as f64).abs() < 1e-9 && (l + 0.8 * (i + 1) as f64).abs() < 1e-9));
    let out = run_given("cvdbysize", &[0.0, 1.0, 3.0, 0.0, 1.0], &bare, given);
    let up = |step: f64| (1..=n).map(|i| i as f64 * step).collect::<Vec<_>>();
    assert_eq!((line(&out, "Small"), line(&out, "Large")), (&up(2.0)[..], &up(-8.0)[..]));
    assert!(line(&out, "Between").iter().chain(line(&out, "Small orders")).all(|v| v.is_nan()));
    // All three as each bar's delta, in coins, on two exchanges' spot, of another coin.
    let all = [4.0, 1.0, 3.0, 1.0, 2.0, 0.0, 1.0, 2.0, 1.0, 1.0, 0.0];
    let bars = run_given("cvdbysize", &all, &bare, given);
    assert_eq!(run(source("cvdbysize"), &all, &bare, 2).unwrap().wanted, ["trades-0-10K+binance-spot+bybit-spot:ETH", "trades-100K-max+binance-spot+bybit-spot:ETH", "trades-10K-100K+binance-spot+bybit-spot:ETH"]);
    assert_eq!((line(&bars, "Small orders")[3], line(&bars, "Large orders")[3], line(&bars, "Orders between")[3]), (2.0, -8.0, 0.0));
    assert_eq!(bars.title.as_deref(), Some("CVD by Trade Size · Spot · ETH · Coin · Delta"));
    // No exchange ticked: nothing is asked for.
    assert!(run(source("cvdbysize"), &[0.0, 1.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], &bare, 2).unwrap().wanted.is_empty());
}

#[test]
fn aggregated_funding_reads_the_average_or_the_close_in_any_hours() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let n = time.len();
    let nan = vec![f64::NAN; n];
    let given = |_: &str| [nan.clone(), nan.clone(), nan.clone(), vec![0.02; n], vec![0.01; n], nan.clone()];
    let out = run_given("aggregatedfunding", &[], &bare, given);
    assert_eq!(out.title.as_deref(), Some("Aggregated Funding · 8h · Avg"));
    assert_eq!(line(&out, "Funding"), vec![0.01; n]);
    let close_24 = run_given("aggregatedfunding", &[0.0, 24.0, 1.0], &bare, given);
    assert!(line(&close_24, "Funding").iter().all(|v| (v - 0.06).abs() < 1e-12));
    assert_eq!(close_24.title.as_deref(), Some("Aggregated Funding · 24h · Close"));
}

const VELO8: &str = ",binance-usdt,bybit-usdt,okx-usdt,deribit-usd,hyperliquid-usd,binance-usd,bybit-usd,okx-usd";

#[test]
fn velo_funding_defaults_to_one_hour_close() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let n = time.len();
    let nan = vec![f64::NAN; n];
    // The server's close 0.001 % an hour, its average 0.002, every venue counted.
    let given = |m: &str| {
        assert_eq!(m, format!("funding@{VELO8}~oi"), "Velo's eight, weighed by open interest");
        [vec![8.0; n], nan.clone(), nan.clone(), vec![0.001; n], vec![0.002; n], nan.clone()]
    };
    let out = run_given("velofunding", &[], &bare, given);
    assert!(line(&out, "Funding").iter().all(|v| (v - 0.001).abs() < 1e-12), "{:?}", line(&out, "Funding"));
    assert_eq!(out.title.as_deref(), Some("Velo · Aggregated Funding · 1h · Close · OI-weighted · 8 venues"));
    // Eight boxes, then Scaled per (1 Hour, 8 Hours, 24 Hours, 1 Year), View (Close, Average), Aggregation (OI-weighted, Average).
    let mut eight_average = vec![1.0; 8];
    eight_average.extend([1.0, 1.0]);
    let avg = run_given("velofunding", &eight_average, &bare, given);
    assert!(line(&avg, "Funding").iter().all(|v| (v - 0.016).abs() < 1e-12), "eight hours of the average");
    let mut year = vec![1.0; 8];
    year.push(3.0);
    let yearly = run_given("velofunding", &year, &bare, given);
    assert!(line(&yearly, "Funding").iter().all(|v| (v - 0.001 * 8760.0).abs() < 1e-9));
    let mut equal = vec![1.0; 8];
    equal.extend([0.0, 0.0, 1.0]);
    equal[3] = 0.0;
    let named = run(source("velofunding"), &equal, &bare, 2).unwrap().wanted;
    assert_eq!(named, [format!("funding@{}~avg", VELO8.replace(",deribit-usd", ""))]);
}

#[test]
fn velo_premium_reads_selected_venues() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let first = run(source("velopremium"), &[], &bare, 2).unwrap();
    assert_eq!(first.wanted, [format!("premium@{VELO8}~avg")]);
    assert_eq!(first.title.as_deref(), Some("Velo · Aggregated Premium · % · Average · Average · 8 venues"));
    let mut one_off = vec![1.0; 8];
    one_off[4] = 0.0;
    let without = run(source("velopremium"), &one_off, &bare, 2).unwrap();
    assert_eq!(without.wanted, [format!("premium@{}~avg", VELO8.replace(",hyperliquid-usd", ""))]);
    // Measure USD, OI-weighted, Close: the 9th to 11th inputs.
    let mut usd = vec![1.0; 8];
    usd.extend([1.0, 1.0, 1.0]);
    assert_eq!(run(source("velopremium"), &usd, &bare, 2).unwrap().wanted, [format!("premium-usd@{VELO8}~oi")]);
    let n = time.len();
    let given = |_: &str| [vec![8.0; n], vec![f64::NAN; n], vec![f64::NAN; n], vec![0.04; n], vec![0.02; n], vec![f64::NAN; n]];
    assert!(line(&run_given("velopremium", &[], &bare, given), "Premium").iter().all(|v| (v - 0.02).abs() < 1e-12), "Velo's View Average");
    // MA window 3 over the closes.
    let mut ma = vec![1.0; 8];
    ma.extend([0.0, 0.0, 1.0, 3.0]);
    let steps = |_: &str| [vec![8.0; n], vec![f64::NAN; n], vec![f64::NAN; n], (0..n).map(|i| i as f64).collect(), vec![0.0; n], vec![f64::NAN; n]];
    let smooth = run_given("velopremium", &ma, &bare, steps);
    assert_eq!(line(&smooth, "Premium")[3], 2.0, "(1 + 2 + 3) / 3");
    assert_eq!(smooth.plots[0].kind, PlotKind::Histogram);
}

#[test]
fn bars_with_fewer_venues_are_dimmed() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let n = time.len();
    // Open the venues counted, high those that list the coin: six of the eight (no Deribit, say).
    let given = |_: &str| [(0..n).map(|i| if i == 2 { 5.0 } else { 6.0 }).collect(), vec![6.0; n], vec![0.04; n], vec![0.04; n], vec![0.02; n], vec![f64::NAN; n]];
    for script in ["velopremium", "velofunding", "velovolume"] {
        let out = run_given(script, &[], &bare, given);
        let colors = out.plots[0].colors.clone().unwrap_or_else(|| panic!("{script}: coloured bar by bar"));
        assert_ne!(colors[2], colors[1], "{script}: 5 of the 6 listing the coin is drawn dimmed");
        assert_eq!(colors[1], colors[3], "{script}: 6 of 6 is not, though 8 are ticked");
    }
}

#[test]
fn velo_liquidations_default_to_coins() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let n = time.len();
    let given = |m: &str| {
        assert_eq!(m, format!("liquidations@{VELO8}"));
        [vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![7.0; n]]
    };
    let out = run_given("veloliquidations", &[], &bare, given);
    assert_eq!(line(&out, "Shorts"), vec![7.0; n]);
    assert_eq!(line(&out, "Longs"), vec![-3.0; n]);
    assert_eq!(out.title.as_deref(), Some("Velo · Aggregated Liquidations · Coin · 8 venues"));
    let mut dollars = vec![1.0; 8];
    dollars.push(1.0);
    let usd = run_given("veloliquidations", &dollars, &bare, |m| {
        assert_eq!(m, format!("liquidations-usd@{VELO8}"));
        [vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![10.0; n], vec![7.0; n]]
    });
    assert_eq!(line(&usd, "Shorts"), vec![7.0; n]);
}

#[test]
fn velo_liquidations_read_selected_venues() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let mut no_okx = vec![1.0; 8];
    no_okx[2] = 0.0;
    no_okx[7] = 0.0;
    let wanted = run(source("veloliquidations"), &no_okx, &bare, 2).unwrap();
    assert_eq!(wanted.wanted, [format!("liquidations@{}", VELO8.replace(",okx-usdt", "").replace(",okx-usd", ""))]);
    assert_eq!(wanted.title.as_deref(), Some("Velo · Aggregated Liquidations · Coin · 6 venues"));
}

#[test]
fn the_long_short_ratio_reads_all_three_or_one_exchange() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let n = time.len();
    let nan = vec![f64::NAN; n];
    let given = |_: &str| [nan.clone(), nan.clone(), nan.clone(), vec![2.0; n], vec![66.0; n], nan.clone()];
    let out = run_given("longshortratio", &[], &bare, given);
    assert_eq!(out.title.as_deref(), Some("Long/Short Ratio · All"));
    assert_eq!(line(&out, "Long/Short"), vec![2.0; n]);
    let okx = run(source("longshortratio"), &[9.0, 3.0, 1.0], &bare, 2).unwrap();
    assert_eq!(okx.wanted, ["longshort-okx:XAU"]);
    let pct = run_given("longshortratio", &[9.0, 3.0, 1.0], &bare, given);
    assert_eq!(line(&pct, "Long/Short"), vec![66.0; n]);
    assert_eq!(pct.title.as_deref(), Some("Long/Short Ratio · OKX · Long % · XAU"));
}

#[test]
fn a_title_that_changes_is_the_last_bars() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let out = run("title(\"Bar \" + str(bar_index) + \" of them\")\nplot(close, \"C\")".replace("bar_index", "cum(1)").as_str(), &[], &bare, 2).unwrap();
    assert_eq!(out.title, Some(format!("Bar {} of them", time.len())));
}

#[test]
fn ob_depth_reads_the_ticked_books_together_and_counts_them() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let n = time.len();
    let given = |_: &str| [vec![12.0; n], vec![0.115; n], vec![0.115; n], vec![0.115; n], vec![200.0; n], vec![111.5; n]];
    let first = run(source("obdepth"), &[], &bare, 2).unwrap();
    assert_eq!(first.wanted, ["depth-1+binance-perp+binance-spot+okx-perp+okx-spot+coinbase-spot+kraken-perp+kraken-spot+bitstamp-spot+bitfinex-spot+deribit-perp+kucoin-perp+aster-perp+hyperliquid-perp"]);
    assert_eq!(first.title.as_deref(), Some("OB Depth 1%"), "no count until it is read");
    let out = run_given("obdepth", &[], &bare, given);
    assert_eq!(out.title.as_deref(), Some("OB Depth 1% (12 venues)"));
    let bars = out.candles.as_ref().unwrap();
    assert_eq!((bars.title.as_str(), &bars.bars[n - 1][..]), ("OB Depth", &[0.0, 0.115, 0.0, 0.115][..]), "from nothing to the value");
    // Spot, ether, within 2.5%, Coinbase alone.
    let one = run_given("obdepth", &[1.0, 2.0, 2.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0], &bare, |m| {
        assert_eq!(m, "depth-2.5+coinbase-spot:ETH");
        [vec![1.0; n], vec![-0.2; n], vec![-0.2; n], vec![-0.2; n], vec![10.0; n], vec![4.0; n]]
    });
    assert_eq!(one.title.as_deref(), Some("OB Depth 2.5% · ETH (1 venue)"));
    let none = run(source("obdepth"), &[0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], &bare, 2).unwrap();
    assert!(none.wanted.is_empty() && none.candles.unwrap().bars.iter().all(|b| b[3].is_nan()));
}

#[test]
fn coinbase_premium_is_coinbase_in_dollars_over_binance_in_tether() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let n = time.len();
    let at = |c: f64| [vec![c; n], vec![c; n], vec![c; n], vec![c; n], vec![1.0; n], vec![-1.0; n]];
    let out = run_given("coinbasepremium", &[], &bare, |m| if m == "coinbase-spot@USD" { at(101.0) } else { assert_eq!(m, "binance-spot@USDT"); at(100.0) });
    assert!(line(&out, "Premium").iter().all(|v| (v - 1.0).abs() < 1e-9));
    let eth = run(source("coinbasepremium"), &[2.0, 1.0], &bare, 2).unwrap();
    assert_eq!(eth.wanted, ["coinbase-spot:ETH@USD", "binance-perp:ETH@USDT"]);
}

#[test]
fn the_fed_spread_is_the_targets_upper_limit_less_the_two_year_yield() {
    let (time, [open, high, low, close, volume], _) = two_markets();
    let bare = Bars { time: &time, open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[], others: &[] };
    let n = time.len();
    let first = run(source("fedspread"), &[], &bare, 2).unwrap();
    assert_eq!(first.wanted, ["index:DFEDTARU", "index:US02Y"]);
    assert_eq!(first.title.as_deref(), Some("Fed Target - 2Y Yield"));
    let at = |v: f64| [vec![v; n], vec![v; n], vec![v; n], vec![v; n], vec![0.0; n], vec![-1.0; n]];
    let out = run_given("fedspread", &[], &bare, |m| match m {
        "index:DFEDTARU" => at(4.0),
        "index:US02Y" => at(4.57),
        other => panic!("asked for {other}"),
    });
    assert!(line(&out, "Spread").iter().all(|v| (v + 0.57).abs() < 1e-9), "-0.57, as the chart shows");
    assert!(out.plots.iter().any(|p| p.title == "Zero" && p.kind == PlotKind::Level), "the zero line");
    // Where the yield has no bar, there is no spread.
    let gap = run_given("fedspread", &[], &bare, |m| if m == "index:DFEDTARU" { at(4.0) } else { [vec![f64::NAN; n], vec![f64::NAN; n], vec![f64::NAN; n], vec![f64::NAN; n], vec![0.0; n], vec![-1.0; n]] });
    assert!(line(&gap, "Spread").iter().all(|v| v.is_nan()));
}

#[test]
fn upcolor_and_downcolor_are_the_themes_own() {
    let out = check("histogram(close - open, \"H\", close >= open ? upcolor : downcolor)\nhistogram(close, \"Up\", upcolor)").unwrap();
    let h = out.plots.iter().find(|p| p.title == "H").unwrap();
    let colours = h.colors.as_ref().expect("bar by bar");
    assert!(colours.iter().all(|c| *c == crate::compile::UPCOLOR || *c == crate::compile::DOWNCOLOR));
    assert!(colours.contains(&crate::compile::UPCOLOR) && colours.contains(&crate::compile::DOWNCOLOR));
    assert_eq!(out.plots.iter().find(|p| p.title == "Up").unwrap().color, Some(crate::compile::UPCOLOR));
    fails("upcolor = 1\nplot(close, \"C\")", 1, "");
}

#[test]
fn a_function_gives_back_sixteen_values_at_most() {
    let names = |n: usize| (0..n).map(|i| format!("v{i}")).collect::<Vec<_>>().join(", ");
    let values = |n: usize| (0..n).map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
    let src = |n: usize| format!("fn f() {{\n  return {}\n}}\n{} = f()\nplot(v{})", values(n), names(n), n - 1);
    assert!(check(&src(16)).is_ok(), "{:?}", check(&src(16)).err());
    fails(&src(17), 2, "16 values at most");
}

#[test]
fn an_alert_may_stay_unmarked() {
    let out = check("mark(close > open, \"U\")\nalert(close > open, \"A\", mark = false)\nalert(close < open, \"B\")").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.unmarked, [out.alerts[0].mark]);
    assert!(out.marks[out.alerts[0].mark].hits.iter().any(|h| *h), "it still holds where it held");
}

#[test]
fn a_line_names_its_scale() {
    let src = "pane own\nplot(close, \"A\", scale = left)\nplot(volume, \"B\")\nplot(open, \"C\", scale = none)\nhline(1, \"H\", scale = left)\nplot(high, \"D\", scale = right)";
    let out = check(src).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.scales, [(0, 1), (2, 2), (3, 1)], "the other side 1, none 2; the own side is not listed");
    let choice = check("pane own\ninput side = \"left\" from \"right\", \"left\", \"none\" \"Side\"\nplot(close, \"A\", scale = side)").unwrap();
    assert_eq!(choice.scales, [(0, 1)], "a choice setting holding the word");
    assert!(check("pane own\nplot(close, \"A\")").unwrap().scales.is_empty());
    fails("plot(close, \"A\", scale = sideways)", 1, "a scale is right, left or none");
    fails("plot(close, \"A\", scale = close)", 1, "a scale is right, left or none");
}

#[test]
fn a_plot_and_a_box_may_go_on_the_candles() {
    let src = "pane own\nplot(close, \"A\", on_price = true)\nplot(volume, \"B\")\nhline(1, \"H\", on_price = true)\nbox(bar, high, bar, low, on_price = true)\nbox(bar, 1, bar, 0)";
    let out = check(src).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.priced, [0, 2]);
    assert_eq!(out.boxes.iter().rev().take(2).map(|b| b.on_price).collect::<Vec<_>>(), [false, true]);
    let plain = check("pane own\nplot(close, \"A\")\nbox(bar, 1, bar, 0)").unwrap();
    assert!(plain.priced.is_empty() && plain.boxes.iter().all(|b| !b.on_price));
    fails("plot(close, \"A\", on_price = close)", 1, "on_price = true or false");
}

#[test]
fn an_overlay_may_take_no_room_at_all() {
    let out = check("overlay(0, 0)\nplot(close, \"C\")").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.overlay, Some((0.0, 0.0)));
}

/// Each bar's candle of a higher timeframe by hand: the one it is in so far, and the ones closed before it.
fn by_hand(k: &Columns, key: impl Fn(i64) -> i64) -> (Vec<[f64; 5]>, Vec<usize>, Vec<[f64; 5]>) {
    let (mut so_far, mut of, mut ends) = (Vec::new(), Vec::new(), Vec::<[f64; 5]>::new());
    for i in 0..k.time.len() {
        let first = i == 0 || key(k.time[i] as i64) != key(k.time[i - 1] as i64);
        if first && i > 0 {
            ends.push(so_far[i - 1]);
        }
        let c: [f64; 5] = if first {
            [k.open[i], k.high[i], k.low[i], k.close[i], k.volume[i]]
        } else {
            let p: [f64; 5] = so_far[i - 1];
            [p[0], p[1].max(k.high[i]), p[2].min(k.low[i]), k.close[i], p[4] + k.volume[i]]
        };
        so_far.push(c);
        of.push(ends.len());
    }
    (so_far, of, ends)
}

#[test]
fn a_higher_timeframe_is_the_charts_own_bars_grouped_with_nothing_read_ahead() {
    use tradoor_core::time::{month_index, week_index, DAY};
    let c = candles();
    let k = columns(&c);
    let src = "plot(open(\"1D\"), \"O\")\nplot(high(\"1D\"), \"H\")\nplot(low(\"D\", 1), \"L1\")\nplot(close(\"1W\", 2), \"C2\")\nplot(volume(\"4h\"), \"V\")\nplot(high(\"240\", 1), \"H240\")\nplot(close(\"1M\", 1), \"M1\")\nplot(high(\"4h\", 1), \"H4\")";
    let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
    let out = run(src, &[], &bars, 2).unwrap_or_else(|e| panic!("{e}"));
    assert!(out.wanted.is_empty(), "a timeframe is no market");
    let back = |(so_far, of, ends): &(Vec<[f64; 5]>, Vec<usize>, Vec<[f64; 5]>), n: usize, col: usize| -> Vec<f64> {
        (0..so_far.len()).map(|i| if n == 0 { so_far[i][col] } else { of[i].checked_sub(n).map_or(f64::NAN, |j| ends[j][col]) }).collect()
    };
    let day = by_hand(&k, |t| t.div_euclid(DAY));
    let h4 = by_hand(&k, |t| t.div_euclid(4 * HOUR));
    let week = by_hand(&k, week_index);
    let month = by_hand(&k, month_index);
    let alike = |name: &str, want: Vec<f64>| {
        let got = line(&out, name);
        assert!(got.iter().zip(&want).all(|(a, b)| a == b || (a.is_nan() && b.is_nan())), "{name}");
    };
    alike("O", back(&day, 0, 0));
    alike("H", back(&day, 0, 1));
    alike("L1", back(&day, 1, 2));
    alike("C2", back(&week, 2, 3));
    alike("V", back(&h4, 0, 4));
    alike("H240", back(&h4, 1, 1));
    alike("M1", back(&month, 1, 3));
    alike("H4", line(&out, "H240").to_vec());
    assert!(line(&out, "M1").iter().any(|v| !v.is_nan()), "the bars span months");

    // Run again with fewer bars: what was drawn on a bar never changes, as on a forming bar.
    let n = 1_234;
    let cut = Bars { time: &k.time[..n], open: &k.open[..n], high: &k.high[..n], low: &k.low[..n], close: &k.close[..n], volume: &k.volume[..n], buy: &[], others: &[] };
    let part = run(src, &[], &cut, 2).unwrap();
    for p in &part.plots {
        let full = line(&out, &p.title);
        assert!(p.values.iter().zip(full).all(|(a, b)| a == b || (a.is_nan() && b.is_nan())), "{} read ahead", p.title);
    }
}

#[test]
fn a_timeframe_takes_a_count_back_and_a_market_does_not() {
    let err = |src: &str| check(src).err().map(|e| e.message).unwrap_or_default();
    assert!(err("plot(close(\"bybit-perp\", 1))").contains("another market is read on this bar alone"));
    assert!(err("plot(delta(\"1D\"))").contains("not a timeframe"));
    assert!(err("plot(cvd(\"4h\"))").contains("not a timeframe"));
    let many = (1..=9).map(|h| format!("plot(high(\"{h}h\"))")).collect::<Vec<_>>().join("\n");
    assert!(err(&many).contains(&format!("{MAX_NAMED_TIMEFRAMES} timeframes at most")));
    // The help page's example.
    let strat = "up = high(\"1D\") > high(\"1D\", 1)\ndown = low(\"1D\") < low(\"1D\", 1)\nkind = isna(high(\"1D\", 1)) ? na : (up and down ? 3 : (up ? 2 : (down ? -2 : 1)))\nplot(high(\"1D\", 1), \"Yesterday's high\", green, 1, steps)\nplot(low(\"1D\", 1), \"Yesterday's low\", red, 1, steps)\nmark(changed(kind) and kind == 3, \"3\", above, orange)";
    check(strat).unwrap_or_else(|e| panic!("{e}"));
    let out = check("plot(high(\"1D\", -1), \"Neg\")\nplot(high(\"1D\", na), \"Na\")\nplot(high(\"1D\", 400), \"Far\")").unwrap();
    for name in ["Neg", "Na", "Far"] {
        assert!(line(&out, name).iter().all(|v| v.is_nan()), "{name}");
    }
}

#[test]
fn another_markets_timeframe_is_its_bars_grouped_as_the_charts_are() {
    let c = candles();
    let k = columns(&c);
    let n = k.time.len();
    let src = "plot(close(\"bybit-perp@1D\"), \"C\")\nplot(high(\"bybit-perp@4h\", 1), \"H\")\nplot(close(\"1D\"), \"Own\")\nplot(close(\"@1D\"), \"Bare\")\nplot(low(\"bybit-perp@1s\"), \"Short\")";
    let bare = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
    let first = run(src, &[], &bare, 2).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(first.wanted, ["bybit-perp"], "the market loaded once, on the chart's timeframe, however many of its timeframes are read");
    assert!(line(&first, "C").iter().all(|v| v.is_nan()), "na until it is given");
    assert_eq!(line(&first, "Bare"), line(&first, "Own"), "no market before @ is the chart's own");

    // The same bars as the chart's, but for one it lacks.
    let gap = 40;
    let hole = |xs: &[f64]| xs.iter().enumerate().map(|(i, v)| if i == gap { f64::NAN } else { *v }).collect::<Vec<f64>>();
    let (open, high, low, close, volume) = (hole(&k.open), hole(&k.high), hole(&k.low), hole(&k.close), hole(&k.volume));
    let given = [Other { market: "bybit-perp", open: &open, high: &high, low: &low, close: &close, volume: &volume, buy: &[] }];
    let out = run(src, &[], &Bars { others: &given, ..bare }, 2).unwrap_or_else(|e| panic!("{e}"));
    assert!(out.wanted.is_empty() && out.read == ["bybit-perp"]);
    let (theirs, own) = (line(&out, "C"), line(&out, "Own"));
    assert!((0..n).filter(|i| *i != gap).all(|i| theirs[i] == own[i]), "its daily close is the chart's where it has the same bars");
    assert_eq!(theirs[gap], theirs[gap - 1], "a bar it lacks leaves its candle as it was");
    assert_eq!(&line(&out, "Short")[..gap], &k.low[..gap], "a timeframe no longer than the chart's is its own bars");
    assert!(line(&out, "H").iter().any(|v| !v.is_nan()));

    let quote = run("plot(close(\"coinbase-spot@USD\"), \"Q\")\nplot(close(\"binance-spot:ETH@USDT@1h\"), \"E\")", &[], &bare, 2).unwrap();
    assert_eq!(quote.wanted, ["coinbase-spot@USD", "binance-spot:ETH@USDT"], "a quote after @ is a market's, a count a timeframe");
    let err = |src: &str| check(src).err().map(|e| e.message).unwrap_or_default();
    assert!(err("plot(delta(\"bybit-perp@1h\"))").contains("not a timeframe"));
    assert!(err("plot(close(\"bybit-perp@USD\", 1))").contains("another market is read on this bar alone"));
}

#[test]
fn shapes_placed_from_the_right_edge() {
    use tradoor_core::studies::RIGHT_EDGE;
    let src = "if islast {\n  box(rightedge - 40, high, rightedge, low, color = #ff000080, border = na)\n  line(bar, close, rightedge, close)\n  label(rightedge, high, \"edge\")\n  box(bar + 4000, high, bar + 4040, low)\n}";
    let out = check(src).unwrap();
    let n = 299.0;
    assert_eq!((out.boxes[0].x1, out.boxes[0].x2), (RIGHT_EDGE - 40.0, RIGHT_EDGE));
    assert_eq!((out.lines[0].x1, out.lines[0].x2), (n, RIGHT_EDGE), "one end on a bar, one on the edge");
    assert_eq!(out.labels[0].x, RIGHT_EDGE);
    // Far past the bars: moved back whole, as wide as it was, not squeezed to nothing.
    assert_eq!((out.boxes[1].x1, out.boxes[1].x2), (n + MAX_AHEAD - 40.0, n + MAX_AHEAD));
}

#[test]
fn drawings_of_the_charts_own_tools() {
    use tradoor_core::studies::{DRAWING_KINDS, RIGHT_EDGE};
    let kind = |k: &str| DRAWING_KINDS.iter().position(|(name, _)| *name == k).unwrap() as u8;
    let src = "lo = lowest(low, 50)\nhi = highest(high, 50)\nif islast {\n  f = drawing(\"fib\", bar - 50, lo, bar, hi, color = red, width = 2, style = dashed, options = \"showLevels=1\")\n  set_width(f, 3)\n  drawing(\"text\", rightedge - 3, close, text = \"Now \" + str(close, 0))\n  hs = drawing(\"headshoulders\", bar - 60, 1, bar - 50, 2, bar - 40, 1.5, bar - 30, 3, bar - 20, 1.5, bar - 10, 2, bar, 1)\n  delete(hs)\n  drawing(\"path\", bar - 3, 1, bar - 2, 2, bar - 1, 3)\n}";
    let out = check(src).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.drawings.len(), 3, "the pattern let go");
    let fib = &out.drawings[0];
    assert_eq!((fib.kind, fib.points.len(), fib.points[1].0, fib.style, fib.width, fib.options.as_str()), (kind("fib"), 2, 299.0, 1, 3.0, "showLevels=1"));
    assert_eq!(fib.color, 0xff4d_5fff, "red");
    assert_eq!(out.drawings[1].points[0].0, RIGHT_EDGE - 3.0);
    assert!(out.drawings[1].text.starts_with("Now "), "a text worked out: {}", out.drawings[1].text);
    assert_eq!((out.drawings[2].kind, out.drawings[2].points.len()), (kind("path"), 3));
    // Its kind and points checked as it is written.
    fails("drawing(\"fibb\", 1, 2, 3, 4)", 1, "no drawing is called fibb");
    fails("drawing(\"fib\", 1, 2, 3)", 1, "a fib drawing takes 2 points");
    fails("drawing(\"text\", 1, 2, 3, 4)", 1, "takes 1 point");
    fails("drawing(\"path\", 1, 2)", 1, "2 to 10 points");
    fails("drawing(\"fib\", 1, 2, 3, 4, size = 2)", 1, "drawing(…) has no size");
    fails("k = \"fib\"\ndrawing(k, 1, 2, 3, 4)", 2, "its kind first, written out");
    // Past 50, the oldest goes.
    let many = check("drawing(\"horizontal\", bar, close)").unwrap();
    assert_eq!(many.drawings.len(), MAX_DRAWINGS);
}

#[test]
fn profile_is_the_charts_own_volume_profile() {
    use tradoor_core::indicators::profile::{session_profile, ProfileOptions};
    let src = "poc, vah, val = profile(100, 24)\nplot(poc, \"POC\")\nplot(vah, \"VAH\")\nplot(val, \"VAL\")\nplot(profile(100, 24), \"Alone\")\nplot(poc[5], \"Back\")";
    let out = check(src).unwrap_or_else(|e| panic!("{e}"));
    let c = &candles()[..300];
    let (poc, vah, val) = (line(&out, "POC"), line(&out, "VAH"), line(&out, "VAL"));
    assert!(poc[98].is_nan() && !poc[99].is_nan(), "na until the window is full");
    for i in [99, 200, 299] {
        let p = session_profile(&c[i - 99..=i], 0, &ProfileOptions { bins: 24, ..ProfileOptions::default() }).unwrap();
        assert_eq!((poc[i], vah[i], val[i]), (p.poc, p.vah, p.val), "bar {i}");
        assert!(val[i] <= poc[i] && poc[i] <= vah[i]);
    }
    let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(line(&out, "Alone")), bits(poc));
    assert_eq!(line(&out, "Back")[200], poc[195]);
    fails("x = profile(100)", 1, "profile(length, rows)");
    fails("x = profile(100, 0)", 1, "rows is from 1 to 500");
    fails("if close > open {\n  x = profile(100, 24)\n}", 2, "runs on every bar");
    fails("a, b = profile(100, 24)", 1, "three names");
}

#[test]
fn htf_levels_carry_the_previous_day_and_week() {
    let c = candles();
    let out = run_source("htflevels", &[], &c);
    const DAY: i64 = 24 * HOUR;
    // The UTC day and the Monday-to-Sunday week each bar falls in (1970-01-01 was a Thursday).
    let day = |t: i64| t.div_euclid(DAY);
    let week = |t: i64| (t + 3 * DAY).div_euclid(7 * DAY);
    let last = c.last().unwrap().open_time;
    let range = |of: &dyn Fn(i64) -> i64, key: i64| {
        let bars: Vec<&Candle> = c.iter().filter(|k| of(k.open_time) == key).collect();
        (bars.iter().map(|k| k.high).fold(f64::MIN, f64::max), bars.iter().map(|k| k.low).fold(f64::MAX, f64::min), bars[0].open)
    };
    let (pdh, pdl, _) = range(&day, day(last) - 1);
    let (pwh, pwl, _) = range(&week, week(last) - 1);
    let (_, _, d_open) = range(&day, day(last));
    let (_, _, w_open) = range(&week, week(last));
    let at = |tag: &str| out.labels.iter().find(|l| l.text.starts_with(tag)).unwrap_or_else(|| panic!("no {tag}")).y;
    assert_eq!([at("PDH"), at("PDL"), at("PWH"), at("PWL"), at("DO"), at("WO")], [pdh, pdl, pwh, pwl, d_open, w_open]);
    for y in [pdh, pdl, pwh, pwl, d_open, w_open] {
        assert!(out.lines.iter().any(|l| l.y1 == y && l.y2 == y), "a line at {y}");
    }
    // Ticked off, a level is not drawn.
    let none = run_source("htflevels", &[0.0, 1.0, 1.0, 1.0, 1.0], &c);
    assert!(none.labels.iter().all(|l| !l.text.starts_with("PD")));
}

/// Hourly bars closing at `close`, each a little either side, from a Monday.
fn shaped(close: &[f64]) -> Vec<Candle> {
    let start = 1_798_934_400_000 - 3 * 24 * HOUR;
    close.iter().enumerate().map(|(i, &c)| Candle { open_time: start + i as i64 * HOUR, open: c, high: c * 1.001, low: c * 0.999, close: c, volume: 100.0, quote_volume: None, taker_buy: None }).collect()
}

/// The strip's words, row by row, on the Swing board (the chart's own trend) unless `inputs` say otherwise.
fn state_words(c: &[Candle], inputs: &[f64], others: &[Other]) -> (Vec<String>, Vec<String>) {
    let k = columns(c);
    let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others };
    let out = run_frames(source("marketstate"), inputs, &bars, &Frames::NONE, 2).unwrap_or_else(|e| panic!("{e}"));
    let t = out.table.expect("a table");
    let row = |r: u8| { let mut cells: Vec<_> = t.cells.iter().filter(|c| c.row == r).collect(); cells.sort_by_key(|c| c.col); cells.iter().map(|c| c.text.clone()).collect::<Vec<_>>() };
    (row(0), row(1))
}

const SWING: [f64; 1] = [1.0];

#[test]
fn vol_rise_flag_after_ten_percent_in_five_days() {
    let mut daily = shaped(&[100.0; 205]);
    let start = daily[0].open_time;
    for (i, candle) in daily.iter_mut().enumerate() {
        candle.open_time = start + i as i64 * 24 * HOUR;
    }
    let regime = |bars: &[Candle], inputs: &[f64], earlier, latest| {
        let mut dvol = vec![40.0; bars.len()];
        dvol[bars.len() - 6] = earlier;
        dvol[bars.len() - 1] = latest;
        let served = [Other { market: "dvol", open: &dvol, high: &dvol, low: &dvol, close: &dvol, volume: &[], buy: &[] }];
        state_words(bars, inputs, &served).0[0].clone()
    };
    assert!(regime(&daily, &SWING, 50.0, 55.01).ends_with("· Vol ↑"));
    assert!(!regime(&daily, &SWING, 50.0, 55.0).contains("Vol ↑"));
    assert!(!regime(&daily, &SWING, 20.4, 22.44).contains("Vol ↑"));
    assert!(!regime(&daily, &SWING, f64::NAN, 61.0).contains("Vol ↑"));
    assert!(!regime(&daily, &SWING, 0.0, 61.0).contains("Vol ↑"));
    assert!(!regime(&daily, &[], 50.0, 61.0).contains("Vol ↑"));
    daily.pop();
    daily.last_mut().unwrap().open_time += 24 * HOUR;
    assert!(!regime(&daily, &SWING, 50.0, 61.0).contains("Vol ↑"));
}

#[test]
fn regime_trend_up_needs_the_ema_and_the_supertrend() {
    let rising: Vec<f64> = (0..400).map(|i| 100.0 + i as f64 * 0.5).collect();
    assert_eq!(state_words(&shaped(&rising), &SWING, &[]).0[0], "Trend ↑");
    // Long above the EMA, then a sharp fall the Supertrend follows while the close stays above the EMA.
    let mut turned = rising.clone();
    turned.extend((0..30).map(|i| 300.0 - i as f64 * 0.5));
    let (words, _) = state_words(&shaped(&turned), &SWING, &[]);
    assert!(words[0].starts_with("Range"), "{words:?}");
}

#[test]
fn squeeze_when_bollinger_inside_keltner() {
    let flat: Vec<f64> = (0..400).map(|i| 100.0 + if i % 2 == 0 { 0.01 } else { -0.01 }).collect();
    assert!(state_words(&shaped(&flat), &SWING, &[]).0[0].ends_with("· Squeeze"));
}

#[test]
fn zone_against_the_prior_value_area() {
    // A fortnight round 100, then this week's bars well above last week's value area.
    let mut c: Vec<f64> = (0..14 * 24).map(|i| 100.0 + ((i % 7) as f64 - 3.0) * 0.2).collect();
    c.extend((0..30).map(|_| 110.0));
    assert_eq!(state_words(&shaped(&c), &SWING, &[]).0[1], "Above value");
}

/// The strip's drawn zone lines: each named line's level.
/// The strip's value-area names and prices; each checked to stand on a line from the current
/// period's first bar (`start`) to the plot's right edge, and named there.
fn zone_lines(c: &[Candle], inputs: &[f64], start: f64) -> Vec<(String, f64)> {
    use tradoor_core::studies::RIGHT_EDGE;
    let k = columns(c);
    let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
    let out = run_frames(source("marketstate"), inputs, &bars, &Frames::NONE, 2).unwrap_or_else(|e| panic!("{e}"));
    let named: Vec<_> = out.labels.iter().filter(|l| l.text.contains("VA·1σ")).collect();
    let mut got: Vec<(String, f64)> = named.iter().map(|l| (l.text.clone(), l.y)).collect();
    for l in &named {
        assert_eq!(l.x, start, "named at the period's start");
        assert!(out.lines.iter().any(|g| g.y1 == l.y && g.y2 == l.y && (g.x1, g.x2) == (start, RIGHT_EDGE)), "a line from the start to the right edge under {}", l.text);
    }
    got.sort_by(|a, b| a.0.cmp(&b.0));
    got
}

#[test]
fn zone_word_and_its_drawn_lines_are_the_same_numbers() {
    let mut c: Vec<f64> = (0..14 * 24).map(|i| 100.0 + ((i % 7) as f64 - 3.0) * 0.2).collect();
    c.extend((0..30).map(|_| 100.0));
    let candles = shaped(&c);
    // The current week's and day's first bars, by the candles' UTC times (shaped bars are hourly).
    let day = |t: i64| t.div_euclid(86_400_000);
    let monday = |t: i64| (day(t) + 3).div_euclid(7);
    let last = candles.last().unwrap().open_time;
    let week_start = candles.iter().position(|b| monday(b.open_time) == monday(last)).unwrap() as f64;
    let day_start = candles.iter().position(|b| day(b.open_time) == day(last)).unwrap() as f64;
    let lines = zone_lines(&candles, &SWING, week_start);
    assert_eq!(lines.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["State · pw VA·1σ H", "State · pw VA·1σ L"], "named as the strip's, apart from VWAP Levels' pwVAH");
    let (high, low) = (lines[0].1, lines[1].1);
    assert!(high > low);
    let at = |close: f64| {
        let mut d = c.clone();
        *d.last_mut().unwrap() = close;
        state_words(&shaped(&d), &SWING, &[]).0[1].clone()
    };
    assert_eq!(at(high + 0.01), "Above value");
    assert_eq!(at(high - 0.01), "In value");
    assert_eq!(at(low - 0.01), "Below value");
    // The Day board's: the prior day's, its word on the same numbers.
    let day_lines = zone_lines(&candles, &[0.0], day_start);
    assert_eq!(day_lines.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["State · pd VA·1σ H", "State · pd VA·1σ L"]);
    let (dh, dl) = (day_lines[0].1, day_lines[1].1);
    let on_day = |close: f64| {
        let mut d = c.clone();
        *d.last_mut().unwrap() = close;
        state_words(&shaped(&d), &[0.0], &[]).0[1].clone()
    };
    assert_eq!((on_day(dh + 0.01), on_day((dh + dl) / 2.0), on_day(dl - 0.01)), ("Above value".into(), "In value".into(), "Below value".into()));
}

#[test]
fn timing_dash_when_the_dot_is_stale() {
    let rising: Vec<f64> = (0..400).map(|i| 100.0 + i as f64 * 0.5).collect();
    assert_eq!(state_words(&shaped(&rising), &SWING, &[]).0[2], "—");
}

#[test]
fn timing_counts_closed_bars_only() {
    // A wave: dots come and go; the forming bar's dot is never one, so no length ends on "0 bars".
    let wave: Vec<f64> = (0..520).map(|i| 100.0 + 10.0 * (i as f64 / 9.0).sin()).collect();
    let mut seen = 0;
    for n in 300..520 {
        let word = state_words(&shaped(&wave[..n]), &SWING, &[]).0[2].clone();
        assert!(!word.ends_with(" 0 bars"), "{n}: {word}");
        seen += usize::from(word != "—");
    }
    assert!(seen > 0, "the wave makes dots");
}

const VENUES: &str = ",binance-usdt,bybit-usdt,okx-usdt,deribit-usd,hyperliquid-usd,binance-usd,bybit-usd,okx-usd";

#[test]
fn driver_unknown_without_served_data_and_neutral_with_only_oi() {
    let flat: Vec<f64> = (0..400).map(|i| 100.0 + i as f64 * 0.01).collect();
    let c = shaped(&flat);
    assert_eq!(state_words(&c, &SWING, &[]).0[3], "—");
    let oi: Vec<f64> = (0..c.len()).map(|i| 1000.0 * (1.0 + 0.01 * i as f64)).collect();
    let nan = vec![f64::NAN; c.len()];
    let name = format!("oi@{VENUES}");
    let served = [Other { market: &name, open: &oi, high: &oi, low: &oi, close: &oi, volume: &nan, buy: &nan }];
    let (words, details) = state_words(&c, &SWING, &served);
    assert_eq!(words[3], "Mixed");
    assert!(details[3].starts_with("OI +"), "{details:?}");
}

fn driver_bars(c: &[Candle], oi: &[f64], perp: &[f64], spot: &[f64], perp_volume: &[f64], spot_volume: &[f64]) -> String {
    let oi_name = format!("oi@{VENUES}");
    let served = [
        Other { market: &oi_name, open: oi, high: oi, low: oi, close: oi, volume: &[], buy: &[] },
        volume_other(CVD_PERPS, perp),
        volume_other(CVD_SPOTS, spot),
        volume_other(CVD_PERP_VOLUME, perp_volume),
        volume_other(CVD_SPOT_VOLUME, spot_volume),
    ];
    state_words(c, &[], &served).0[3].clone()
}

fn volume_other<'a>(market: &'a str, volume: &'a [f64]) -> Other<'a> {
    Other { market, open: &[], high: &[], low: &[], close: &[], volume, buy: &[] }
}

#[test]
fn driver_compares_normalised_pressure_in_the_direction_of_the_move() {
    let c = shaped(&(0..17).map(|i| 100.0 + f64::from(i)).collect::<Vec<_>>());
    let driver = |end_oi, perp, spot| {
        let mut oi = [1_000.0; 17];
        oi[16] = end_oi;
        driver_bars(&c, &oi, &[perp; 17], &[spot; 17], &[100_000.0; 17], &[10_000.0; 17])
    };
    assert_eq!(driver(1_020.0, 9_000.0, 1_000.0), "Spot-led");
    assert_eq!(driver(1_020.0, 15_000.0, 1_000.0), "Leverage-led");
    assert_eq!(driver(1_020.0, 15_000.0, -1_000.0), "Spot against move");
    assert_eq!(driver(995.0, 9_000.0, 1_000.0), "Short squeeze");
    assert_eq!(driver(995.01, 9_000.0, 1_000.0), "Spot-led");
    assert_eq!(driver(995.0, -9_000.0, 1_000.0), "Spot-led");
    assert_eq!(driver(1_020.0, -15_000.0, -1_000.0), "Spot against move");
    assert_eq!(driver(1_020.0, -15_000.0, 1_000.0), "Mixed");
    assert_eq!(driver(1_000.0, 0.0, -199.0), "Mixed");
    assert_eq!(driver(1_000.0, 0.0, 199.0), "Mixed");
    assert_eq!(driver(1_000.0, 0.0, 200.0), "Spot-led");
    assert_eq!(driver(1_020.0, 1_999.0, 0.0), "Mixed");
    let mut flat = [100.0; 17];
    flat[16] = 100.1;
    let flat = shaped(&flat);
    assert_eq!(driver_bars(&flat, &[1_000.0; 17], &[90.0; 17], &[100.0; 17], &[1_000.0; 17], &[1_000.0; 17]), "Mixed");
    let falling = shaped(&(0..17).map(|i| 120.0 - f64::from(i)).collect::<Vec<_>>());
    let mut oi = [1_000.0; 17];
    oi[16] = 990.0;
    assert_eq!(driver_bars(&falling, &oi, &[-90.0; 17], &[-100.0; 17], &[1_000.0; 17], &[1_000.0; 17]), "Long squeeze");
}

#[test]
fn driver_requires_coverage_and_compares_only_paired_bars() {
    let c = shaped(&(0..32).map(|i| 100.0 + f64::from(i)).collect::<Vec<_>>());
    let mut perp = [f64::NAN; 32];
    let mut spot = perp;
    let mut perp_volume = perp;
    let mut spot_volume = perp;
    perp[20..32].fill(10.0);
    spot[20..32].fill(1.0);
    perp_volume[20..32].fill(100.0);
    spot_volume[19..32].fill(100.0);
    spot[19] = 100.0;
    let mut oi = [1_000.0; 32];
    oi[31] = 1_020.0;
    // The unmatched spot spike does not count towards either imbalance.
    assert_eq!(driver_bars(&c, &oi, &perp, &spot, &perp_volume, &spot_volume), "Leverage-led");
    spot[20] = f64::NAN;
    assert_eq!(driver_bars(&c, &oi, &perp, &spot, &perp_volume, &spot_volume), "Mixed");
    oi[31] = 990.0;
    // Squeezes only need coverage on the perpetual side.
    assert_eq!(driver_bars(&c, &oi, &perp, &spot, &perp_volume, &spot_volume), "Short squeeze");
    perp_volume[20] = 0.0;
    assert_eq!(driver_bars(&c, &oi, &perp, &spot, &perp_volume, &spot_volume), "Mixed");
}

#[test]
fn marketstate_replays_btc_on_new_years_eve_2026() {
    // The squeeze-method report's local snapshots: CVD buys and sells folded from
    // 1m into 15m, last OI in each bucket, last Binance 5m close. Time labels in
    // the report are CET candle opens. Each result here uses only the prefix.
    let rows: Vec<[f64; 7]> = include_str!("../testdata/marketstate_btc_2026-12-31.csv")
        .lines().skip(1)
        .map(|line| line.split(',').map(|v| v.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap())
        .collect();
    let column = |n: usize| rows.iter().map(|r| r[n]).collect::<Vec<_>>();
    let time = column(0);
    let mut c = shaped(&column(1));
    for (bar, t) in c.iter_mut().zip(&time) {
        bar.open_time = *t as i64;
    }
    let (oi, perp, spot, perp_volume, spot_volume) = (column(2), column(3), column(4), column(5), column(6));
    let checkpoints = [(22, "Mixed"), (24, "Short squeeze"), (36, "Spot-led"), (40, "Spot-led"), (60, "Mixed"), (98, "Long squeeze")];
    for (i, expected) in checkpoints {
        let n = i + 1;
        assert_eq!(driver_bars(&c[..n], &oi[..n], &perp[..n], &spot[..n], &perp_volume[..n], &spot_volume[..n]), expected, "at {}", time[i]);
    }
    // Every 15m opening from 09:00 through 11:30 CET is in the distribution range.
    for i in 64..=74 {
        let n = i + 1;
        assert_eq!(driver_bars(&c[..n], &oi[..n], &perp[..n], &spot[..n], &perp_volume[..n], &spot_volume[..n]), "Mixed", "at {}", time[i]);
    }
    for i in (16..rows.len()).step_by(2) {
        let n = i + 1;
        let window = i - 15..n;
        let imbalance = |delta: &[f64], volume: &[f64]| delta[window.clone()].iter().sum::<f64>() / volume[window.clone()].iter().sum::<f64>();
        println!("{:.0} {:.0} {:+.2} {:+.3} {:+.3} {}", time[i], c[i].close, (oi[i] / oi[i - 16] - 1.0) * 100.0,
            imbalance(&perp, &perp_volume), imbalance(&spot, &spot_volume),
            driver_bars(&c[..n], &oi[..n], &perp[..n], &spot[..n], &perp_volume[..n], &spot_volume[..n]));
    }
}

#[test]
fn marketstate_wants_the_flow_and_positioning_feeds_for_each_mode() {
    let k = columns(&candles());
    let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
    let wanted = |src: &str, inputs: &[f64]| run_frames(src, inputs, &bars, &Frames::NONE, 2).unwrap().wanted;
    let mut day = wanted(source("marketstate"), &[]);
    day.sort();
    // The Day board's panes: funding 1h close OI-weighted, premium % average; open interest as the pane's own feed shares it.
    // Both modes share the Spot/Perp-Balance feeds.
    let mut panes = [wanted(source("velofunding"), &[]), wanted(source("velopremium"), &[]), vec![format!("oi@{VENUES}")], wanted(source("spotperpbalance"), &[])].concat();
    panes.sort();
    assert_eq!(day, panes);
    // The Swing board's daily chart has no premium pane: none read; funding under the 8 h average pane's name.
    let mut swing = wanted(source("marketstate"), &SWING);
    swing.sort();
    let mut swing_panes = [wanted(source("velofunding"), &[1.0; 10]), vec![format!("oi@{VENUES}")], wanted(source("spotperpbalance"), &[])].concat();
    swing_panes.sort();
    let mut vol = wanted(source("volbasis"), &[]);
    vol.retain(|name| name == "dvol");
    assert_eq!(vol, ["dvol"], "the strip shares the pane's DVOL feed");
    swing_panes.extend(vol);
    swing_panes.sort();
    assert_eq!(swing, swing_panes);
}

#[test]
fn flow_check_wave_settings_match_factory_defaults_with_provisional_enabled() {
    let boards = include_str!("../../../web/src/workspace/boards.ts");
    let (_, values) = boards.split_once("const WAVE_PROVISIONAL = [").unwrap();
    let (values, _) = values.split_once("].join").unwrap();
    let actual: Vec<f64> = values.lines()
        .flat_map(|line| line.split("//").next().unwrap().split(','))
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "WAVETREND")
        .map(|value| match value.strip_prefix("0x") {
            Some(hex) => f64::from(u32::from_str_radix(hex, 16).unwrap()),
            None => value.parse().unwrap(),
        })
        .collect();
    let settings = describe(include_str!("../sources/wavetrendmtf.frost")).unwrap().inputs;
    assert_eq!(settings.last().unwrap().name, "divProvisional");
    let expected: Vec<f64> = settings.iter().map(|setting| {
        if setting.name == "divProvisional" { 1.0 } else { setting.default }
    }).collect();
    assert_eq!(actual, expected);
}

#[test]
fn marketstate_compiles() {
    let settings = describe(source("marketstate")).unwrap().inputs;
    assert_eq!(settings.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), [
        "mode", "style", "corner", "emaLen", "stLen", "stMult", "bbLen", "bbMult", "kcMult", "squeezePct",
        "squeezeBars", "oiRise", "fundPct", "premLimit", "windowBars", "fundBars", "wtFresh", "showZone", "volRise", "oiFall",
    ]);
    assert_eq!(settings[19].default, 0.5);
    let c = candles();
    let k = columns(&c);
    let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
    let out = run_frames(source("marketstate"), &[1.0], &bars, &Frames::NONE, 2).unwrap_or_else(|e| panic!("{e}"));
    assert!(out.table.is_some());
}

#[test]
fn compare_names_coins_without_running() {
    let list = crate::describe("compare(\"top 100\", width = 1.5, since = day, names = 12)\ncompare(\"BTC, ETH\", orange, bold = true)").unwrap().compares;
    assert_eq!(list.len(), 2);
    assert_eq!((list[0].coins.as_str(), &list[0].look[1..]), ("top 100", &[1.5, 1.0, 12.0, 0.0][..]));
    assert!(list[0].look[0].is_nan(), "each in its own colour");
    assert_eq!((list[1].coins.as_str(), &list[1].look[1..]), ("BTC, ETH", &[1.0, 0.0, 10.0, 1.0][..]));
    assert!(list[1].look[0] > 0.0);
    for (wrong, says) in [("compare(close)", "same on every bar"), ("compare(\"BTC\", close > open ? red : green)", "same on every bar"), ("compare()", "compare(coins"), ("if close > open {\n compare(\"BTC\")\n}", "top level"), ("compare(\"BTC\", since = 9)", "screen, day, week or month"), ("compare(\"BTC\", width = 20)", "width 0.5 to 10"), (&"compare(\"BTC\")\n".repeat(17), "16 of these")] {
        let e = crate::describe(wrong).unwrap_err();
        assert!(e.message.contains(says), "{wrong}: {e}");
    }
}

#[test]
fn a_function_named_compare_before_there_was_one_still_works() {
    let src = "fn compare(a, b) {\n  return a - b\n}\nplot(compare(close, open), \"Body\")";
    assert_eq!(crate::describe(src).unwrap().plots.len(), 1);
    assert!(crate::describe(src).unwrap().compares.is_empty());
}

#[test]
fn the_spaghetti_chart_asks_for_what_its_settings_say() {
    let coins = |inputs: &[f64]| crate::describe_with(source("spaghetti"), inputs).unwrap().compares.iter().map(|c| c.coins.clone()).collect::<Vec<_>>();
    assert_eq!(coins(&[]), ["Top 100", "my list", "chart", "BTC"]);
    // Its watchlist, the chart's coin not standing out; BTC is there whatever is set.
    assert_eq!(coins(&[3.0, 0.0, 0.0, 0.5, 0.0]), ["Watchlist", "my list", "", "BTC"]);
    assert!(crate::describe_with(source("spaghetti"), &[4.0, 3.0, 0.0, 0.5, 0.0]).unwrap().compares.last().unwrap().look[4] == 1.0);
    assert!(crate::describe(source("spaghetti")).unwrap().own_pane);
}

/// Run as the chart does while its newest bar moves, and from the start each time: the same to the last digit, or the same error.
fn same_live(kept: &mut Vec<Session>, src: &str, inputs: &[f64], bars: &Bars, what: &str) {
    let live = (|| {
        let mut session = match kept.iter().position(|s| s.of(src, inputs)) {
            Some(i) => kept.remove(i),
            None => Session::new(src, inputs)?,
        };
        let result = session.run(bars, &Frames::NONE, 2);
        if kept.len() == 16 { kept.remove(0); }
        kept.push(session);
        result
    })();
    let whole = run(src, inputs, bars, 2);
    // Written out, as na is never equal to itself.
    assert!(format!("{live:?}") == format!("{whole:?}"), "{what}: not what it gives from the start");
}

#[test]
fn a_script_gone_on_with_gives_what_it_gives_from_the_start() {
    const ALL: [&str; 35] = ["sma", "ema", "bb", "keltner", "rsi", "stochrsi", "macd", "atr", "vwap", "supertrend", "swingmap", "keylevels", "ribbon", "ema200", "volume", "ichimoku", "avwap", "moon", "sessions", "cvd", "volumedelta", "cvdaggregated", "cvdbysize", "obv", "emacross", "smacross", "flowmarks", "fvg", "aggregatedvolume", "aggregatedliquidations", "aggregatedfunding", "obdepth", "longshortratio", "coinbasepremium", "spaghetti"];
    let all = candles();
    for name in ALL {
        let src = source(name);
        let mut kept = Vec::new();
        let asked = run_with_buyers(src, &[], &all[..50]).wanted;
        // Its newest bar moves, another opens, older ones are loaded before them.
        for (from, to) in [(600, 1_100), (600, 1_101), (600, 1_102), (300, 1_102), (300, 1_103)] {
            let c = &all[from..to];
            let mut k = columns(c);
            let mut buy: Vec<f64> = c.iter().map(|c| c.taker_buy.unwrap_or(-1.0)).collect();
            let last = c.len() - 1;
            for tick in 0..4 {
                let to = k.close[last] * (1.0 + 0.004 * (f64::from(tick) - 1.5));
                k.close[last] = to;
                k.high[last] = k.high[last].max(to);
                k.low[last] = k.low[last].min(to);
                k.volume[last] *= 1.3;
                buy[last] = k.volume[last] * 0.2 * f64::from(tick);
                let others: Vec<Other> = asked.iter().map(|m| Other { market: m, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &buy }).collect();
                let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &buy, others: if tick == 0 { &[] } else { &others } };
                same_live(&mut kept, src, &[], &bars, &format!("{name}, {from}..{} tick {tick}", c.len()));
            }
            // An older bar put right by the exchange.
            k.close[last - 7] *= 1.001;
            let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &buy, others: &[] };
            same_live(&mut kept, src, &[], &bars, &format!("{name}, an older bar changed"));
        }
    }
}

#[test]
fn all_a_script_can_hold_from_bar_to_bar_is_gone_on_with() {
    let all = candles();
    let mut wrong = Vec::new();
    for (what, src) in [
        ("a counter", "state n = 0\nif close > open {\n  n = n + 1\n}\nplot(n, \"N\")"),
        ("a text", "state t = \"\"\nif close > open {\n  t = \"up \" + str(bar, 0)\n}\ntitle(t)\nplot(close, \"C\")"),
        ("a list", "state l = list()\nl.push(close)\nif l.size() > 5 {\n  l.shift()\n}\nplot(l.get(0), \"L\")"),
        ("a line moved", "state l = na\nif bar == 3 {\n  l = line(bar, close, bar, close)\n}\nif bar > 3 {\n  set_xy2(l, bar, close)\n}\nplot(close, \"C\")"),
        ("the past", "x = close * 2\nplot(x[7], \"X\")\nplot(close[300], \"Far\")"),
        ("timeframes", "plot(close(\"4h\"), \"A\")\nplot(high(\"1D\", 1), \"B\")\nplot(volume(\"W\"), \"V\")"),
        ("the last bar", "plot(lastbar - bar, \"L\")\nif islast {\n  label(bar, close, str(close, 2), red)\n}"),
        ("an alert", "up = close > open\nalert(up, \"up \" + str(close, 1))\nplot(close, \"C\", up ? green : red)"),
        ("colours", "pane own\nbackground(close > open ? green : na)\nbarcolor(close > open ? green : red)\ncandles(open, high, low, close, \"K\", close > open ? green : red)"),
        ("a stop on the newest bar", "state n = 0\nfor i = 0 to 9 {\n  n = n + i * close\n}\nplot(n, \"N\")"),
    ] {
        let mut kept = Vec::new();
        let mut ran = 0;
        for to in [400, 401, 402] {
            let mut k = columns(&all[..to]);
            for tick in 1..5 {
                k.close[to - 1] *= 1.0 + 0.003 * f64::from(tick - 2);
                k.high[to - 1] = k.high[to - 1].max(k.close[to - 1]);
                k.low[to - 1] = k.low[to - 1].min(k.close[to - 1]);
                let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
                same_live(&mut kept, src, &[], &bars, what);
                ran += usize::from(run(src, &[], &bars, 2).is_ok());
            }
        }
        if ran != 12 {
            wrong.push(format!("{what}: {:?}", check(src).err()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_chart_s_scripts_are_each_gone_on_with_apart() {
    let k = columns(&candles()[..300]);
    let bars = Bars { time: &k.time, open: &k.open, high: &k.high, low: &k.low, close: &k.close, volume: &k.volume, buy: &[], others: &[] };
    let mut kept = Vec::new();
    // The same script at two settings, and more scripts than are kept.
    for round in 0..3 {
        for len in 2..22 {
            same_live(&mut kept, source("ema"), &[f64::from(len)], &bars, &format!("round {round}, {len}"));
        }
    }
    assert_eq!(kept.len(), 16);
    // One that ends with an error says so every time, and so does one that is not a script.
    same_live(&mut kept, "while 1 {\n  x = 1\n}\nplot(close, \"C\")", &[], &bars, "no end");
    same_live(&mut kept, "while 1 {\n  x = 1\n}\nplot(close, \"C\")", &[], &bars, "no end");
    same_live(&mut kept, "plot(", &[], &bars, "no script");
    let none = Bars { time: &[], open: &[], high: &[], low: &[], close: &[], volume: &[], buy: &[], others: &[] };
    same_live(&mut kept, source("ema"), &[], &none, "no bars");
    let one = Bars { time: &k.time[..1], open: &k.open[..1], high: &k.high[..1], low: &k.low[..1], close: &k.close[..1], volume: &k.volume[..1], buy: &[], others: &[] };
    same_live(&mut kept, source("ema"), &[], &one, "one bar");
}
