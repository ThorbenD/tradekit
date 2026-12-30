// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

use super::{Bars, FrameBars, Frames, Output, run_frames};

const START: f64 = 1_767_571_200_000.0;
const SPAN: f64 = 900_000.0;

struct Chart {
    time: Vec<f64>,
    cols: [Vec<f64>; 4],
    volume: Vec<f64>,
}

impl Chart {
    fn new(rows: &[[f64; 4]], span: f64, bear: bool) -> Self {
        Self {
            time: (0..rows.len()).map(|i| START + i as f64 * span).collect(),
            cols: std::array::from_fn(|k| {
                rows.iter()
                    .map(|r| {
                        if bear {
                            30.0 - r[[0, 2, 1, 3][k]]
                        } else {
                            r[k]
                        }
                    })
                    .collect()
            }),
            volume: vec![100.0; rows.len()],
        }
    }

    fn bars(&self) -> Bars<'_> {
        let [open, high, low, close] = &self.cols;
        Bars {
            time: &self.time,
            open,
            high,
            low,
            close,
            volume: &self.volume,
            buy: &[],
            others: &[],
        }
    }

    fn frame<'a>(&'a self, timeframe: &'a str) -> FrameBars<'a> {
        let Bars {
            time,
            open,
            high,
            low,
            close,
            volume,
            buy,
            ..
        } = self.bars();
        FrameBars {
            timeframe,
            time,
            open,
            high,
            low,
            close,
            volume,
            buy,
        }
    }
}

fn sample() -> Vec<[f64; 4]> {
    let mut bars = vec![[10.0, 11.0, 9.0, 10.0]; 21];
    bars[16] = [10.0, 13.0, 9.0, 11.0];
    bars[20] = [10.5, 10.6, 9.2, 9.7];
    bars.push([10.0, 14.5, 9.8, 14.0]);
    bars.push([14.0, 14.5, 12.5, 13.0]);
    bars
}

