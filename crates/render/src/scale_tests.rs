// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

//! Several scales in one pane: a line on the other side's axis, or on a range of its own.

use super::tests::chart;
use super::*;

const NOW: i64 = 1_800_000_000_000;

/// A script of two lines in a pane of its own, the second `big / 100` the size of the first;
/// `rows` adds rows to the script's description, such as `scale\t1\t1`.
fn two_lines(c: &mut Chart, rows: &str, histogram: bool) {
    let n = c.candles().len();
    let mut values: Vec<f64> = (0..n).map(|i| 1e9 + i as f64 * 1e6).collect();
    values.extend((0..n).map(|i| 5e6 + i as f64 * 1e4));
    let second = if histogram { "histogram" } else { "line" };
    let meta = format!("pane\t1\nplot\tline\t694354943\t15\t0\t0\t0\tPerps\nplot\t{second}\t4038659071\t15\t0\t0\t0\tSpot\n{rows}");
    c.set_formula("fx-two:1", "Two", &meta, &values, false);
    c.render(NOW);
}

fn own_pane(c: &Chart) -> PaneView {
    *c.panes.iter().find(|p| p.group == Group::Formula(0)).expect("its own pane")
}

/// The script's study index among those shown, as the layout counts them.
fn index(c: &Chart) -> usize {
    c.visible_studies().find(|(_, s)| s.id == "fx-two:1").map(|(i, _)| i).expect("shown")
}

#[test]
fn a_pinned_line_takes_a_range_of_its_own() {
    let mut c = chart();
    two_lines(&mut c, "scale\t1\t1\n", false);
    let pane = own_pane(&c);
    let study = c.visible_studies().find(|(_, s)| s.id == "fx-two:1").map(|(_, s)| s.clone()).unwrap();
    assert_eq!((c.line_scale(&study, "p0"), c.line_scale(&study, "p1")), (0, 1));
    let left = c.pinned_scale(pane.group, index(&c), "p1").expect("a scale of its own");
    let (i0, i1) = c.visible_indices(0.0);
    let spot = &study.lines[1].values;
    let (lo, hi) = spot[i0..=i1.min(spot.len() - 1)].iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(*v), h.max(*v)));
    let (top, bottom) = (pane.plot.y as f64, (pane.plot.y + pane.plot.h) as f64);
    let h = bottom - top;
    assert!((left.y(hi) - (top + h * pane.scale.margins.0)).abs() < 1.0, "the spot line's high at its scale's top");
    assert!((left.y(lo) - (bottom - h * pane.scale.margins.1)).abs() < 1.0, "and its low at the foot");
    assert!(pane.scale.price(bottom) > 5e8, "the right scale holds the perps alone: {}", pane.scale.price(bottom));
    assert!(c.pinned_scale(pane.group, index(&c), "p0").is_none(), "the perps on the pane's own");
}

#[test]
fn nothing_pinned_draws_as_before() {
    let mut c = chart();
    two_lines(&mut c, "", false);
    let pane = own_pane(&c);
    assert!(c.pins.is_empty());
    assert!(pane.scale.price((pane.plot.y + pane.plot.h) as f64) < 6e6, "one scale holds both lines");
}

#[test]
fn a_left_histogram_keeps_its_zero() {
    let mut c = chart();
    two_lines(&mut c, "scale\t1\t1\n", true);
    let pane = own_pane(&c);
    let left = c.pinned_scale(pane.group, index(&c), "p1").expect("its scale");
    assert!(left.price((pane.plot.y + pane.plot.h) as f64) <= 0.0, "zero in its range");
}

#[test]
fn the_style_field_overrides_the_script() {
    let mut c = chart();
    two_lines(&mut c, "scale\t1\t1\n", false);
    c.set_styles("fx-two:1/p1=,,,,,0;fx-two:1/p0=#ff0000,2,,1,,2");
    c.render(NOW);
    let pane = own_pane(&c);
    assert!(c.pinned_scale(pane.group, index(&c), "p1").is_none(), "the reader's choice before the script's");
    let free = c.pinned_scale(pane.group, index(&c), "p0").expect("a range of its own, no axis");
    assert!(free.price(pane.plot.y as f64 + 1.0) > 1e9, "the perps' own range");
    assert_eq!(c.styles.of("fx-two:1", "p0").color, Color::parse("#ff0000"), "the fields before it still read");
}

