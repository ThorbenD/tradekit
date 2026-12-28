# Market-state boards Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Two boards, Swing BTC (1D/4h) and Day BTC (15m/5m/1h), each opened as a desktop of its own. They show
the agreed indicator set with a state strip that answers Regime, Driver, Zones and Timing. They work on an
iPhone, and they are backed by new served data: server CVD spot/perp, Deribit DVOL and dated-futures basis.

**Architecture:** Boards are layout presets in a new `web/src/workspace/boards.ts`, applied to a *new* desktop.
The state strip and the new levels are Frost built-ins. CVD split, DVOL and basis are server recorders with
served kinds, following the aggregated-panes pattern: one request on load, a 30 s top-up, aggregation on the
server.

**Tech Stack:** TypeScript/SolidJS (web, Deno tests), Frost Script (`tradoor-frost-script`), Rust (axum,
tokio-postgres) in `tradoor-server` and `tradoor-core`, PostgreSQL 18.

**Spec:** `.claude/docs/specs/2026-12-27-market-boards-design.md` (and, for budgets and served-kind rules,
`.claude/docs/specs/2026-12-25-aggregated-market-panes-design.md` §5.4, §5.7a, §5.7b)

## Global Constraints

- Base: `ThorbenD/aggregated-panes`. Do not merge or push. Do not touch the main checkout or
  `/Users/thorben.dreier/dev/projects/tradoor/aggregated-panes`. Nothing on the Pi.
- Boards add a desktop and never replace the one on screen. With 10 desktops in use, the menu asks first.
- All board charts on the green link, default `binance-perp:BTCUSDT`. Sync: symbol on, crosshair on, interval off, time off.
- OI on boards always explicit VELO8: token `oi:x255…`, Coins, Candles.
- Funding: Swing per 8 h average; Day per 1 h close.
- State strip rules and defaults exactly as spec §5.4, each threshold an input. Label: "Our rules, not tested for profit."
- Phone (390×844): price pane ≥ 55 % of chart height. Open panes: CVD split and OI (Phase 1: OI and funding). Every other pane folded. Heatmap and footprint off, VRVP width 18 %.
- Budgets (spec §5.7):
  - Phone: ≤ +15 % frame time, ≤ +40 MB heap, ≤ 15 first-load requests against a bare chart.
  - Desktop board: ≤ 35 first-load requests, idle CPU ≤ 1.2× Classic, no market streams beyond the charts' own tickers and the served kinds.
  - Pi, all new recorders together: < 0.5 % of one core, < 10 MB RSS, < 10 exchange requests a minute, DB ≈ 1 MB/day, archive ≤ 0.5 MB/day.
- New tables are created by their module with `CREATE TABLE IF NOT EXISTS`, never in `migrations/` (aggregated-panes spec §5.7b).
- Upstream files are touched only for registration lines, plus `flow.rs` (aggregate writer), `MobileShell.tsx`/`ChartPanel.tsx` (phone fold) and the SVP option in `crates/core`.
- Commits use Thorben's git identity (`thodre`) with no AI attribution of any kind: no Co-Authored-By, no "Generated with", no tool names.
- Test commands:
  - `cd web && deno test --quiet --allow-read=src/wasm src/<file>.test.ts`
  - `cd web && npm run check`
  - `cargo test -p tradoor-frost-script <filter>`
  - `cargo test -p tradoor-server <filter>`
  - `cargo test -p tradoor-core <filter>`
- Browser checks in the Orca browser on a local preview (`compose.local.yml`). Say each time that a local preview was checked.
- Questions about behaviour or design go to Thorben directly, in German, short, with a recommendation.

## Review Focus

