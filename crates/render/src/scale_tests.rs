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