#[test]
fn a_hidden_pinned_line_leaves_no_scale() {
    let mut c = chart();
    two_lines(&mut c, "scale\t1\t1\n", false);
    c.set_styles("fx-two:1/p1=,,1");
    c.render(NOW);
    assert!(c.pins.is_empty());
}

#[test]
fn the_left_axis_appears_while_used() {
    let mut c = chart();
    let full = c.plot_width();
    two_lines(&mut c, "", false);
    assert_eq!(c.other_width, 0.0, "nothing on the other side: no gutter");
    assert_eq!(c.plot_width(), full);
    two_lines(&mut c, "scale\t1\t1\n", false);
    assert!(c.other_width > 30.0 && c.other_width < 80.0, "a gutter: {}", c.other_width);
    assert!((c.plot_width() - (full - c.other_width)).abs() < 0.5, "the plot narrower by it");
    c.set_styles("fx-two:1/p1=,,1");
    c.render(NOW);
    assert_eq!(c.other_width, 0.0, "the line hidden, the gutter gone");
    two_lines(&mut c, "scale\t1\t2\n", false);
    assert_eq!(c.other_width, 0.0, "a line on no scale has no axis");
}

#[test]
fn left_ticks_tags_and_crosshair_read_the_left_scale() {
    let mut c = chart();
    two_lines(&mut c, "scale\t1\t1\n", false);
    let pane = own_pane(&c);
    let gutter = c.other_width;
    assert!((c.chart_x(gutter + 10.0) - 10.0).abs() < 1e-3, "the plot starts after the gutter");
    assert!((c.page_x(10.0) - (gutter + 10.0)).abs() < 1e-3);
    let frame = c.render(NOW).clone();
    let in_gutter: Vec<&str> = frame.texts.iter().filter(|t| t.x < gutter && t.y > pane.plot.y && t.y < pane.plot.bottom()).map(|t| t.text.as_str()).collect();
    let last = 5e6 + (c.candles().len() - 1) as f64 * 1e4;
    let tag = c.format_value(Group::Formula(0), last);
    assert!(in_gutter.contains(&tag.as_str()), "the spot line's tag {tag} in the left gutter: {in_gutter:?}");
    assert!(in_gutter.len() >= 3, "and ticks beside it: {in_gutter:?}");
    let y = pane.plot.y + pane.plot.h / 2.0;
    c.pointer_move(c.chart_x(gutter + 200.0), y);
    let frame = c.render(NOW).clone();
    let left = c.pinned_scale(pane.group, index(&c), "p1").unwrap();
    let want = c.format_value(Group::Formula(0), left.price(f64::from(y)));
    assert!(frame.texts.iter().any(|t| t.x < gutter && t.text == want), "the crosshair's value on the left scale: {want}");
    let right = c.format_value(Group::Formula(0), pane.scale.price(f64::from(y)));
    assert!(frame.texts.iter().any(|t| t.x > c.page_x(c.plot_width()) && t.text == right), "and on the right one: {right}");
}

#[test]
fn pinned_labels_honour_the_chart_and_study_switches() {
    let mut c = chart();
    two_lines(&mut c, "scale\t1\t1\n", false);
    let tag = c.format_value(Group::Formula(0), 5e6 + (c.candles().len() - 1) as f64 * 1e4);
    for (style, visible) in [("chart/pinnedValues=,1,1", false), ("chart/pinnedValues=,1,1;fx-two:1/values=1", true), ("fx-two:1/values=0", false)] {
        c.set_styles(style);
        let gutter = c.other_width;
        assert_eq!(c.render(NOW).texts.iter().any(|t| t.x < gutter && t.text == tag), visible, "{style}");
    }
}

#[test]
fn with_the_axis_left_the_other_side_is_right() {
    let mut c = chart();
    c.set_axis_left(true);
    two_lines(&mut c, "scale\t1\t1\n", false);
    let pane = own_pane(&c);
    let (gutter, width) = (c.other_width, c.width);
    let frame = c.render(NOW).clone();
    let last = 5e6 + (c.candles().len() - 1) as f64 * 1e4;
    let tag = c.format_value(Group::Formula(0), last);
    assert!(frame.texts.iter().any(|t| t.x > width - gutter && t.text == tag && t.y > pane.plot.y), "the spot tag at the right edge");
    assert!((c.chart_x(c.axis_width + 10.0) - 10.0).abs() < 1e-3, "the plot after the price axis");
    assert!((c.page_x(c.plot_width() + c.axis_width + 3.0) - (width - gutter + 3.0)).abs() < 1e-3, "the gutter at the right");
}

