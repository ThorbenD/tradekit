# Aggregated market panes (Velo parity) Implementation Plan

> Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** tradoor shows Velo's five aggregated panes (volume + spot volume, OI, funding, premium, liquidations) with Velo's venue sets, definitions and defaults, with history after reload, each validated against Velo.

**Architecture:** Per-venue server recording (OI exists; new `perp_minute` for mark/index/funding; new per-venue liquidation minutes), aggregated at query time for the requested venue set; volume stays client-side from exchange klines. Panes are new Frost built-ins (`velo*.frost`) reading served kinds with a venue list, plus the native `oi` study with a fixed venue bitmask.

**Tech Stack:** Rust (axum, tokio-postgres, refinery), PostgreSQL 18, TypeScript/SolidJS web worker, Frost Script, Deno tests.

**Spec:** `.claude/docs/specs/2026-12-25-aggregated-market-panes-design.md`

## Global Constraints

- Venue set VELO8 (derivatives, in this order, = `OiVenue` ids): `binance-usdt, bybit-usdt, okx-usdt, deribit-usd, hyperliquid-usd, binance-usd, bybit-usd, okx-usd`. Bitmask over `OI_VENUES` = `255`.
- Spot set VELO_SPOT4: Binance USDT, Coinbase USD, Bybit USDT, OKX USDT.
- Defaults: OI Coins/Candles; Volume Dollars; Funding Rate %, OI-weighted, scaled per 1 h, View Close; Premium %, Average over venues, View Average, MA window 1; Liquidations Coins, Standard.
- Premium per venue = `(mark − index) / index × 100`. Funding normalised `rate × hours / interval_hours × 100`.
- Coins list (Pi config, not code): `BTC,ETH,SOL,XRP,BNB,DOGE,HYPE,SUI,XAU` for `TRADOOR_OPEN_INTEREST`; matching `…USDT` tickers for `TRADOOR_LIQUIDATIONS`. Deploying config is Thorben's step; never touch the Pi from this plan.
- Upstream files touched only for registration lines; new behaviour in new files (`perp_metrics.rs`, `velo*.frost`, new migrations).
- A missing venue is never summed as zero: every aggregate carries a venue count; panes dim bars with fewer venues than selected.
- Commits: Thorben's configured git identity, no AI attribution of any kind.
- Each phase ends with a Velo comparison (`scripts/velo-compare.ts`) within the tolerances fixed in Task 0.2; out-of-tolerance blocks the phase unless explained in `.claude/docs/velo-reference/results.md` and accepted by Thorben.
- Efficiency budgets of spec §5.7a are acceptance criteria of every phase: served panes = 1 request on load + 30 s top-up, all aggregation server-side, hidden panes idle; server polls all-symbol endpoints, batched upserts, 15 s shared response cache, long ranges from archive files; budgets: mobile ≤ 10 % frame time, ≤ 30 MB heap, ≤ 15 first-load requests for all five panes; Pi < 2 % of one core, < 40 MB RSS extra.
- Test commands: Rust `cargo test -p tradoor-server <filter>` / `cargo test -p tradoor-frost-script <filter>` (check crate name in `crates/frost-script/Cargo.toml`); web `cd web && deno test --quiet --allow-read=src/wasm src/<file>.test.ts` and `cd web && npm run check`.

## Review Focus

1. A coin some VELO8 venues do not list (HYPE on Deribit or coin-margined) → aggregate over the venues present, count shows e.g. `5/8`, never a zero contribution. Pinned in Task 2.3.
2. A venue that stops answering → its last reading stops counting after `STALE_MS` (2 h, as OI) and the count drops. Pinned in Task 2.3.
3. Venues with 1 h / 4 h funding intervals (Hyperliquid hourly, some Binance 4 h) → scaled to the requested hours correctly. Pinned in Task 2.1.
4. Index price missing, zero or non-finite → that venue-minute is skipped, no `inf`/`NaN` in output. Pinned in Task 2.1 and 2.3.
5. Old saved layouts with OI bits `255/511/4095` still mean "all venues", a new explicit VELO8 choice stays 8. Pinned in Task 1.1.

---

## Phase 0 — Facts before code (no product code)

### Task 0.1: Endpoint and history probe + comparison tool

**Files:**
- Create: `scripts/velo-compare.ts` (Deno; fork-only tool)
- Create: `.claude/docs/velo-reference/endpoints.md`