1. A board applied while 10 desktops exist → the menu asks and changes nothing on "cancel". Pinned in Task 1.1.
2. The ticker changed on a board to a coin the server does not record (e.g. PEPE) → served panes are empty with their "not recorded" legend; the strip shows "—" for Driver instead of a wrong word. Pinned in Task 2.3.
3. A served series with gaps (venue count below the selected count, or no CVD before the recording start) → the strip computes over present bars only and says "since <date>". It never reads a gap as zero. Pinned in Task 2.3 and Task 3.2.
4. The basis front contract with < 7 days left, or an expiry in the past → the roll to the next contract; no division by ≤ 0 days, no `inf`. Pinned in Task 4.2.
5. The phone fold must not leak into the desktop layout: folding on the phone leaves `paneShut` in the saved workspace unchanged. Pinned in Task 1.2.

---

## Phase 1 — Boards with what exists

**Acceptance (phase):**
- Both boards open as new desktops with the panes of spec §5.2/§5.3, minus `cvdsplit`, `volbasis`, `htflevels`, naked POCs and the strip (not shown empty).
- The phone layout follows §5.5.
- The Velo view picker entry works.
- Budgets of §5.7 are measured and recorded in `.claude/docs/market-boards/results.md`. The desktop budget is within limit, or Thorben accepted a written deviation.

### Task 1.1: `boards.ts` with Swing BTC and Day BTC, applied to a new desktop

**Files:**
- Create: `web/src/workspace/boards.ts`, `web/src/workspace/boards.test.ts`
- Modify: `web/src/components/LayoutsMenu.tsx` (a "Boards" heading and two entries; registration only)

**Interfaces:**
- Produces: `export const BOARDS: readonly LayoutPreset[]` (ids `swing-btc`, `day-btc`; `LayoutPreset` from `presets.ts`) and `export function openBoard(doc: WorkspaceDoc, board: LayoutPreset): { doc: WorkspaceDoc; desktop: string } | 'full'` — it adds a desktop named `board.name`, makes it active and leaves every other desktop byte-identical.

- [ ] **Step 1: Failing tests** in `boards.test.ts`:
  - `opening a board adds a desktop and keeps the others`: the desktop count is +1, the earlier desktops' `root`/`panels` are deep-equal, and the new desktop's name is `Swing BTC`.
  - `swing board charts`: two charts, timeframes `['1d','4h']`, both `link: 'green'`; the 1D `studies` contains `oi:x255`, `fx-tradoor.velofunding`, `fx-tradoor.wavetrendmtf`, `vpvr`, `vwaplevels`, `liqmap`; `hidden` does not contain `ema200`; the 4h `studies` contains `supertrend`, `fx-tradoor.velopremium`, `fx-tradoor.veloliquidations`, `rsi:14`, `macd`, and `hidden` contains `macd`.
  - `day board charts`: 15m (`heat: true`, `studies` ∋ `sessions`, `svp`, `vwap`, `oi:x255`, `fx-tradoor.velofunding`, `fx-tradoor.velopremium`, `fx-tradoor.veloliquidations`, `fx-tradoor.wavetrendmtf`, `liqmap`), 5m `footprint: true` with profile and value area, and 1h with `ema200` and `supertrend`.
  - `every board reads back whole` (as `presets.test.ts`: `validate(JSON.parse(JSON.stringify(doc)))`).
  - `ten desktops: openBoard returns 'full' and doc unchanged`.
- [ ] **Step 2:** Run `cd web && deno test --quiet --allow-read=src/wasm src/workspace/boards.test.ts` → FAIL.
- [ ] **Step 3:** Implement `boards.ts`:
  - Study tokens: build each Frost token with the same helper the indicator picker uses (find it via `grep -rn "fx-tradoor" web/src/lib/study-schema.ts`), so the input values are the scripts' defaults plus: velofunding hours 8 / view Average (Swing) or 1 / Close (Day); liqmap window 30 days (Swing) or 1 day (Day).
  - Pane weights as spec §5.2/§5.3: Swing 1D `price:4`, OI 1, funding 0.8, WaveTrend 1; 4h `price:3`, premium 0.8, liquidations 0.8, WaveTrend 1, RSI 0.7. Day 15m `price:4`, OI 1, funding 0.7, premium 0.7, liquidations 0.8, WaveTrend 1.
  - Split sizes: Swing row `[0.62, 0.38]`; Day row `[0.58, 0.42]` with the right column `[0.6, 0.4]`.
  - `legendShut` false on the main chart, true on the others.
  - The menu's "Boards" entries call `openBoard`; on `'full'` they show the existing confirm dialog pattern.