#[test]
fn the_gutter_is_no_price_axis_to_drag() {
    let mut c = chart();
    two_lines(&mut c, "scale\t1\t1\n", false);
    let pane = own_pane(&c);
    let x = c.chart_x(5.0);
    assert_eq!(c.zone(x, pane.plot.y + 20.0), Zone::Outside);
}

/// The study of `id` among those shown: its index and itself.
fn shown<'a>(c: &'a Chart, id: &str) -> (usize, &'a ComputedStudy) {
    c.visible_studies().find(|(_, s)| s.id == id).expect("shown")
}

#[test]
fn a_study_joins_another_s_pane_on_a_scale_of_its_own() {
    let mut c = chart();
    c.set_studies("rsi:14");
    two_lines(&mut c, "", false);
    let alone = c.panes.len();
    c.set_study_panes("rsi:14=fx-two:1");
    c.render(NOW);
    assert_eq!(c.panes.len(), alone - 1, "RSI's pane folded into the script's");
    let (i, rsi) = shown(&c, "rsi:14");
    assert_eq!(c.pane_group(rsi), Group::Formula(0));
    let key = rsi.lines[0].key;
    assert_eq!(c.line_scale(rsi, key), 1, "on the free left scale");
    let left = c.pinned(Group::Formula(0), i, 1).expect("its scale");
    let pane = own_pane(&c);
    let h = f64::from(pane.plot.h);
    let (top, foot) = (f64::from(pane.plot.y) + h * pane.scale.margins.0, f64::from(pane.plot.bottom()) - h * pane.scale.margins.1);
    assert!((left.price(top) - 100.0).abs() < 0.5 && left.price(foot).abs() < 0.5, "RSI keeps 0 to 100");
    assert!(c.studies_meta().iter().any(|m| m.id == "rsi:14" && m.group == "fx0"), "its legend row in the host's pane");
    c.set_study_panes("");
    c.render(NOW);
    assert_eq!(c.panes.len(), alone, "and back out");
}

#[test]
fn onto_the_candles() {
    let mut c = chart();
    c.set_studies("rsi:14");
    c.render(NOW);
    c.set_study_panes("rsi:14=price");
    c.render(NOW);
    assert_eq!(c.panes.len(), 1);
    let (_, rsi) = shown(&c, "rsi:14");
    assert_eq!((c.pane_group(rsi), c.line_scale(rsi, rsi.lines[0].key)), (Group::Price, 1));
    assert!(c.other_width > 0.0, "on a left axis of its own");
    let price = c.panes[0].scale;
    assert!(price.price(c.panes[0].plot.bottom() as f64) > 50.0, "the candles' scale holds no RSI: {}", price.price(c.panes[0].plot.bottom() as f64));
}

#[test]
fn a_removed_or_hidden_host_sends_the_guest_home() {
    let mut c = chart();
    c.set_studies("rsi:14");
    two_lines(&mut c, "", false);
    c.set_study_panes("rsi:14=fx-two:1");
    c.set_hidden("fx-two:1");
    c.render(NOW);
    let (_, rsi) = shown(&c, "rsi:14");
    assert_eq!((c.pane_group(rsi), c.line_scale(rsi, rsi.lines[0].key)), (Group::Pct, 0), "home, on its own scale");
    c.set_hidden("");
    c.set_study_panes("rsi:14=fx-gone:3");
    c.render(NOW);
    let (_, rsi) = shown(&c, "rsi:14");
    assert_eq!(c.pane_group(rsi), Group::Pct);
}

#[test]
fn a_loop_falls_back_to_own_panes() {
    let mut c = chart();
    c.set_studies("rsi:14,atr:14");
    c.set_study_panes("rsi:14=atr:14;atr:14=rsi:14");
    c.render(NOW);
    let (_, rsi) = shown(&c, "rsi:14");
    let (_, macd) = shown(&c, "atr:14");
    assert_eq!((c.pane_group(rsi), c.pane_group(macd)), (Group::Pct, Group::Atr));
}

#[test]
fn a_second_guest_takes_no_scale() {
    let mut c = chart();
    c.set_studies("rsi:14,atr:14");
    two_lines(&mut c, "", false);
    c.set_study_panes("rsi:14=fx-two:1;atr:14=fx-two:1");
    c.render(NOW);
    let (_, rsi) = shown(&c, "rsi:14");
    let (_, macd) = shown(&c, "atr:14");
    assert_eq!((c.line_scale(rsi, rsi.lines[0].key), c.line_scale(macd, macd.lines[0].key)), (1, 2));
    assert!(c.studies_meta().iter().filter(|m| m.group == "fx0").count() == 3);
}

