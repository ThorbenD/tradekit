# Multi-scale overlay: several scales in one pane, studies moved between panes

Status: draft for Thorben's approval (Phase A). Branch `ThorbenD/multi-scale-overlay` from `origin/main` 34eb061.

## 1. Intent

Thorben: "Velo Aggregated Volume must, as on the Velo screenshots, run on two different scales, e.g. spot
on the right axis and perpetuals on the left, so the two can be overlaid." Then widened: "This should work
generally for most indicators that can show several different things on different scales. TradingView has
this: you can overlay different indicators on different scales, but still in one chart."

So: any line of any study can be pinned to a scale of its pane, and a study can be moved into another pane
(or onto the candles) and keep its own scale there, as TradingView's *Pin to scale* and *Move to pane*.
The Velo volume pane is the first user.

**What Velo does** (screenshots of 2026-12-27, BTCUSDT 15m): `<Velo> Aggregated Volume` (yellow) and
`<Velo> Aggregated Spot Volume` (grey) are two TradingView indicators in one pane. One reads on the right
axis (−400 M … −800 M, tag −231.853 M), the other on a left axis of its own (−40 M … −80 M, tag −53.217 M),
each autoscaled, so the two shapes lie over one another although their sizes differ eightfold. The crosshair
shows a value on each axis.

## 2. Goals

- G1 Per line: *right*, *left* or *no scale* (its own range, no axis), stored in the chart's layout.
- G2 Per study: *own pane* (as today), *on the candles*, or *in the pane of study X*; and back out.
- G3 Each scale autoscales on its own lines; the right one keeps today's manual drag and reset.
- G4 A left axis appears only while some visible line of that pane is on it; its ticks, the last-value tag
  of each of its lines, and the crosshair's value at the left edge, as the right one has.
- G5 Frost scripts declare a line's scale: `plot(x, "Spot", scale = left)` (also `right`, `none`).
- G6 Defaults: Velo volume's two lines on two scales (see Q1); every other study as today.
- G7 Works on a phone (390×844): the settings sheet holds both choices; no drag-and-drop needed.

## 3. Non-goals and anti-goals

- Not: dragging a study between panes with the pointer (TradingView desktop does); the settings sheet does it.
- Not: dragging the left axis or a no-scale range by hand in this round: they autoscale only (a later step).
- Not: more than one left and one right axis per pane (TradingView allows several; nobody asked).
- Anti-goal: an old saved layout looking any different. Nothing stored means today's chart exactly.
- Anti-goal: a change the upstream merge fights: no reshaping of `PaneView` users, no renames.

## 4. How it works today (what the change touches)

