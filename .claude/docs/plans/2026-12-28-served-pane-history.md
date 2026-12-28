# Served pane history in one request

Spec: `.claude/docs/specs/2026-12-25-aggregated-market-panes-design.md` §5.7a ("a served pane costs one compact
columnar HTTP request on load and one small top-up per 30 s").

## Finding

The market-boards Phase 2 measurement (2026-12-28) counted four history requests each for open interest, funding,
premium and liquidations on the Day board's 15m chart. The chart loads its history in chunks (`Series.ensure`: a
first screen of 600 bars, then the rest a chunk at a time, 500 ms apart, to the 6,000 bars of the window at rest).
Each chunk moves the chart's first bar back. `Served.cover` and `OpenInterestFeed.follow` keyed their request on
that first bar, so every chunk started the series over: a whole new request from the new first bar.

## Change

- A series says how far back it is loading: `Series.aim`, the most bars `ensure` was asked for. The chart works out
  the oldest bar that makes (`last − aim × interval`, allowing one bar to close while the history loads) and
  hands it to open interest and to the served kinds with the bars. An exhausted series uses its first held bar.
- A served series (`Served`, `OpenInterestFeed`) asks once, from the earlier of the chart's first bar and that
  reach. It tracks completed coverage and asks for the older range on scroll-back. One request runs at a time,
  and failed ranges stay pending until the next poll. The shared OI feed serves both the pane and scripts even
  while its pane folds, and retains the longest reach requested. An OI extension reads the full resulting range
  so venue joins use one server calibration. When an endpoint can return coarser archive rows, the older read
  includes the rest of the UTC day at the seam. Overlapping steps are kept once.
- Ratio and seconds series give no aim: they keep asking from their first bar as before.

## Checks

TDD in `served.test.ts`, `open-interest.test.ts` and `history.test.ts`; deno check/test, build, size. Request count
before and after with the Day and Swing boards' panes on the local server.