#[test]
fn a_guest_follows_its_host_where_the_host_went() {
    let mut c = chart();
    c.set_studies("rsi:14,atr:14");
    c.set_study_panes("atr:14=rsi:14;rsi:14=price");
    c.render(NOW);
    let (_, macd) = shown(&c, "atr:14");
    assert_eq!(c.pane_group(macd), Group::Price, "into the pane its host is in");
}

#[test]
fn a_guest_s_candles_go_on_its_scale() {
    let mut c = chart();
    let first = c.candles()[0].open_time;
    let steps: Vec<(i64, [f64; 4])> = (0..520).map(|i| (first + i * 3_600_000, [1000.0 + i as f64, 1010.0 + i as f64, 990.0, 1005.0 + i as f64])).collect();
    c.set_open_interest(steps);
    c.set_studies("oi:255:1:0");
    c.render(NOW);
    c.set_study_panes("oi:255:1:0=price");
    c.render(NOW);
    let (i, oi) = shown(&c, "oi:255:1:0");
    assert!(!oi.candles.is_empty(), "open interest as candles");
    let price = c.panes[0];
    assert!(price.scale.price(price.plot.y as f64) < 500.0, "the price scale holds no open interest: {}", price.scale.price(price.plot.y as f64));
    let own = c.candle_scale(price.group, i, oi);
    let pinned = c.pinned(price.group, i, 1).expect("the open interest's own scale");
    assert_eq!(own.price(price.plot.y as f64), pinned.price(price.plot.y as f64), "the candles drawn on it");
    let (i0, i1) = c.visible_indices(0.0);
    let highs = oi.candles[i0..=i1.min(oi.candles.len() - 1)].iter().flatten().map(|b| b[1]).fold(f64::NEG_INFINITY, f64::max);
    assert!(pinned.price(price.plot.y as f64) >= highs, "its range holds the candles' highs");
    // At home, on the pane's own scale as before.
    c.set_study_panes("");
    c.render(NOW);
    let (i, oi) = shown(&c, "oi:255:1:0");
    let home = *c.panes.iter().find(|p| p.group == oi.group).expect("its pane");
    assert_eq!(c.candle_scale(home.group, i, oi).price(home.plot.y as f64), home.scale.price(home.plot.y as f64));
}

#[test]
fn rsi_keeps_its_guides_away_from_home() {
    let mut c = chart();
    c.set_studies("rsi:14");
    c.render(NOW);
    let home = c.guides();
    assert_eq!(home.len(), 2, "one pair in its own pane");
    c.set_study_panes("rsi:14=price");
    c.render(NOW);
    let away = c.guides();
    assert_eq!(away.len(), 2, "one pair on the candles too");
    let (plot, scale) = (c.panes[away[0].pane].plot, away[0].scale);
    assert_eq!(plot, c.panes[0].plot, "in the price pane");
    let (i, _) = shown(&c, "rsi:14");
    let left = c.pinned(Group::Price, i, 1).expect("RSI's scale");
    assert_eq!(scale.y(80.0), left.y(80.0), "at 80 on RSI's own scale");
}

#[test]
fn what_a_guest_draws_beside_its_lines_goes_on_its_scale() {
    let mut c = chart();
    c.set_studies("cvd");
    c.render(NOW);
    let id = c.visible_studies().find(|(_, s)| s.kind == StudyKind::Cvd).map(|(_, s)| s.id.clone()).expect("CVD shown");
    let (i, cvd) = shown(&c, &id);
    let home = *c.panes.iter().find(|p| p.group == cvd.group).expect("its pane");
    assert_eq!(c.study_view(&home, i, cvd).scale.y(0.0), home.scale.y(0.0), "at home, its pane's own");
    c.set_study_panes(&format!("{id}=price"));
    c.render(NOW);
    let (i, cvd) = shown(&c, &id);
    let price = c.panes[0];
    let own = c.pinned(Group::Price, i, 1).expect("CVD's scale on the candles");
    assert_eq!(c.study_view(&price, i, cvd).scale.y(0.0), own.y(0.0), "its zero line on its own scale");
    assert_eq!(c.study_view(&price, i, cvd).plot, price.plot);
}
