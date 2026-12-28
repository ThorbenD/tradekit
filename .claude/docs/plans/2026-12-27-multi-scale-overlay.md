# Multi-scale overlay Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Any study line on a right, left or no scale of its pane, and studies moved between panes, with Velo Aggregated Volume's two lines overlaid on two scales.

**Architecture:** The engine keeps one `PaneView` a pane and adds, beside it, a left scale and per-study no-scale ranges; one helper picks a line's scale where studies draw. A line's scale travels as a sixth style field, a study's pane as a new `studyPanes` layout field; Frost scripts declare a line's scale with `scale =`.

**Tech Stack:** Rust (tradoor-render, tradoor-core, frost-script, wasm), SolidJS/Deno web.

**Spec:** `.claude/docs/specs/2026-12-27-multi-scale-overlay-design.md`

## Global Constraints

- Nothing stored means today's chart, pixel for pixel; an engine before this change ignores the new style field.
- No reshaping of `PaneView` users; new render tests in `crates/render/src/scale_tests.rs`.
- Size limits (web/package.json) hold; a raise only per spec Q3, by the measured amount, with the reason in the commit.
- Do not edit the lines the `frost-anchor` work touches (spec §7).
- Commits as `thodre <thorben.dreier@gmx.de>`, no AI attribution; no push.

## Review Focus

- A saved layout from before (no sixth field, no `studyPanes`) renders exactly as on 34eb061.
- `axisLeft` on: the pane's own axis left, the other scale's gutter right, tags and crosshair on the right sides.
- A guest whose host is removed, hidden, or itself a guest of the guest (loop): back in its own pane, no panic.
- A histogram on the left scale keeps its zero in the left range; a no-scale line has no tag and no ticks.
- Phone 390×844: the gutter appears only while used; settings selects reachable; collapsed and maximized panes keep working.

---

### Task 1: Frost `scale =`

**Files:** Modify `crates/frost-script/src/compile.rs`, `crates/frost-script/src/lib.rs`, `crates/frost-script/src/run.rs`, `crates/frost-script-wasm/src/lib.rs`; Test `crates/frost-script/src/tests.rs`.

**Interfaces:** Produces `PlotSpec.scale: u8` (0 own side, 1 other side, 2 none) and the runner row `scale <plot index> <code>` for plots with a code other than 0.

- [ ] Test `a_line_names_its_scale`: `plot(close, "A", scale = left)` → scale 1; `scale = none` → 2; default 0; `hline(1, scale = left)` → 1; `scale = sideways` is an error naming right, left or none; a per-bar expression is an error.
- [ ] Run it: FAIL (unknown argument `scale`).
- [ ] Add `scale` to the `plot` and `hline` specs, a `PLOT_SCALES` word table as `PLOT_STYLES`, and the field; emit the row in the wasm table.
- [ ] Run `cargo test -p frost-script`: PASS.
- [ ] Commit "A Frost line names its scale: right, left or none".

### Task 2: Lines on their scales in one pane

**Files:** Modify `crates/render/src/chart.rs`, `crates/core/src/studies.rs`; Create `crates/render/src/scale_tests.rs`.

