# Entry zone for the Three-Drives setup

Date: 2027-01-01 · Approved by Thorben on 2027-01-01 (short design, approach 1).

## Why

A Three-Drives pattern opened from the Signal panel draws its take-profits and stop as rays from the entry bar, but not the entry itself. Thorben cannot see where the entry was meant to be, or whether he is already too late to take it. The pattern usually sits on a chart with WaveTrend below, which is why the task was first named after WaveTrend; the setup with SL and TP1–TP3 is the Signal panel's Three-Drives setup (`patternParts` in `web/src/panels/ChartPanel.tsx`, levels from `drives::levels` in `bins/server/src/drives.rs`).

## Goals

- A box on the chart that marks the entry window: where the ideal entry is, and until when and down to which price an entry still makes sense.
- Green at the ideal level, turning yellow as the entry gets worse.
- The current risk:reward to TP2 as a coloured number at the box while the window is open.

## Non-goals

- A hit probability learned from past signals. It is a separate project; the design only leaves room beside the R:R number for a later label such as `· 62 %`.
- Any change to the server's rules, the record, the replays or Telegram alerts.
- New SL/TP logic for WaveTrend.

## Anti-goals

- A busy chart: no borders around each band, no second gradient direction, no extra toggle.
- A box whose edges disagree with how the record scores the trade: the limit's two days, TP1 and SL come from the same data the record uses.

## Behaviour

**When.** Every opened Three-Drives pattern that carries levels (TP1–TP3, SL), an entry bar and an entry price: live signals, ended rows from the record, limit-only rows and touches at the line. Desktop and phone alike, because it is drawn as ordinary chart drawings. No switch of its own: it comes and goes with the pattern. *Keep* saves the bands with the rest of the pattern; the R:R number is not saved.

**Time.** From the entry bar to the end of the limit's two days (`limit.until`; without a limit, entry + 12 bars of the pattern's timeframe), or earlier at the close of the first bar after the entry that reaches TP1 or the SL; a live price already past TP1 or the SL ends it at the close of the bar under way. It is drawn up to its planned end even where that end lies in the future, so the right edge shows until when an entry is still acceptable.

**Price.**
- The ideal edge is the better of the entry price and the limit: for a short the higher one, for a long the lower one. A touch has no limit; its ideal is the touch price.
- The acceptable edge is where R:R to TP2 falls to 1:1, which is exactly the midpoint between the SL and TP2.
- If the ideal edge is already worse than that midpoint, no box is drawn.

**Look.** Six stacked, faintly filled bands from green (`#089981`) at the ideal edge to yellow (`#ffc247`) at the acceptable edge, no borders. Only the ideal edge gets a thin line with a price label; it replaces today's yellow *Limit* line.

**R:R number.** Only while the window is open (now is before its right edge and it has not ended early): at the height of the current price, at the box's left edge on a faint dark backing (changed during the visual check from the right edge, which usually lies ahead out of view, and from the live candle, where the chart's edge cut it off), e.g. `R:R 1.8`, measured to TP2 (reward to TP2 over risk to SL from the current price). Its colour is the band the price is in; above the ideal edge green, past the acceptable edge grey. When the price is on the wrong side of the SL or TP2 no number is shown.

## Approaches

1. **Stacked existing rectangles, in the browser** (chosen). Built next to `patternParts`, from a small pure module with tests. No change to the chart engine, whose WASM is at 209.46 of 210 kB; *Keep* saves the bands like any drawing. The gradient is stepped, which at low opacity hardly shows.
2. A real gradient fill in the Rust renderer: smooth, but touches the renderer, the drawing format and the server's validation, and would almost certainly break the engine's size limit.
3. The server computes the zone and sends it: one source of truth with the record, but a rules version bump and new replays for something that only displays; drawing stays in the browser anyway.

## As built

- `web/src/lib/entry-zone.ts` works out the window and its drawings; it loads with the first pattern shown, to keep the app's main script under its 100 kB limit. `web/src/lib/pattern-entry.ts` finds the entry price.

## Left to the builder

- Module layout, names and the exact band alphas.
- How the chart's bars reach the zone for the early end at TP1/SL and for the current price.
- Passing the entry price into `ShownPattern` (the signal's `entry`, the limit's price or fill, a touch's `touchPrice`).