- **Panes are groups.** `tradoor_core::studies::Group` (Price, Pct, Stoch, Macd, Atr, Oi, Delta, Cvd,
  Volume, Formula(n)). `Chart::pane_group(study)` picks a study's pane; `layout()` stacks one `PaneView
  { group, plot, scale: PriceScale, over }` a group, in `pane_order` (`set_pane_weights("price:3,fx0:1")`).
  A formula's pane is `Formula(place % 8)`. The one precedent of a study moving into another's pane is
  Stoch RSI into RSI's (`set_pct_apart`, web `pctApart`).
- **One scale a pane.** `fit_panes` and the range of a group take every visible line of its studies
  (`!priced`); lines, histograms, badges, crosshair labels and axis ticks all use `pane.scale`.
- **Per-line settings** travel as `Styles`: `owner/plot=colour,width,off,pattern[,unlisted]` (web
  `lib/study-style.ts`, engine `Styles::parse`, which ignores fields it does not know).
- **Frost to render.** `plot(…, legend =, on_price =)` compile into `PlotSpec`; the wasm runner writes rows
  (`quiet <i>`, `priced <i>`), parsed in `chart.rs` into `FormulaArt.quiet / .priced`.
- **Web.** `ChartPanel` lists studies by the group the engine reports, with pane tools (move pane up/down,
  collapse, maximize, remove); `StudySettings` (lazy chunk) edits each line's colour, width, pattern.

## 5. Design

### 5.1 Scales in a pane
- A pane has a *right* scale (today's `pane.scale`, with manual drag), at most one *left* scale, and one
  *no-scale* range per study that has lines there. Lines on the same left scale share it; a study's
  no-scale lines share one range (a MACD's lines stay comparable among themselves).
- Sides are the screen's: with the price axis set to the left (`axisLeft`), the pane's own axis is on the
  left and "the other side" on the right. Stored as 0 = the pane's own side (default), 1 = the other side,
  2 = no scale; the settings name them *Right*/*Left* by where they are drawn.
- `PaneView` keeps its fields; the extra scales live beside it: `extra: [Option<PriceScale>; 1]`-style
  small struct (left) plus a short list of no-scale ranges keyed by study, so the 60-odd `pane.scale`
  users stay as they are. One helper, `scale_of(pane, study, line) -> &PriceScale`, is used where a study's
  line, histogram, fill, badge or marker is drawn.
- Range: the existing group range is split by scale: the right scale takes the lines on it (as today when
  nothing is pinned elsewhere); the left and each no-scale range take theirs, each with the pane's margins.
  A histogram's zero stays in its own scale's range.

### 5.2 The left axis
- A gutter on the side away from the price axis, as wide as its widest label (compact numbers, `−53.2M`),
  appears when any pane has a visible left-scale line, and then for every pane (one plot width for all, as
  the time axis needs). Panes without left lines leave it empty. See Q2.
- It draws that pane's left ticks, each left line's last-value tag in the line's colour, and the
  crosshair's value on the left scale when the crosshair is in that pane.
- No-scale lines get no ticks; their last-value tag is not drawn (TradingView does the same); their
  values stay in the legend.

### 5.3 Studies moved between panes
- New layout field `studyPanes`: study id → `price` or the id of a study whose pane it joins. Sent to the
  engine as `set_study_panes("rsi:14=price;fx-…=fx-…")` (ids hold no `=` or `;`, as `readStyles` checks).
- `pane_group` resolves it: `price` → Price; a study id → that study's pane (followed at most 4 hops, a
  loop or a missing or hidden host falls back to the study's own pane). Removing the host sends the guest
  home; nothing dangles.
- A guest's lines default to the left scale if no line of that pane is on it yet, else to no scale; any
  line's own setting (5.4) wins. The guest's legend row stands in the host pane's legend.
- In the settings: *Pane* — "Own pane", "On the candles", and each other pane by its first study's name.
  Back to "Own pane" removes the entry.
- The Stoch RSI / RSI precedent stays as it is (`pctApart`); it is not migrated.

### 5.4 Storage, defaults and old layouts
- A line's scale is the sixth field of its style: `colour,width,off,pattern,unlisted,scale`, written only
  when not the study's default (`lib/study-style.ts` writes the empty fields before it). Engines before
  this change read four fields and ignore it: an older page or engine shows today's chart.
- `studyPanes` is optional; absent means every study in its own pane, as now.
- A Frost line's default is what the script says (`scale =`), else right.
- Velo Aggregated Volume: `scale = left` on one line (see Q1), so a new pane and every saved one shows the
  two overlaid at once; the reader can change either line in the settings.

### 5.5 Frost
- `plot(…, scale = right | left | none)`, a word as `style =` is, the same on every bar; `hline` takes it
  too. Compiles into `PlotSpec.scale`; the runner writes `scale <plot> <code>` rows; `chart.rs` reads them
  into `FormulaArt.scales` (parsed next to `priced`). `on_price = true` and `scale = …` together: on the
  candles, on that scale.
- Documented in the language reference (`crates/frost-script/src/lib.rs`) where `on_price` is.

### 5.6 Phone
- Both choices are selects in the settings sheet, which is the phone's way to a study already. Measured at
  390×844: the left gutter, when shown, costs about 45 px of the 390; collapsed panes and the legend keep
  working.

## 6. Budgets
Measured on 34eb061: app js 80.44 / 80.8 kB, engine worker js 33.23 / 33.3 kB, engine wasm 192.79 / 195.5 kB,
frost wasm 122.97 / 123.5 kB. The selects go into the lazy settings chunk; ChartPanel gains only the
`studyPanes` send. The engine wasm has 2.7 kB of room for 5.1–5.3; the worker and frost wasm almost none
(see Q3). Frame budget: one more range pass a pane with pinned lines, nothing for panes without.

## 7. Where it could collide
- Upstream merges: `chart.rs` gains one helper and changes at the study draw, badge, crosshair-label,
  range and layout sites; `PaneView` users are untouched. New tests go to a new file
  (`crates/render/src/scale_tests.rs`), not into `chart.rs`'s test module.
- The main checkout's uncommitted `frost-anchor` changes (not touched) are in `chart.rs` at
  `footprint_drawn` (≈1362), the footprint hit test (≈1449) and the footprint candle loop (≈2779), plus a
  test (≈6995), and in `footprint.rs`. This change does not edit those lines; the nearest edit is the art
  parse at ≈1322–1345, about twenty lines from the first hunk. Expect a clean merge; recheck when it lands.

## 8. Questions for Thorben (Q1–Q3)
- Q1 Velo volume default: perpetuals left and spot right (as in your message), or as on the Velo
  screenshots (perps yellow on the right, spot grey on the left)? Recommendation: as on Velo.
- Q2 The left axis: a real gutter as Velo and TradingView (≈45 px, only while used), or the labels inside
  the plot at the left edge (no width lost, busier)? Recommendation: real gutter.
- Q3 If a budget is overrun by a few hundred bytes (worker js, frost wasm), raise it by the measured amount
  with the reason in the commit? Recommendation: yes, ≤ 0.5 kB each; engine wasm stays under its limit.

## 9. Left to the builder
Label widths, tick density on the left axis, the exact default when two guests want the left scale, and
copy in the settings, within the rules above.

## 10. Noted, not in scope
Velo's two volume lines read negative and falling (−231 M, −53 M): they look cumulative (a CVD-like view of
Velo's indicator), while tradoor's pane shows each bar's volume. Whether to add such a view is a separate
question.

## 10. Decided since (2026-12-27)

- Q1–Q3 as recommended: Velo volume as on Velo (perpetuals yellow on the right, spot grey on a left
  scale of its own); a real left gutter, only while used; a budget may rise by the measured amount, at
  most 0.5 kB each, with the reason in the commit.
- Budgets of Phase B (measured on the branch): engine worker js 33.30 → 33.35 kB (+34 B, the
  `studyPanes` message and `plotX`), heatmap worker js 4.90 → 4.92 kB (+7 B, the heatmap laid out from
  `plotX`), frost script wasm 123.5 → 123.75 kB (+202 B, `scale =` on plot and hline). The engine wasm
  grew by ≈3.8 kB past its limit (the second axis, its scales, studies moved between panes): above the
  0.5 kB allowed, so Thorben's call.
- Later, after this overlay and the market boards are merged, and only once the start is confirmed
  (a short spec and plan of its own, coordinated with the market-boards worker, who owns
  `web/src/workspace/boards.ts`); analysis in the main checkout's `.claude/sdd/velo-vs-standard/report.md`:
  - E1: the four `velo*.frost` scripts fold into the standard indicators: aggregatedfunding,
    aggregatedliquidations and aggregatedvolume get a venue choice with a preset "Velo 8"; velopremium
    becomes `tradoor.aggregatedpremium` "Aggregated Premium". Saved layouts' tokens are migrated on load,
    the old ids kept as aliases for one release.
  - E2 (option i): `funding.rs` stays for the coins outside TRADOOR_OPEN_INTEREST for now.
  - E3: "Velo" leaves the titles; a "Velo 8" preset is offered.
