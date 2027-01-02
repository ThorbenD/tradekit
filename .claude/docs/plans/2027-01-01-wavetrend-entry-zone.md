# Entry zone for the Three-Drives setup: implementation plan

Revised on 2027-01-02 to incorporate the review and the neutral display decision. See the [design](../specs/2027-01-01-wavetrend-entry-zone-design.md).

## 1. Normalize the opened pattern

- Export the scan entry time, trade levels, and limit timing and outcome through the Signal list and record endpoints.
- Use the same entry normalization for list rows, Record › Latest, notifications and deeplinks.
- Cover turn and entry times that differ, a confirmed entry, a touch, a limit fill and a missed limit. Verify the actual Latest row opens a zone.

## 2. Compute time and drawings

- Start on the appropriate scan, touch or fill candle. Apply the server's first-candle and waiting-limit rules.
- Honor recorded expiry and evaluation cutoffs. Use twelve bars only when expiry is missing. Cover the first eligible candle, expired limits and Monday UTC for weekly candles.
- Use one neutral rectangle, a reference price line and a dashed 1:1 line. At equality retain the reference line. Verify both trade directions.
- Show a neutral live R:R at the plot edge during the half-open interval. Dim the text beyond the 1:1 edge.

## 3. Connect the chart

- Keep the implementation lazy. Use the existing history request, refresh according to the last closed candle, and read extremes from the chart's candle stream.
- Hold the earliest hit across pullbacks, equal-count candle rolls and history confirmations. Update the display when the window opens or expires without a price update.
- Frame the first drive and projected window end. Save the persistent geometry only after the history request settles for the selected pattern. An explicit history failure enables the available geometry as a fallback.

## 4. Verify

- Run the Rust workspace and Order Core checks, the WASM build, the Deno type check and tests, the production build and the size budgets.
- In the local Orca browser preview, open recorded long, short, limit-only, missed-limit and Record › Latest rows. Check the narrow viewport and saving the drawings.
- Record evidence in `.claude/sdd/wavetrend-entry-zone/fix-report.md`.