- [ ] **Step 4:** Tests pass; `npm run check` is clean.
- [ ] **Step 5:** Commit.

### Task 1.2: Phone fold per desktop

**Files:**
- Modify: `web/src/workspace/MobileShell.tsx`, `web/src/panels/ChartPanel.tsx` (read the phone fold on top of `paneShut`)
- Create: `web/src/workspace/phone-fold.ts`, `web/src/workspace/phone-fold.test.ts`

**Interfaces:**
- Produces: `phoneFold(desktop: string, panelId: string): string | null` and `setPhoneFold(desktop, panelId, groups: string): void`, backed by `readPref`/`writePref` key `phoneFold:<desktop>:<panelId>`; `boardPhoneFold(board: LayoutPreset, chart: ChartPanelState): string` gives the default fold (every pane group except `oi` and the funding pane in Phase 1).
- `boards.ts` gains `phone?: { open: string[]; vpvrWidth: number }` on each board; `openBoard` writes the default fold.

- [ ] **Step 1: Failing tests:** `phone fold does not touch the workspace` (setPhoneFold, then `paneShut` of the panel unchanged); `board default fold leaves oi and funding open`; `no phone fold → paneShut wins` (null falls back).
- [ ] **Step 2:** Run → FAIL. **Step 3:** Implement. In `MobileShell` only, the effective fold is `phoneFold ?? paneShut`, and tapping a folded legend toggles the phone fold. On the phone, a board's main chart drops `heat`/`footprint` and draws VRVP at `phone.vpvrWidth` (18) without changing the saved panel. **Step 4:** Pass; `npm run check`.
- [ ] **Step 5:** Browser check at 390×844 (Orca browser, local preview): the price pane is ≥ 55 % of the chart height, OI and funding are open, and the rest are folded and open with a tap. Then widen the window: all panes are open as on the desktop. Screenshot to `.claude/sdd/market-boards/`. Commit.

### Task 1.3: Velo view picker entry (aggregated-panes Task 4.3, taken over)

**Files:**
- Modify: the indicator picker (`web/src/components/IndicatorPicker.tsx`, registration plus one action); test beside the existing picker or study-schema tests.

**Interfaces:**
- Produces: `veloView(chart: ChartPanelState): ChartPanelState` in `boards.ts` (it adds the panes in order: `velovolume`, `oi:x255` Coins/Candles, `velofunding`, `velopremium`, `veloliquidations`, plus `vpvr` on price; panes already present are not doubled).

- [ ] **Step 1: Failing test** `velo view adds the five panes once, in order`. **Step 2–4:** Implement, pass, `npm run check`. **Step 5:** Commit.

### Task 1.4: Phase 1 measurement

- [ ] Create `.claude/docs/market-boards/results.md`. Measure on BTCUSDT (local preview, Chrome with a mobile profile, 4× CPU throttle): phone board main chart against a bare chart (frame time, heap, first-load requests); desktop Swing and Day boards against Classic (first-load requests, idle CPU over 60 s, open streams); a board desktop switched away → no streams. Record the numbers against §5.7. Out of budget → ask Thorben (German, with a recommendation) before Phase 2. Commit `results.md`.

## Phase 2 — Small client additions

**Acceptance (phase):**
- HTF levels and naked POCs are on the boards.
- The state strip shows Regime, Zone, Timing and Driver (OI/funding/premium) on both boards and on the phone.
- Thresholds are reviewed with Thorben on live BTC charts.
- `marketstate` adds 0 requests (network log).

### Task 2.1: `tradoor.htflevels`