**Interfaces:**
- Produces: `deno run --allow-net scripts/velo-compare.ts --api <base> --coin BTC --tf 15m --pane oi|funding|premium|volume|liquidations --at <iso>[,<iso>…]` printing one CSV line per timestamp: `time,value,venues`. Later phases extend the pane list as APIs appear.

- [ ] **Step 1:** For each VELO8 venue record in `endpoints.md`: endpoint for current mark, index, running funding, funding interval; history endpoints for mark and index klines and settled funding with their real depth and resolution (measured by a request at the edge, not from docs); inverse-perp kline endpoint and the contract face value; coin-margined liquidation stream. Include one captured JSON sample per endpoint (trimmed) for later parser tests.
- [ ] **Step 2:** Write `velo-compare.ts` for `oi` and `funding` against the existing `/api/open-interest` and `/api/funding`; verify against a local server (`compose.local.yml`) that it prints values for 3 timestamps.
- [ ] **Step 3:** Commit `scripts/velo-compare.ts` and `endpoints.md`.

### Task 0.2: Velo reference values and open definitions (gate, with Thorben)

**Files:**
- Create: `.claude/docs/velo-reference/reference.csv` (`pane,coin,tf,time,velo_value`)
- Create: `.claude/docs/velo-reference/results.md`

- [ ] **Step 1:** Ask Thorben (German, short, with recommendation) for Velo crosshair readings: BTC 15m and 1h, ≥ 10 timestamps per pane, all five panes with Velo defaults; plus the options list behind Volume "View: Cumulative…" and Premium "Aggregation".
- [ ] **Step 2:** Settle and write into `results.md`: meaning of Volume "Cumulative"; Premium "Average" = equal weight over present venues (or not); funding weights in coins or USD (test both against the readings, keep the one that matches); final tolerances (start from spec §6: OI ±1 %, funding ±0.0005 %/h, premium ±0.005 %, volume ±2 %, liquidations ±10 % Binance-dominated / ±2 % otherwise). Get Thorben's OK on tolerances.
- [ ] **Step 3:** Update spec §2/§6 with the settled answers; commit both files and the spec.

## Phase 1 — Parity of what exists (client only, shippable)

### Task 1.1: OI venue bitmask that can mean "exactly VELO8"

> *Deferred (2026-12-26, review Minor 4; ruling in the ledger):* the new-study default `x255`
> was not made. The default stays all venues so that saved bare `oi` tokens keep their meaning.
> The explicit choice (bit `OI_EXPLICIT`, Task 1.1 ruling) is in. Revisit with Task 4.3 (Velo view) — spec §5.4.

**Files:**
- Modify: `web/src/engine/open-interest.ts` (`oiVenues`), wherever the `oi` study params are serialised (find via `grep -rn "'oi'" web/src/lib web/src/panels`)
- Test: `web/src/engine/open-interest.test.ts`

**Interfaces:**
- Produces: saved token `oi:x<bits>…` = explicit choice; bare `oi:<bits>` keeps the legacy meaning. `export const VELO8 = 255`.

- [ ] **Step 1: Failing test** — add to the existing test:
```ts
assertEquals([oiVenues('oi:x255:0:0'), oiVenues('oi:x3'), oiVenues('oi:255:1')], [255, 3, OI_ALL]);
```
plus a test that a newly added `oi` study serialises as `oi:x255…` (defaults VELO8, Coins, Candles).
- [ ] **Step 2:** Run `cd web && deno test --quiet --allow-read=src/wasm src/engine/open-interest.test.ts` → FAIL.
- [ ] **Step 3:** Implement: parse the `x` prefix as explicit bits; the settings UI writes `x` on every save; new-study default `x255`.
- [ ] **Step 4:** Tests pass; `npm run check` clean.
- [ ] **Step 5:** Commit.

### Task 1.2: Velo volume pane (linear perps + spot, two series)

**Files:**
- Create: `crates/frost-script/sources/velovolume.frost`
- Modify: `web/src/lib/formula-sources.ts` (register `tradoor.velovolume`, name "Velo · Aggregated Volume"), `crates/frost-script/src/tests.rs` (`source()` match arm + test)

**Interfaces:**
- Produces: plots named `"Volume"` (perps) and `"Spot Volume"`; inputs: one checkbox per VELO8 venue (labels exactly as Velo), one per VELO_SPOT4 venue, `measure` Dollars/Coins, `view` per Task 0.2. Coin-margined checkboxes present but read nothing until Task 4.2 (legend shows the count of venues that delivered).

