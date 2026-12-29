# Order Blocks Implementation Plan

Implement in the `ThorbenD/order-blocks` worktree, using test-driven development. The [approved design](../specs/2026-12-29-order-blocks-design.md) defines chart behaviour and coverage rules.

## Constraints and review focus

- Use Rust 1.95 and the web and WASM tooling pinned by CI. Keep all committed size limits, including 81.2 kB App JS, 33.6 kB engine worker and 199.9 kB engine WASM.
- Match the feature through the built-in Indicator Picker, saved layouts and the live and replay chart pipelines. Use local verification and commits on the working branch.
- Verify a forming candle cannot create a zone, erase one or confirm a divergence. Verify one confirmed swing cannot create repeated zones.
- Verify a chart coarser than a source omits those zones, along with missing frames and intervals around the replay cursor.
- Check a volume mismatch, a footprint row on a candle edge and delayed responses after a market switch. Zone drawing must survive all three.
- Preserve the current output of `intrapoc(time)` for PVSRA and keep origin data queries out of historical bars and hidden overlays.

## Frost intrabar lookup

Files `crates/frost-script/src/{compile,run,lib}.rs`, `crates/frost-script-wasm/src/lib.rs`, and `web/src/engine/formula-meta.ts`.

- [ ] Add failing native and WASM fixture tests for `intrapoc(start, span_ms)` and `pocmeasured(start, span_ms)`. On the latest bar assert that a missing price requests the exact origin window and returns no price. A measured input returns its price and `true`. A minute-based input returns the estimate and `false`. A repeated, identical lookup requests the window once.
- [ ] Run the targeted Frost tests and verify the new overload fails while the existing PVSRA tests pass.
- [ ] Compile the optional origin lookup in the existing Frost expression path. Limit it to the latest bar and the four supported source windows. At the host boundary, resolve requests against the source candles and the replay cursor. Use the intrabar POC calculation for fallback minutes and clamp the estimate to the origin bounds.
- [ ] Use negative keys for explicit origins alongside minute timestamps in the legacy `inside` and `intra` protocol. Parse requests in `formula-meta.ts` and cover the native-to-worker round trip with WASM tests.

## Origin data feed

Files `web/src/engine/worker.ts`, `web/src/engine/origin-poc.ts`, and `web/src/engine/origin-poc.test.ts`.

- [ ] Add failing fake-feed tests for the highest total buy-plus-sell price row, lowest-price tie break, endpoint choice by duration, the 2% volume check and 1m fallback. Include missing volume, incomplete history, duplicate lookups, and a request that resolves after its market is detached.
- [ ] Implement a lazy `OriginPocFeed` that receives the requested market, origin window and closed-range candle loader. Consult the recorded-market list, query footprint minutes for 15m and hourly footprint history for longer windows, and use the exact half-open origin interval. Group levels at the recorded tick, use the busiest overlapping row, and retain only usable results. Ask `rangeCols` for 1m fallback and page within the window until the data end. Return auxiliary frame columns to the Frost evaluator.
- [ ] Wire the chart worker to create the feed only when a visible script asks. Reuse requests between ticks and cap requests in flight. Drop released windows and ignore late results when the market or timeframe changes. Failed data should never prevent the rest of the overlay from drawing.
- [ ] Run the origin data tests and the web type check. Measure the worker size before adding further integration code.

## Order Blocks study

Files `crates/frost-script/sources/orderblocks.frost`, `crates/frost-script/src/orderblocks_tests.rs`, `crates/frost-script/src/lib.rs`, and `web/src/lib/formula-sources.ts`.

- [ ] Add failing OHLCV fixture tests for the bullish and bearish origin ranges, wick-only breaks, sub-ATR breaks, the six-bar origin window, state transitions and active zone limit. Test all four timeframe switches, the frame close boundary, replay truncation and the fallback label.
- [ ] Write the Frost study. Confirm source pivots and compare displacement with the previous ATR. Track the newest zones per side in bounded lists. Draw the boxes and labels after updating closed-frame state. Keep distinct timeframes identified on overlapping zones. Request POCs on the final chart bar only.
- [ ] Test signal confirmation for regular RSI(14) divergences, a newly confirmed or invalidated zone, overlapping zones, the 60-bar limit and the off toggle. Implement one confirmation mark per direction with an oscillator pane selectable separately through the picker.
- [ ] Register `fx-tradoor.orderblocks` in the built-in Frost catalog with a searchable name, description and settings. Run the Frost tests and verify the normal chart settings and visibility path.

## Verification and commit

- [ ] Run `cargo +1.95 test --workspace --exclude tradoor-wasm --locked` against an isolated PostgreSQL database and the CI shell suites. Run lint and type checks with the repo tooling and note any pre-existing lint failures.
- [ ] Run `RUSTUP_TOOLCHAIN=1.95 ./scripts/build-wasm.sh`. In `web`, run `deno task check`, `deno task test`, `deno task build` and `deno task size`. Retain the actual budget numbers.
- [ ] Open a local preview using Orca Browser. Check picker, settings, visible bullish/bearish zones, timeframe filtering, POC styling/source and a confluence example. Save screenshots in `.claude/sdd/order-blocks/` and state whether preview data were live or fixture-backed.
- [ ] Review the staged diff, keep spec and plan under `.claude/docs/`, and commit with the configured repository identity. Put commit hashes, checks and open findings in `.claude/sdd/order-blocks/report.md`.