**Files:**
- Create: `crates/frost-script/sources/htflevels.frost`
- Modify: `web/src/lib/formula-sources.ts` (register `tradoor.htflevels`, name "HTF Levels"), `crates/frost-script/src/tests.rs` (`source()` arm plus tests), `boards.ts` (add to both main charts)

**Interfaces:**
- Produces: plots/lines named `PDH`, `PDL`, `PWH`, `PWL`, `DO`, `WO`, `MO`; inputs: one checkbox each (Swing defaults `PWH,PWL,WO,MO`; Day defaults `PDH,PDL,PWH,PWL,DO,WO`), plus Names on/off. UTC days and weeks (weeks start Monday, as `keylevels`).

- [ ] **Step 1: Failing test** `htf_levels_carry_previous_day_and_week` with `run_given` on 1h bars over 10 UTC days: on day 3, `PDH`/`PDL` equal day 2's high/low; on the second Monday, `PWH`/`PWL` equal the first week's high/low; `DO` is the day's first open.
- [ ] **Step 2:** `cargo test -p tradoor-frost-script htf_levels` → FAIL. **Step 3:** Write the script with `timeframe("1d", …)`/`timeframe("1w", …)`. **Step 4:** Pass. **Step 5:** Commit.

### Task 2.2: SVP naked POCs

**Files:**
- Modify: SVP in `crates/core/src/indicators/profile.rs` / `crates/core/src/studies.rs` (new parameter, last in the list so saved tokens keep their meaning), `web/src/lib/study-schema.ts` (input label "Naked POCs", options Off/On, default Off), `boards.ts` (Day: On)