**Interfaces:** Consumes Task 1's row. Produces `FormulaArt.scales: Vec<(&'static str, u8)>`, `PlotStyle.scale: Option<u8>` (sixth style field), `Chart::line_scale(study, key) -> u8` (style, else script, else 0), and per pane the left `PriceScale` and no-scale ranges, used by one `scale_of(pane_index, study, key) -> PriceScale`.

- [ ] Tests: `a_pinned_line_takes_a_range_of_its_own` (two lines, 1e9 and 1e7 apart in size, the second on the left: each spans its scale's height within the margins); `nothing_pinned_draws_as_before` (frame identical to the same chart without the change's inputs); `a_left_histogram_keeps_its_zero`; `the_style_field_overrides_the_script` (style `,,,,,0` puts a `scale = left` line back right).
- [ ] Run: FAIL.
- [ ] Parse the sixth field and the `scale` rows; split the group range by scale; draw lines, histograms, fills and markers of a study through `scale_of`.
- [ ] Run `cargo test -p tradoor-render`: PASS.
- [ ] Commit "Lines of one pane on scales of their own".

### Task 3: The left axis

**Files:** Modify `crates/render/src/chart.rs`; Test `crates/render/src/scale_tests.rs`.

**Interfaces:** Consumes Task 2's scales. Produces `Chart::left_axis_width() -> f32` (0 when no pane has a visible left line) and `Zone::OtherAxis(usize)` for hit-testing only (no drag).

- [ ] Tests: `the_left_axis_appears_while_used` (width 0 without left lines, > 0 with, back to 0 when the line is hidden); `left_ticks_tags_and_crosshair_read_the_left_scale` (a tick label and the tag of the left line in the left gutter, the crosshair's left value is `scale.price(y)` of the left scale); `with_the_axis_left_the_other_side_is_right`.
- [ ] Run: FAIL.
- [ ] Reserve the gutter in `layout()` (plot x after it; mirrored by the existing `swap_sides` when `axisLeft`), draw ticks, tags, crosshair value.
- [ ] Run `cargo test -p tradoor-render`: PASS; time a 3-pane frame before and after, record it in the commit.
- [ ] Commit "A left axis for the lines pinned to it".

### Task 4: Studies moved between panes

**Files:** Modify `crates/render/src/chart.rs`, `crates/wasm/src/lib.rs`; Test `crates/render/src/scale_tests.rs`.

**Interfaces:** Produces `Chart::set_study_panes(raw: &str)` (`id=price|hostId;…`) and wasm `set_study_panes`; the study list the web reads reports the resolved group.

- [ ] Tests: `a_study_joins_another_s_pane_on_a_scale_of_its_own` (RSI into a formula's pane: one pane fewer, RSI's lines on the left scale); `onto_the_candles`; `a_removed_or_hidden_host_sends_the_guest_home`; `a_loop_falls_back_to_own_panes`; `a_second_guest_takes_no_scale`.
- [ ] Run: FAIL.
- [ ] Resolve in `pane_group` (≤ 4 hops), default guest scales as the spec says.
- [ ] Run `cargo test -p tradoor-render -p tradoor-wasm`: PASS.
- [ ] Commit "A study moves into another's pane, or onto the candles".

### Task 5: Web: storage and settings

**Files:** Modify `web/src/lib/study-style.ts`, `web/src/workspace/model.ts`, `web/src/engine/protocol.ts`, `web/src/engine/worker.ts`, `web/src/panels/ChartPanel.tsx`, `web/src/components/StudySettings.tsx`; Tests `web/src/lib/study-style.test.ts`, `web/src/workspace/model.test.ts`.

**Interfaces:** Consumes Task 4's wasm call. Produces `PlotStyle.scale?: '0' | '1' | '2'`, `ChartPanelState.studyPanes?: Record<string, string>`, the `studyPanes` message.

- [ ] Tests: `withPlot` writes `,,,,,1` and reads it back, keeps `unlisted`, drops the entry at defaults; an old style string reads with no scale; `readPanel` keeps valid `studyPanes`, drops entries whose ids fail the key pattern, and a layout without it has none; removing a study drops it as guest and as host.
- [ ] Run `deno task test`: FAIL.
- [ ] Implement; in the settings a *Scale* select per line (Right/Left/No scale, named by side) and a *Pane* select (Own pane, On the candles, each other pane by its first study's name).
- [ ] Run `deno task check && deno task test`: PASS.
- [ ] Commit "Settings pin a line to a scale and move a study to another pane".

### Task 6: Velo volume, docs, budgets, browser check

**Files:** Modify `crates/frost-script/sources/velovolume.frost`, the language reference in `crates/frost-script/src/lib.rs` (where `on_price` is documented); Test `crates/frost-script/src/tests.rs`.

- [ ] Test `velo_volume_overlays_its_two_lines_on_two_scales`: the script compiles with one line `scale = left` per Q1.
- [ ] Run: FAIL; set the default; PASS.
- [ ] `cargo test --workspace`; `deno task check`, `deno task test`, `deno task build`, `deno task size`: all green within the limits (or Q3's raise).
- [ ] Browser check against a local server, desktop and 390×844: Velo volume overlaid, RSI moved onto the candles and back, axisLeft on; screenshots to `.claude/docs/velo-reference/screens/multi-scale/`.
- [ ] Commit "Velo volume: perpetuals and spot overlaid on two scales".

## Final

Whole-branch review against the spec and the Review Focus; fix Critical and Important findings test-first.