- [ ] **Step 1: Failing test** `velo_volume_draws_perp_and_spot_as_two_series` using `run_given`: every market 10 a bar at close 2 → Coins: `Volume` = 10 × (linear perps delivered), `Spot Volume` = 40; Dollars: doubled. Assert `wanted` contains `binance-perp, bybit-perp, okx-perp, deribit-perp, hyperliquid-perp, binance-spot, coinbase-spot…@USD, bybit-spot, okx-spot` and nothing else.
- [ ] **Step 2:** Run `cargo test -p <frost crate> velo_volume` → FAIL.
- [ ] **Step 3:** Write the script, modelled on `aggregatedvolume.frost`; Dollars = `volume × close` for now, title marks `≈ USD` until Task 4.2.
- [ ] **Step 4:** Test passes.
- [ ] **Step 5:** Commit.

### Task 1.3: Velo funding and liquidation panes on today's data

**Files:**
- Create: `crates/frost-script/sources/velofunding.frost`, `crates/frost-script/sources/veloliquidations.frost`
- Modify: `web/src/lib/formula-sources.ts`, `crates/frost-script/src/tests.rs`

- [ ] **Step 1: Failing tests** `velo_funding_defaults_to_one_hour_close` (served close 0.008 %/8h → plotted 0.001) and `velo_liquidations_default_to_coins` (reads `liquidations`, not `liquidations-usd`).
- [ ] **Step 2:** Run → FAIL. **Step 3:** Write both scripts (copy logic from `aggregatedfunding`/`aggregatedliquidations`, Velo defaults, venue checkboxes inert until Phases 2/3, title states the venues actually covered). **Step 4:** Pass. **Step 5:** Commit.

### Task 1.4: Phase 1 comparison and client cost measurement

- [ ] Measure the five panes on BTCUSDT 15m in a mobile profile (Chrome DevTools, 4× CPU throttle, mid-range device emulation): frame time, JS heap, first-load requests, with and without the panes; record in `results.md`. If `velovolume` breaks the §5.7a budget, stop and ask Thorben to switch volume to a served kind (spec §5.7a) before Phase 2.
- [ ] Run `velo-compare.ts` for OI (VELO8), funding (documented: 5 of 8 venues), volume (documented: linear subset), liquidations (documented: all feeds, not VELO8). Record numbers and deviations in `results.md`. OI must be within tolerance. Commit `results.md`.

## Phase 1b — Volume on the server (spec §5.3a, decided 2026-12-26)

### Task 1b.1: Volume recorder, archive kind, API, served kinds, pane

**Files:**
- Create: `bins/server/src/volume.rs` (markets, kline parsers with captured fixtures, recorder, backfill, handler, tests)
- Modify: `bins/server/src/main.rs` (start beside funding), `bins/server/src/api.rs` (state field, route `/volume`), `bins/server/src/archive.rs` (kind `VOLUME`, source)
- Modify: `web/src/engine/served.ts` (+test): kinds `volume`, `volume-usd`, venue list `@ids`; `crates/frost-script/sources/velovolume.frost` (+test) reads `volume-usd@<perps>` and `volume-usd@<spot>`

- [ ] Failing tests first: one parser test per market from the captured klines (base, quote per minute); `readServed('volume-usd:BTC@binance-usdt,okx-usd')`; `velovolume` wants exactly two served names. Then implement, run server ≥ 10 min, check rows for all 12 markets, check the pane in the Orca browser. Commit.

## Phase 2 — Perp metrics recorder (premium + funding per venue)

### Task 2.1: Migration and venue parsers

**Files:**
- Table created by `perp_metrics.rs` at start (spec §5.7b), no migration file
- Create: `bins/server/src/perp_metrics.rs` (parsers + `#[cfg(test)] mod tests` with fixtures from `endpoints.md`)

**Interfaces:**
- Table: `perp_minute(coin TEXT, venue TEXT, time BIGINT, mark_avg, mark_last, index_avg, index_last, funding_avg, funding_last DOUBLE PRECISION, interval_h DOUBLE PRECISION, samples INT, PRIMARY KEY (coin, venue, time))` + index on `time`.
- Produces: `pub struct Reading { pub mark: f64, pub index: f64, pub funding: f64, pub interval_h: f64 }` and per family `pub fn parse_<family>(v: &Value) -> HashMap<String /*native symbol*/, Reading>` for `binance_fapi, binance_dapi, bybit_linear, bybit_inverse, okx (mark+index+funding joined), deribit, hyperliquid`.
- Produces: `pub fn per_hours(rate: f64, interval_h: f64, hours: f64) -> Option<f64>` (percent).