fn run(chart: &Chart, tf: &str, data: &[FrameBars], now: f64, settings: &[f64]) -> Output {
    let source = include_str!("../sources/orderblocks.frost");
    run_frames(
        source,
        settings,
        &chart.bars(),
        &Frames {
            chart: tf,
            now,
            forming: true,
            series: data,
        },
        2,
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn order_blocks_wait_for_the_source_close_and_use_the_opposing_wicks() {
    let values = sample();
    for (bear, low, high) in [(false, 9.2, 10.6), (true, 19.4, 20.8)] {
        let own = Chart::new(&values, SPAN, bear);
        let out = run(&own, "15m", &[], START + 22.5 * SPAN, &[]);
        let [zone] = out.boxes.as_slice() else {
            panic!("one zone: {:?}", out.boxes)
        };
        assert_eq!((zone.x1, zone.y1, zone.y2), (20.0, high, low));

        let lower = Chart::new(&vec![[10.0, 11.0, 9.0, 10.0]; 69], SPAN / 3.0, false);
        let data = [own.frame("15m")];
        assert!(
            run(&lower, "5m", &data, START + 21.9 * SPAN, &[])
                .boxes
                .is_empty()
        );
        let out = run(&lower, "5m", &data, START + 22.0 * SPAN, &[]);
        assert_eq!(out.boxes[0].x1, 60.0);
    }
}

#[test]
fn order_blocks_need_displacement_and_a_close_through_the_swing() {
    for failed in [[10.0, 14.5, 9.8, 12.0], [12.95, 14.5, 12.9, 13.1]] {
        let mut rows = sample();
        rows[21] = failed;
        let chart = Chart::new(&rows, SPAN, false);
        assert!(run(&chart, "15m", &[], f64::INFINITY, &[]).boxes.is_empty());
    }
}

#[test]
fn order_blocks_fade_on_touch_and_close_through_the_far_edge() {
    let mut rows = sample();
    rows.extend([
        [13.0, 13.2, 9.0, 10.0],
        [10.0, 11.8, 9.9, 11.0],
        [11.0, 11.3, 10.4, 10.8],
        [10.8, 11.0, 9.0, 9.1],
        [9.1, 9.8, 9.0, 9.6],
    ]);
    for (end, status) in [(25, "Touched"), (26, "Reacted"), (27, "Retouched")] {
        let chart = Chart::new(&rows[..end], SPAN, false);
        let out = run(&chart, "15m", &[], f64::INFINITY, &[]);
        assert_eq!(out.boxes.len(), 1);
        assert!(
            out.labels[0].text.contains(status),
            "{status}: {:?}",
            out.labels
        );
    }
    let chart = Chart::new(&rows, SPAN, false);
    assert!(run(&chart, "15m", &[], f64::INFINITY, &[]).boxes.is_empty());
}

#[test]
fn order_blocks_use_the_source_switches_and_chart_resolution() {
    let values = sample();
    let fifteen = Chart::new(&values, SPAN, false);
    let hour = Chart::new(&values, 4.0 * SPAN, false);
    let mut four_values = values.clone();
    four_values.resize(23 * 6, [14.0, 14.5, 12.5, 14.0]);
    let four = Chart::new(&four_values, 16.0 * SPAN, false);
    let day = Chart::new(&values, 96.0 * SPAN, false);
    let all = [
        fifteen.frame("15m"),
        hour.frame("1h"),
        four.frame("4h"),
        day.frame("1d"),
    ];
    let chart = Chart::new(&vec![[10.0, 11.0, 9.0, 10.0]; 23 * 6], 16.0 * SPAN, false);
    let labels = |settings: &[f64]| {
        run(&chart, "4h", &all, f64::INFINITY, settings)
            .labels
            .into_iter()
            .map(|l| l.text)
            .collect::<Vec<_>>()
    };
    assert_eq!(labels(&[]), ["1D OB", "4h OB"]);
    assert_eq!(labels(&[1.0, 1.0, 1.0, 0.0]), ["4h OB"]);
}

#[test]
fn order_blocks_keep_the_three_newest_active_origins_on_a_side() {
    let mut rows = sample();
    for k in 0..4 {
        let p = 14.0 + f64::from(k) * 5.0;
        rows.extend([
            [p, p + 2.0, p - 0.3, p + 1.0],
            [p + 1.0, p + 1.5, p + 0.2, p + 1.0],
            [p + 1.0, p + 1.5, p + 0.2, p + 1.0],
            [p + 1.0, p + 1.4, p - 0.2, p + 0.5],
            [p + 0.5, p + 5.1, p + 0.4, p + 5.0],
            [p + 5.0, p + 5.1, p + 4.5, p + 5.0],
        ]);
    }
    let chart = Chart::new(&rows, SPAN, false);
    let out = run(&chart, "15m", &[], f64::INFINITY, &[]);
    assert_eq!(out.boxes.iter().map(|b| b.x1).collect::<Vec<_>>(), [44.0, 38.0, 32.0]);
}

#[test]
fn order_blocks_label_the_poc_source_and_draw_its_own_price() {
    let bars = Chart::new(&sample(), SPAN, false);
    let key = [-(START + 20.0 * SPAN) * 4.0 - 1.0];
    let plain = run(&bars, "15m", &[], f64::INFINITY, &[]);
    assert_eq!(plain.labels[0].text, "15m OB");
    assert!(plain.lines.is_empty());
    for (measured, label) in [(0.0, "15m OB · POC ≈ 10.25"), (1.0, "15m OB · POC 10.25")] {
        let pocs = FrameBars {
            timeframe: "intra",
            time: &key,
            open: &[],
            high: &[10.25],
            low: &[10.25],
            close: &[],
            volume: &[measured],
            buy: &[],
        };
        let out = run(&bars, "15m", &[pocs], f64::INFINITY, &[]);
        assert_eq!(out.labels[0].text, label);
        assert_eq!(
            (out.lines[0].y1, out.lines[0].y2, out.lines[0].style),
            (10.25, 10.25, 1)
        );
    }
}

#[test]
fn order_blocks_mark_only_a_confirmed_divergence_at_an_active_zone() {
    let mut rows = sample();
    rows.extend([
        [13.0, 13.3, 11.9, 12.1],
        [12.1, 12.3, 10.9, 11.0],
        [11.0, 11.2, 10.1, 10.5],
        [10.5, 12.0, 10.4, 11.8],
        [11.8, 12.9, 11.7, 12.7],
        [12.7, 14.0, 12.7, 13.8],
        [13.8, 14.1, 13.6, 14.0],
        [14.0, 14.6, 9.8, 13.5],
        [13.5, 14.0, 12.9, 13.7],
        [13.7, 14.0, 13.0, 13.4],
        [13.4, 14.0, 12.9, 13.5],
    ]);
    let hits = |values: &[[f64; 4]], settings: &[f64]| {
        run(
            &Chart::new(values, SPAN, false),
            "15m",
            &[],
            f64::INFINITY,
            settings,
        )
        .marks[0]
            .hits
            .clone()
    };
    assert!(hits(&rows[..33], &[]).iter().all(|hit| !hit));
    assert_eq!(
        hits(&rows, &[])
            .iter()
            .enumerate()
            .filter_map(|(i, hit)| hit.then_some(i))
            .collect::<Vec<_>>(),
        [33]
    );
    assert!(
        hits(&rows, &[1.0, 1.0, 1.0, 1.0, 1.0, 0.0])
            .iter()
            .all(|hit| !hit)
    );
    rows[30][2] = 9.1;
    assert!(hits(&rows, &[]).iter().all(|hit| !hit));
}