**Interfaces:**
- Produces: SVP study line `naked` (one segment per untested POC, from its session's end to the bar where price first trades through it, or to the right edge).

- [ ] **Step 1: Failing test** `naked_poc_runs_until_touched` in `tradoor-core`: three sessions; session 1's POC is never revisited → its segment reaches the last bar; session 2's POC is traded through in session 3 → its segment ends at that bar. Also: an old saved SVP token without the new parameter → naked is Off.
- [ ] **Step 2:** `cargo test -p tradoor-core naked_poc` → FAIL. **Step 3–4:** Implement, pass; `npm run check`. **Step 5:** Commit.

### Task 2.3: `tradoor.marketstate` (Regime, Zone, Timing, Driver without CVD)

**Files:**
- Create: `crates/frost-script/sources/marketstate.frost`
- Modify: `formula-sources.ts` (register "Market State"), `crates/frost-script/src/tests.rs`, `boards.ts` (on both main charts, `mode` Swing/Day; phone style Mobile)

**Interfaces:**
- Produces:
  - Inputs:
    - `mode` Swing/Day; `style` Standard/Mobile; `corner`.
    - Regime: `emaLen` 200, `htf` "1d", `stLen` 10, `stMult` 3, `stTf` "4h", `bbLen` 20, `bbMult` 2, `kcMult` 1.5, `squeezePct` 20, `squeezeBars` 120.
    - Driver: `oiRise` 1 (%), `fundPct` 10 (percentile over 30 days), `premLimit` 0.05 (%), `driverBars` (Swing: 3 days of bars; Day: 4 h of bars).
    - Timing: `wtFresh` 10.
  - Hidden plots (for alerts and tests): `regime` (1 up, −1 down, 0 range), `squeeze` (0/1), `driver` (1 spot, 2 leverage, 0 mixed, na unknown), `zone` (1 above, 0 in, −1 below), `wt` (bars since the last WaveTrend dot, signed by its side).
  - Served names exactly those of the board's panes: `oi` x255, `funding@VELO8~oi` at the board's hours, `premium@VELO8~avg`.
  - WaveTrend: computed from the same formula as `wavetrendmtf` (copy the core lines; no cross-script calls).

- [ ] **Step 1: Failing tests** (`run_given`):
  - `regime_trend_up_needs_daily_ema_and_4h_supertrend`: rising bars → `regime == 1`; above the EMA but Supertrend down → `0`.
  - `squeeze_when_bollinger_inside_keltner`: flat bars → `squeeze == 1`.
  - `driver_leverage_when_oi_rises_and_perp_leads` with served OI +2 % over the window → `driver == 2`.
  - `driver_unknown_without_served_data`: served series all NaN → `driver` is na and the strip text shows `—`.
  - `zone_against_prior_value_area`: close above yesterday's VAH → `zone == 1`.
  - `timing_dash_when_dot_is_stale`.
  - `marketstate_wants_only_the_boards_served_names`: `wanted` equals the three names above and nothing else.
- [ ] **Step 2:** `cargo test -p tradoor-frost-script marketstate` → FAIL. **Step 3:** Write the script (panel text per spec §5.4, words and colours; Mobile style two lines). **Step 4:** Pass.
- [ ] **Step 5:** Browser check, desktop and 390×844: the strip is readable and the network log shows no extra request. Then ask Thorben to look at both boards live and tune the thresholds (German, short, with a recommendation). Record his values in the spec §8. Commit.

## Phase 3 — Server CVD split

**Acceptance (phase):**
- `cvd_minute` is written for BTC and ETH every minute.
- `/api/cvd` returns spot and perp delta per bucket with a venue count, and the `cvdsplit` pane is on both boards (phone: open).
- The strip's Driver uses CVD.
- Checked against the Flow panel: the summed minute deltas match `flow_minute` exactly for the same markets.
- The Pi budget is measured.

### Task 3.1: Aggregate writer, table, retention, archive

**Files:**
- Create: `bins/server/src/cvd.rs` (table, writer from the flow minutes, handler, tests)
- Modify: `bins/server/src/flow.rs` (hand each closed minute to `cvd::record`; registration-sized), `bins/server/src/main.rs`, `bins/server/src/archive.rs` (kind `CVD`)

**Interfaces:**
- Table `cvd_minute(coin TEXT, time BIGINT, buy_usd DOUBLE PRECISION[], sell_usd DOUBLE PRECISION[], PRIMARY KEY (coin, time))`. The array order is `cvd::MARKETS`: `binance-usdt, bybit-usdt, okx-usdt, deribit-usd, hyperliquid-usd` (perps, `OiVenue` ids), then `binance-spot, coinbase-spot, bybit-spot, okx-spot`. NaN means the market was not streamed that minute.
- Produces: `pub fn minute_row(flow: &[(String /*market*/, f64 /*buy*/, f64 /*sell*/)], coin: &str) -> Option<Row>`; `pub fn delta(rows: &[Row], venues: u16, side: Side) -> Option<(f64, u8)>` with `enum Side { Spot, Perp }`.

- [ ] **Step 1: Failing tests:**
  - `minute_row_maps_flow_markets_to_cvd_order` (`binance-perp:BTCUSDT` → index 0, `coinbase-spot:BTCUSD` → index 6; unknown market ignored).
  - `missing_market_is_nan_not_zero`.
  - `delta_counts_only_present_venues` (`(Δ, 3)` when 3 of 5 perps are present).
- [ ] **Step 2:** `cargo test -p tradoor-server cvd` → FAIL. **Step 3:** Implement. Batched upsert per minute; the DB keeps open days; closed days go to the metric files. **Step 4:** Pass; run the server locally ≥ 10 min; rows for BTC carry 9 entries with no NaN for streamed markets. **Step 5:** Commit.

### Task 3.2: API, served kind, `cvdsplit` pane, strip Driver

**Files:**
- Modify: `bins/server/src/api.rs` (route `/cvd`), `bins/server/src/cvd.rs` (handler with the 15 s cache), `web/src/engine/served.ts` and `served.test.ts` (kind `cvd`)
- Create: `crates/frost-script/sources/cvdsplit.frost`; Modify: `formula-sources.ts`, `tests.rs`, `marketstate.frost`, `boards.ts` (pane `cvdsplit` weight 1.1 on both main charts; phone open set `cvdsplit, oi`)

**Interfaces:**
- HTTP: `GET /api/cvd?coin&step&from&to&venues` → `{ time:[], spot:[], perp:[], spotVenues:[], perpVenues:[], since }`.
- Served: `cvd:BTC@<ids>`, `close` = cumulative delta USD, `buy` column = venue count. `cvdsplit` reads two names (perp ids, spot ids): lines "Spot CVD" and "Perp CVD", reset input None/Session/Week (default Swing Week, Day Session), legend "since <date>" before the recording start.
- `marketstate` Driver per spec §5.4 with CVD; `wanted` gains exactly the two `cvd` names.

- [ ] **Step 1: Failing tests:**
  - `readServed('cvd:BTC@binance-usdt,okx-spot')` parses.
  - Handler test: unknown venue → 400, and a second request within 15 s comes from the cache.
  - `cvdsplit_wants_two_served_names`.
  - `driver_spot_led_when_spot_cvd_leads_with_price`.
  - `bars_before_recording_are_na_not_zero`.
- [ ] **Step 2–4:** Implement, pass; `npm run check`.
- [ ] **Step 5:** Browser check (desktop and phone). Compare the pane's minute deltas against the Flow panel for 5 minutes and record the result in `results.md`. Measure the Pi budget (local `--release`, ≥ 1 h, against the branch base) and record it. Commit.

## Phase 4 — DVOL and basis

**Acceptance (phase):**
- `dvol:BTC` and `basis:BTC~front` are served with backfilled history.
- `volbasis` is on the Swing board.
- The strip's "· Vol ↑" works.
- Spot-checked against Deribit's DVOL chart and each venue's own mark/index at 3 timestamps (within 0.1 vol points and 0.1 % p.a.).
- The Pi budget is measured for all of Phases 3–4 together.

### Task 4.1: DVOL recorder

**Files:**
- Create: `bins/server/src/vol_index.rs`; Modify: `main.rs`, `api.rs` (route `/dvol`), `archive.rs` (kind `DVOL`), `served.ts` (+test, kind `dvol`)

**Interfaces:**
- Table `dvol_minute(coin, time, open, high, low, close, PRIMARY KEY (coin, time))`, coins BTC and ETH.
- Produces: `pub fn parse_dvol(v: &Value) -> Vec<(i64, [f64; 4])>` (Deribit `result.data` rows `[t, o, h, l, c]`).

- [ ] **Step 1: Failing tests:** `parses_deribit_volatility_index_rows` (a captured fixture in `.claude/docs/market-boards/fixtures/`); `backfill_never_overwrites_recorded_minutes`.
- [ ] **Step 2–4:** Implement: poll 1/min (resolution 60 s, last 3 minutes); backfill 30 days of 1-minute and 1 year hourly, throttled after the existing backfills; 15 s response cache. Pass.
- [ ] **Step 5:** Commit.

### Task 4.2: Basis recorder

**Files:**
- Create: `bins/server/src/basis.rs`; Modify: `main.rs`, `api.rs` (route `/basis`), `archive.rs` (kind `BASIS`), `served.ts` (+test, kind `basis` with `~front|next`)

**Interfaces:**
- Table `basis_minute(coin, venue, tenor, time, mark, index, expiry, PRIMARY KEY (coin, venue, tenor, time))`, venues `binance-usd` (COIN-M quarterlies), `deribit-usd`, `okx-usd`; tenors `front`, `next`.
- Produces: `pub fn annualised(mark: f64, index: f64, now_ms: i64, expiry_ms: i64) -> Option<f64>` = `(mark − index) / index × 365 / days × 100`, `None` when days ≤ 0, index ≤ 0 or non-finite; `pub fn tenors(expiries: &[i64], now_ms: i64) -> (Option<i64>, Option<i64>)`, which skips contracts with < 7 days left; aggregate OI-weighted (OI from the venues' futures OI fields), returning `(value, venues)`.

- [ ] **Step 1: Failing tests:** `annualised(101.0, 100.0, t, t + 73 days) == Some(5.0)`; `annualised(..., days = 0) == None`; `tenors_roll_when_front_has_under_seven_days`; parsers for each venue from captured fixtures.
- [ ] **Step 2–4:** Implement: poll 1/min per venue family; history from Binance `continuousKlines` (`CURRENT_QUARTER`, `NEXT_QUARTER`) plus index klines, and Deribit/OKX where `endpoints.md` shows they have it (record the measured depth in `.claude/docs/market-boards/endpoints.md`). Pass.
- [ ] **Step 5:** Commit.

### Task 4.3: `volbasis` pane, strip "Vol ↑", Phase 4 comparison

**Files:**
- Create: `crates/frost-script/sources/volbasis.frost`; Modify: `formula-sources.ts`, `tests.rs`, `marketstate.frost` (Swing: `· Vol ↑` when DVOL rose > 10 % over 5 days; input `volRise` 10), `boards.ts` (Swing 1D pane weight 0.8, folded on the phone)

- [ ] **Step 1: Failing tests:** `volbasis_wants_dvol_and_front_basis`; `vol_rise_flag_after_ten_percent_in_five_days`.
- [ ] **Step 2–4:** Implement (one pane with two axes if Frost allows, else two thin panes; the builder's call, noted in `results.md`). Pass.
- [ ] **Step 5:** Spot-check against Deribit's DVOL and the venues' mark/index at 3 timestamps. Measure the Pi budget for Phases 3–4 together. Record both in `results.md`. Commit.

## Phase 5 — Final acceptance

**Acceptance (phase):**
- Both boards are complete per spec §5.2/§5.3 on the desktop, and the phone layout follows §5.5.
- All §5.7 budgets are measured on the final branch and within limit, or the deviation is accepted by Thorben in writing.
- Screenshots of both boards (desktop 1440×900, phone 390×844) are in `.claude/sdd/market-boards/`.
- Thorben approves the boards live.

### Task 5.1: Final run

- [ ] Repeat the Task 1.4 measurements on the final branch. Repeat the Pi measurement with all recorders. Update `results.md` and spec §8 (final thresholds). Commit. Ask Thorben for live approval (German, short).

## Follow-up — overlays once the general multi-scale feature lands

The Velo work is building a general feature: any study series on a left, right or overlay scale, and moving
studies into another pane. The boards build no scale or pane-merging logic of their own. Once it lands:
- Day and Swing: spot CVD and perp CVD in one pane, each on its own scale (Phase 3 panes), instead of two panes.
- OI with funding overlaid in one pane, freeing a pane on the phone.
- Premium over funding where the two are read together.
Each is a change to the board definitions in `boards.ts` (pane weights and phone folds with it), tested as in
Phase 1.

## Follow-up — Swing Supertrend on 4h

Thorben decided (2026-12-28): for this version the Swing board's Market State reads its Supertrend from the
1D chart's own bars (a 1D chart cannot read a shorter timeframe). A 4h Supertrend on Swing stays a later option.

## Follow-up — velo* scripts folded into the standard indicators

Decided by Thorben: once the multi-scale overlay and the market boards are merged, the `velo*.frost` scripts
become the standard indicators (`aggregatedfunding`, `aggregatedliquidations`, `aggregatedvolume` with a
"Velo 8" preset; `velopremium` becomes `tradoor.aggregatedpremium`), with a layout token migration and
aliases. Until then `boards.ts` keeps the current `fx-tradoor.velo*` ids. The Velo worker changes `boards.ts`
together with the boards' owner then; the boards' tests (study tokens, phone folds by `fx` place) move with it.

## Phase 6 — Options data (not part of this plan; needs a separate approval)

ATM IV, 25-delta skew and options OI by strike from Deribit `get_book_summary_by_currency?kind=option` (1 call / 5 min, ≈ 300 KB). This phase needs its own spec section and Pi measurement before any code.