- [x] **Step 1: Failing tests** `parses_each_family_from_captured_responses` (one assertion per family on BTC mark/index/funding/interval) and `scales_funding_by_interval` — `per_hours(0.0001, 8.0, 1.0) == Some(0.00125)`, `per_hours(0.0000125, 1.0, 1.0) == Some(0.00125)`, `per_hours(0.0001, 4.0, 8.0) == Some(0.02)`; a reading with `index <= 0` or non-finite is dropped by the parser.
- [x] **Step 2:** `cargo test -p tradoor-server perp_metrics` → FAIL. **Step 3:** Implement. **Step 4:** Pass. **Step 5:** Commit.

### Task 2.2: Minute accumulator, poller, writer, retention, archive

**Files:**
- Modify: `bins/server/src/perp_metrics.rs`, `bins/server/src/main.rs` (start), `bins/server/src/archive.rs` (kinds `PREMIUM`, `FUNDING_VENUE`; per-venue columns in VELO8 order)

**Interfaces:**
- Produces: `pub struct MinuteAcc` with `fn add(&mut self, r: &Reading)` and `fn row(&self) -> Option<Row>` (avg = mean of samples, last = latest, `samples`); `pub fn start(pool, coins: Arc<…open_interest coins…>, doh)`.

- [x] **Step 1: Failing test** `minute_keeps_average_and_last` — readings mark 100, 102, 101 → `mark_avg 101`, `mark_last 101`, `samples 3`; an empty minute yields `None`.
- [x] **Step 2:** FAIL → **Step 3:** implement accumulator; poll every 15 s one request per family (all symbols), map native symbols to coins via existing `open_interest::Coin`; upsert the current minute; thin 7 d minutes → 5-min to 35 d → hourly and file closed days, mirroring `open_interest.rs` retention. → **Step 4:** pass; run server locally ≥ 10 min and check rows for BTC on all 8 venues with `samples ≈ 4`. → **Step 5:** Commit.

### Task 2.3: Query-time aggregation

**Files:**
- Modify: `bins/server/src/perp_metrics.rs`

**Interfaces:**
- Produces: `pub enum Agg { Average, OiWeighted }`, `pub enum View { Average, Close }`,
  `pub fn premium(rows: &[VenueRow], venues: u16, agg: Agg, view: View, oi_usd: &HashMap<&str, f64>) -> Option<(f64, u8)>` and
  `pub fn funding(rows: &[VenueRow], venues: u16, hours: f64, view: View, oi_usd: &HashMap<&str, f64>) -> Option<(f64, u8)>` — value and number of venues that contributed.

- [x] **Step 1: Failing tests:**
  - `premium_average_is_equal_weight_over_present_venues` — venues A (mark 101, index 100 → 1 %) and B (99/100 → −1 %), C absent → `(0.0, 2)`.
  - `premium_oi_weighted` — same with OI A 3, B 1 → `(0.5, 2)`.
  - `funding_weighted_by_oi_usd_scaled_to_hours` — A 0.0001/8h OI 3, B 0.0003/8h OI 1, hours 1 → `((0.0001×3+0.0003×1)/4 /8×100, 2)` = `(0.0075, 2)`.
  - `stale_or_bad_venue_does_not_count` — reading older than `STALE_MS` or index 0 → excluded, count drops; no venue → `None`.
- [x] **Step 2:** FAIL → **Step 3:** implement (bucketing: Average view = mean of minute values in the step, Close = last minute) → **Step 4:** pass → **Step 5:** Commit.

### Task 2.4: Backfill

**Files:** Modify `bins/server/src/perp_metrics.rs`

- [x] **Step 1: Failing test** `backfill_rows_from_mark_and_index_klines` — parse captured Binance `markPriceKlines` + `indexPriceKlines` pairs into rows where `_avg` and `_last` both take the kline close and `samples = 0` (a kline holds no true minute average); assert the values, and that a time present in only one of the two series is skipped.
- [x] **Step 2–4:** implement per venue family that `endpoints.md` shows has history (depth from Task 0.1), throttled after OI backfill like `funding.rs` (`BACKFILL_WAIT`); never overwrite recorded rows (`samples > 0`).
- [x] **Step 5:** Commit.

