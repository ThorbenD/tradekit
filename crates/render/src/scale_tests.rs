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