### Task 2.5: API, response cache and served kinds with venue list

**Files:**
- Modify: `bins/server/src/api.rs` (route `/premium`), `bins/server/src/perp_metrics.rs` (handler), `bins/server/src/funding.rs` (accept `venues`/`view`/`hours`; served from `perp_minute` when `venues` is given, old behaviour otherwise)
- Modify: `web/src/engine/served.ts`, Test: `web/src/engine/served.test.ts`

**Interfaces:**
- HTTP: `GET /api/premium?coin&step&from&venues=<ids,…>&agg=avg|oi&view=avg|close` → `{ time:[], value:[], venues:[] }`; same shape for `/api/funding` with `venues`, `hours`, `view`.
- Served name: `<kind>[:COIN][@id,id,…]`, e.g. `premium:BTC@binance-usdt,okx-usd`; `readServed` returns `{ kind, coin, venues: string[] | null }`. For `premium`/`funding`, column `buy` carries the venue count.

- Server: in-memory cache keyed `(kind, coin, step, venues, view, hours)`, 15 s freshness, shared by all clients; ranges older than the DB's open days read from the archive files. Rust test `second_request_within_15s_is_served_from_cache` (handler called twice → one DB read, counted via a test hook).

- [x] **Step 1: Failing tests** in `served.test.ts`: `readServed('premium:BTC@binance-usdt,okx-usd')` → `{ kind: 'premium', coin: 'BTC', venues: ['binance-usdt','okx-usd'] }`; `readServed('funding')` → venues `null`; unknown venue id → `null`. Rust: handler test that an unknown venue id is a 400.
- [x] **Step 2–4:** implement; `npm run check` clean.
- [x] **Step 5:** Commit.

### Task 2.6: Velo premium pane; funding pane on per-venue data

**Files:**
- Create: `crates/frost-script/sources/velopremium.frost`; Modify: `velofunding.frost`, `formula-sources.ts`, `crates/frost-script/src/tests.rs`

- [x] **Step 1: Failing tests** `velo_premium_reads_selected_venues` (all 8 ticked → wants `premium@binance-usdt,…,okx-usd`; one unticked → that id absent) and `bars_with_fewer_venues_are_dimmed` (buy column 7 of 8 → plot colour is the dim variant).
- [x] **Step 2–4:** implement: Measure %/USD, Aggregation Average/OI-weighted, View Average/Close, MA window (sma); funding uses `funding@…` with hours; the legend shows `n/8 venues` for the hovered bar (spec §5.4).
- [x] **Step 5:** Commit.

### Task 2.7: Phase 2 comparison, Pi cost and funding switch

- [x] Run the server `--release` locally with the full coin list ≥ 1 h; record average CPU, RSS delta and DB growth in `results.md` against §5.7a. *(2026-12-26: A/B against c7d5f25, 57 min steady; spec §5.6a.)*
- [ ] *(open: Thorben's Velo readings outstanding; independent per-venue check done, see results.md)* Compare premium and funding (VELO8) against `reference.csv`; record in `results.md`. Within tolerance → ask Thorben whether the legacy aggregated `funding` recorder may be retired (separate commit, `funding.rs` reads `perp_minute`); out of tolerance → stop and report.

## Phase 3 — Liquidations per venue, coin-margined feeds

### Task 3.1: Per-venue minutes

**Files:**
- Table created by `liquidations.rs` at start (spec §5.7b), no migration file
- Modify: `bins/server/src/liquidations.rs` (writer, trim, history handler), `bins/server/src/archive.rs` (kind `LIQUIDATIONS_VENUE`)

**Interfaces:**
- Table `liquidation_venue_minute(coin, venue, time, long_qty, short_qty, long_usd, short_usd, PRIMARY KEY (coin, venue, time))`, venue = `OiVenue` id.
- Produces: `pub fn oi_venue_of(feed: &str, symbol: &str) -> Option<&'static str>` (e.g. `("binance-perp","BTCUSDT") → "binance-usdt"`, `("okx-perp","BTC-USD-SWAP") → "okx-usd"`); `minutes_by_venue(rows, now) -> Vec<((String, &'static str, i64), Minute)>`.

- [x] **Step 1: Failing tests** `venue_of_maps_feeds_to_oi_ids` and `minutes_split_by_venue` (two hits same minute different venues → two rows; existing `minutes()` totals unchanged). Feeds outside VELO8 (Bitget, Gate…) still map to their own ids or `None` and still feed `liquidation_minute`.
- [x] **Step 2–4:** implement; `/api/liquidation-history` accepts `venues` (default: legacy totals when absent).
- [x] **Step 5:** Commit.

### Task 3.2: Coin-margined liquidation feeds

**Files:**
- Modify: `crates/venues/src/binance.rs` (new `LIQUIDATIONS_COIN`, `wss://dstream.binance.com`), `crates/venues/src/bybit.rs` (inverse topic), `crates/venues/src/okx.rs` (accept `-USD-SWAP`, inverse `ctVal` in USD), `crates/venues/src/feed.rs` (register)

- [x] **Step 1: Failing tests** with captured frames: Binance dapi `BTCUSD_PERP` 5 contracts × 100 USD at 50 000 → 0.01 BTC, usd 500; Bybit inverse size in USD → coins = size/price; OKX `BTC-USD-SWAP` 3 contracts ctVal 100 at 50 000 → 0.006 BTC. Sides as existing feeds.
- [x] **Step 2–4:** implement; subscriptions derived from followed tickers' coins.
- [x] **Step 5:** Commit.

### Task 3.3: Velo liquidation pane on VELO8 + Phase 3 comparison

- [ ] *(2026-12-26: Steps 1–5 done and committed; the comparison after ≥ 3 days of recording and the coin list on the Pi stay open.)* **Step 1: Failing test** `velo_liquidations_read_selected_venues` (wants `liquidations@binance-usdt,…`). **Step 2–4:** served kind accepts venue list (Task 2.5 syntax); script switches. **Step 5:** Commit; compare after ≥ 3 days of recording, record in `results.md`; ask Thorben to set the coin list on the Pi.

## Phase 4 — Velo view (Tasks 4.1 and 4.2 superseded by Phase 1b)

### Task 4.1: Hidden inverse markets

**Files:**
- Modify: `crates/venues/src/{binance,bybit,okx}.rs` catalogue builders (inverse perps with a `hidden` flag, contract face value), `web/src/lib/other-markets.ts` (resolve `binance-inverse`, `bybit-inverse`, `okx-inverse`), symbol search filter excludes `hidden`
- Test: Rust catalogue tests; `web/src/lib/other-markets` test

- [ ] **Step 1: Failing tests:** catalogue contains `BTCUSD_PERP` (hidden, face 100); symbol search for BTC does not list it; `resolveOther('binance-inverse')` resolves for a BTC chart; kline volume in contracts converts to coins (`contracts × face / close`).
- [ ] **Step 2–5:** implement, pass, commit.

### Task 4.2: Exact quote volume and full VELO8 volume

**Files:** `crates/frost-script/src/compile.rs`/`run.rs` (accessor `quotevolume(market)`; na where the venue gives none), `web/src/engine/others.ts` (carry the quote column), `velovolume.frost`

- [ ] **Step 1: Failing tests:** `quotevolume` returns the 7th column when present and `volume × close` is no longer used in `velovolume` for venues that report quote volume; inverse venues' Dollars = contracts × face.
- [ ] **Step 2–5:** implement, remove `≈ USD` title mark where exact, commit.

### Task 4.3: "Velo view" and final comparison

> *Moved (2026-12-27):* the Velo view preset (Steps 1–4) now belongs to the market-boards
> plan and its worker. It is not implemented here. Step 5 stays with this plan: the mobile
> measurement (Task 1.4) and the full comparison (Tasks 2.7/3.3).

**Files:** indicator picker entry (find the picker in `web/src/panels`/`web/src/components` via `grep -rn "New Frost Script"`)

- [ ] **Step 1: Failing test:** the action adds, in order, `velovolume`, `oi` (`x255`, Coins, Candles), `velofunding`, `velopremium`, `veloliquidations` panes plus `vpvr` on the price pane.
- [ ] **Step 2–4:** implement; browser check in the Orca browser on a local preview (BTCUSDT 15m) with a screenshot beside Velo's.
- [ ] **Step 5:** Repeat the Task 1.4 mobile measurement with all five panes and the Pi measurement with all recorders; full comparison of all five panes; `results.md` updated; commit.
