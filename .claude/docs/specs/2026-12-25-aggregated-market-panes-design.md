# Aggregated market panes (Velo parity) — design

Date: 2026-12-25 · Status: design, approved direction (B + Velo comparison) · Branch: `ThorbenD/aggregated-panes`

## 1. Intent

Thorben wants the panes velo.xyz shows under its price chart in tradoor, as exact as
Velo's and where possible better, because trading decisions are made on them:

1. Aggregated Volume and Aggregated Spot Volume (two series in one pane)
2. Aggregated Open Interest (OHLC candles)
3. Aggregated Funding (bars)
4. Aggregated Premium (bars)
5. Aggregated Liquidations (bars, longs vs shorts)

"Valid" is the overriding requirement: every pane must measure the same thing Velo
measures, from the same venues, in the same units, with history after a reload, and
each pane is accepted only after a documented comparison against Velo.

### Goals
- Each pane reproduces Velo's definition and venue set by default (Velo parity).
- History on reload (server-recorded where exchanges keep no history), like the heatmap.
- Each pane shows which venues contributed to the bar (coverage), so a missing venue is
  visible, never silently summed as zero.
- Improvements are opt-in and labelled (more venues, OI weighting for premium, exact quote
  volume), never a silent change of the default.

### Non-goals
- Velo's other indicators (basis, options, CVD variants, table, heatmap).
- Re-skinning tradoor to look like Velo; panes use tradoor's existing pane/legend styling.
- Alerts on these series (later; the served kinds make it possible).

### Anti-goals (failure even if it "works")
- A pane labelled like Velo's that measures something else (e.g. last-trade perp/spot ratio
  sold as "premium").
- Gaps or dead venues summed as zero without a mark.
- A layout that silently widens a chosen venue set (see OI bug, §3.2).

## 2. Velo's definitions (reference, from Thorben's screenshots 2026-12-26 and docs.velo.xyz)

Derivatives venue set used by all four derivative panes (call it **VELO8**):
Binance USDT Perp, Bybit USDT Perp, OKX USDT Swap, Deribit USD Perp, Hyperliquid USD Perp,
Binance USD Perp (coin-margined), Bybit USD Perp (inverse), OKX USD Perp (inverse).

Spot venue set (**VELO_SPOT4**): Binance USDT, Coinbase USD, Bybit USDT, OKX USDT.

| Pane | Velo inputs (defaults as shown) |
|---|---|
| Aggregated Volume | VELO8, Measure Dollars, View "Cumulative…" |
| Aggregated Spot Volume | VELO_SPOT4, Measure Dollars, View "Cumulative…" |
| Aggregated Open Interest | VELO8, Measure Coins, View Candles |
| Aggregated Funding | VELO8, Measure Rate (%), Rate aggregation Open Interest (weighted), Scaled per 1 Hour, View Close |
| Aggregated Premium | VELO8, Measure (%), Aggregation Average, View Average, Moving Average Window 1 |
| Aggregated Liquidations | VELO8, Measure Coins, View Standard (longs/shorts) |

Velo docs: Premium = "Mark price vs. index price as reported by each exchange", in dollars
or percent; View chooses the bar's average or last value. Funding is shown "as it updates",
i.e. the running predicted rate, not the last settled one. Funding spend = rate × OI.

Open points to confirm in Phase 0 by comparison (not guessable from the docs): the meaning of
Volume "View: Cumulative…" (assumed: venues summed into one series per bar; the other option
probably splits by venue), and whether Premium "Average" is equal-weight over venues present
on that bar (assumed yes).

## 3. Inventory (main @ 8c489c3) and gap analysis

### 3.1 What exists

| Area | Where | What it does |
|---|---|---|
| Aggregated OI recorder | `bins/server/src/open_interest.rs`, `migrations/V3__open_interest.sql` | 15 venues incl. coin-margined (`OiVenue::ALL`), polled every 15 s, one row/min/venue in coins; backfilled 29 d (Binance/Bybit 5-min, OKX ~5 d); thinned 7 d minutes → 35 d 5-min → hourly; closed days filed to `archive.rs` (`OPEN_INTEREST`, 15 columns). `GET /api/open-interest?coin&step&from&venues` returns OHLC per step. Coins: `TRADOOR_OPEN_INTEREST` (BTC,ETH,SOL,XAU) + up to 40 requested by charts. |
| OI study (native) | `web/src/engine/open-interest.ts`, `web/src/lib/study-schema.ts` (`oi`) | Venue checkboxes, Coins/USD, Candles/Line. |
| Aggregated funding recorder | `bins/server/src/funding.rs`, `V60` (`funding`) | 5 venues (Binance/Bybit/OKX USDT, Deribit, Hyperliquid), polled every 60 s, running rate → %/8h, **weighted by OI and stored already aggregated** (one row/coin/min). 30 d backfill from settled rates (hourly). `GET /api/funding`. Archive `FUNDING` (1 column). |
| Aggregated liquidations | `bins/server/src/liquidations.rs`, `hl_liquidations.rs`, `crates/venues/src/feed.rs` (`LIQUIDATION_FEEDS`, 13 + Hyperliquid fills), `V2`, `V60` (`liquidation_minute`) | Server sockets for tickers in `TRADOOR_LIQUIDATIONS` (BTCUSDT,ETHUSDT,SOLUSDT,XAUUSDT); raw rows 24 h; **minute sums over all exchanges together** (no per-venue split), kept 400 d, archive `LIQUIDATIONS`. `GET /api/liquidation-history`. Linear USDT perps only (Binance `forceOrder` on fapi, Bybit `allLiquidation.<TICKER>` linear, OKX `-USDT-SWAP` only). |
| Served kinds for Frost | `web/src/engine/served.ts` | `oi`, `funding`, `liquidations[-usd]`, `longshort*` readable as markets in Frost Script (`close("funding:ETH")`), folded into chart bars, topped up every 30 s. No venue selection except `oi`. |
| Frost built-ins | `crates/frost-script/sources/aggregatedvolume.frost`, `aggregatedfunding.frost`, `aggregatedliquidations.frost`, `coinbasepremium.frost`, `cvdaggregated.frost`; registry `web/src/lib/formula-sources.ts` | Volume: one histogram, Perp/Spot/Both, per-exchange checkboxes, USD = `volume × close`, linear perps and spot only. Funding: hours input, Average/Close. Liquidations: longs/shorts/net. Coinbase premium: Coinbase vs Binance close. |
| Other-market loading (client) | `web/src/engine/others.ts`, `web/src/lib/other-markets.ts` | Any catalogue market's klines loaded and folded to chart bars; history from `/data` archive or exchange REST. |
| Market catalogue | `crates/venues/src/*.rs` (e.g. `okx.rs:104` filters `ctType == linear`) | Perps are **linear only**: no Binance COIN-M, Bybit inverse, OKX `-USD-SWAP` markets exist in the client. |
| Metrics archive | `bins/server/src/archive.rs` | Closed days → `{data}/metrics/{kind}/{COIN}/{step}/{period}.tds.gz`; DB keeps only open days. |
| VPVR | study `vpvr` | Exists (Velo's right-hand profile). |

### 3.2 Gap per pane

| Pane | Status | Gap to Velo parity | Data per exchange |
|---|---|---|---|
| 1 Volume + Spot Volume | **partly** | One histogram, not two series; no coin-margined perps (3 of VELO8 missing); USD is `volume × close` (approximation) instead of each venue's quote/USD volume. | Linear + spot: exact klines with deep REST history (client). Inverse perps: klines exist with deep history (Binance `dapi` klines, Bybit `category=inverse`, OKX `-USD-SWAP` candles) but the catalogue lacks them. |
| 2 Open Interest | **exists, one bug** | VELO8 = OI bits `255`, but `oiVenues` maps `255/511/4095` to "all 15" (`web/src/engine/open-interest.ts:39`, legacy migration), so Velo's set cannot be chosen; default is all 15. | Recorded. History: Binance/Bybit 29 d backfill, OKX ~5 d, Deribit/Hyperliquid none before recording. |
| 3 Funding | **partly** | Missing 3 coin-margined venues; stored pre-aggregated, so no venue selection and weights cannot be recomputed; per-1h scaling exists via script input, default 8h. | Running rate: REST current on all 8. Settled history: Binance fapi/dapi, Bybit linear/inverse, OKX, Hyperliquid, Deribit (verify depth Phase 0). |
| 4 Premium | **missing** | No mark/index recording at all. | Current mark + index: Binance `premiumIndex` (fapi/dapi, all symbols in one call), Bybit tickers (`markPrice`, `indexPrice`, all symbols), OKX `mark-price` + `index-tickers`, Deribit ticker (`mark_price`, `index_price`), Hyperliquid `metaAndAssetCtxs` (`markPx`, `oraclePx`). History candidates: Binance `markPriceKlines` + `indexPriceKlines` (1m, deep), Bybit `mark-price-kline` + `index-price-kline`, OKX `history-mark-price-candles` + `history-index-candles`, Hyperliquid `fundingHistory` (hourly `premium`), Deribit index/mark chart data — **all to verify in Phase 0**. |
| 5 Liquidations | **partly** | No per-venue minutes (cannot filter to VELO8; today sums Bitget, Gate, HTX, … too); no coin-margined feeds; only 4 tickers recorded. | WS only, history starts when recording starts. Binance `forceOrder` sends at most one order per symbol per second (lossy; Velo uses the same source, so parity holds, but sums are a lower bound). Bybit `allLiquidation` full. OKX `liquidation-orders` (SWAP covers inverse too). Deribit via trade flags. Hyperliquid via fills (`hl_liquidations.rs`). |

## 4. Approaches considered

**Premium source**
- A. Frost script, per venue `close(perp)/close(spot) − 1`. Rejected: measures last trade vs one
  spot market, not mark vs index; excludes Hyperliquid/Deribit; noisier. Fails "valid".
- **B. Server recorder of each venue's mark and index (chosen by Thorben).** Same basis the
  venues compute funding from, matches Velo's definition, backfillable from mark/index klines.

**Where aggregation happens**
- Store aggregated only (today's funding). Rejected: venue checkboxes impossible, weights frozen.
- **Store per venue, aggregate at query time (chosen, my call).** Like OI today. Server
  computes the aggregate for the requested venue set and weighting, so the client stays thin
  and every chart gets identical numbers.

**Volume**
- Server recorder of volume per venue. Rejected: exchanges already keep exact, deep kline
  history; recording would duplicate it and cost Pi storage.
- **Client-side from klines (chosen, my call)**, adding coin-margined perps as *hidden*
  markets readable by Frost (not listed in symbol search), and reading each venue's own
  quote/USD volume for "Dollars".

## 5. Architecture

### 5.1 Perp metrics recorder (new, server) — funding + premium per venue
- New module `bins/server/src/perp_metrics.rs` (own file; upstream-merge friendly). Reuses
  `open_interest::{Coin, Http, OiVenue}` and the OI coin list (`open_interest_coin`).
- Venues: VELO8 (= `OiVenue` first eight ids: `binance-usdt, bybit-usdt, okx-usdt, deribit-usd,
  hyperliquid-usd, binance-usd, bybit-usd, okx-usd`). The enum already covers them.
- Poll every 15 s; one request per venue *family* returns all symbols where the API allows
  (Binance fapi/dapi `premiumIndex`, Bybit linear/inverse tickers, Hyperliquid
  `metaAndAssetCtxs`, OKX `mark-price`/`index-tickers`/`funding-rate`), Deribit per instrument.
  ≈ 10–14 requests a minute independent of the number of coins.
- Each minute keeps the minute's **average and last** of mark, index and funding per venue
  (Velo offers both Average and Close views), written as one row:
  `perp_minute(coin, venue, time, mark_avg, mark_last, index_avg, index_last, funding_avg, funding_last, samples)`.
  Funding stored as the venue's raw rate for its own interval plus interval hours
  (normalised at query time to any "scaled per" hours).
- Backfill on first sight of a coin from mark/index klines and settled funding (depth per
  Phase 0 findings); backfilled rows are flagged (`samples = 0`) so coverage can show them.
- Retention as OI: minutes 7 d → 5-min to 35 d → hourly; closed days filed via `archive.rs`
  as new kinds `premium` and `funding-venue` (per-venue columns, like `OPEN_INTEREST`).
- Existing `funding` table/recorder stays untouched until Phase 2 has passed its comparison;
  then `funding.rs` reads from `perp_minute` (or is retired), one change, own commit.

**Definitions computed at query time**
- Premium % per venue per minute = `(mark − index) / index × 100` (Average view: from the
  `_avg` columns; Close view: `_last`).
- Aggregated premium = equal-weight mean over the venues present in that bucket (Velo
  "Average"); option "OI-weighted" (improvement) uses the OI recorder's weights.
- Aggregated funding = Σ(rate_v × OI_v_usd) / Σ OI_v_usd over present venues, rate scaled to
  the requested hours; OI in USD so coin- and stablecoin-margined venues weigh comparably
  (Phase 0 checks whether Velo weighs in coins or USD; switch accordingly).
- Bars longer than a minute: Average view = mean of minute values; Close = last minute.

**API**: `GET /api/premium?coin&step&from&venues&agg=avg|oi&view=avg|close` and
`GET /api/funding?…&venues&view` (new params; old call shape keeps working). Both return
per-bucket value plus a coverage bitmask (venues present).

### 5.2 Liquidations per venue (server change)
- New table `liquidation_venue_minute(coin, venue, time, long_qty, short_qty, long_usd, short_usd)`,
  written by the same writer in `liquidations.rs` beside `liquidation_minute` (kept for
  compatibility). Archive kind `liquidations-venue`.
- Add coin-margined feeds: Binance `dstream` `forceOrder` (contracts × face value → coins),
  Bybit inverse `allLiquidation`, OKX inverse from the existing SWAP channel (`-USD-SWAP`,
  ctVal in USD). Venue ids aligned with `OiVenue` ids so one VELO8 bitmask works everywhere.
- `GET /api/liquidation-history` gains `venues`; default VELO8.
- Coins: `TRADOOR_LIQUIDATIONS` extended (config on the Pi, not code) to the agreed list.

### 5.3a Volume on the server (decided 2026-12-26, replaces 5.3)
Thorben chose to move volume to the server after Phase 1 showed the client-side pane loads
nine extra market histories and streams per chart (over the §5.7a budget).
- New module `bins/server/src/volume.rs`, coins = the OI recorder's coins.
- Twelve markets: VELO8 perps + VELO_SPOT4. Each minute it reads the last three 1-minute
  klines of each (closed minutes corrected, the forming one overwritten) and upserts one row
  per coin and minute into `volume_minute(coin, time, <base, quote> per market)`.
- Units per market (from the klines, see `.claude/docs/velo-reference/endpoints.md`): base in
  coins of the chart coin, quote in dollars; exact where the venue reports quote or contract
  value; Coinbase and Hyperliquid report base only, their dollars are base × typical price.
- Closed days go to the metric files (archive kind `volume`, 24 columns, summed); the table
  holds open days only. Backfill on first sight: 16 days of 1-minute klines (a 15m chart's
  1,500 bars) and 400 days of hourly klines, throttled, under anything recorded.
- `GET /api/volume?coin&step&from&to&venues` → per step the summed `base` and `quote` over
  the requested markets, plus `since`. Served kinds `volume` (coins) and `volume-usd`, with
  the venue list syntax of §5.4 (`volume-usd:BTC@binance-usdt,…`).
- The pane `velovolume` reads two served names (perps, spot); no other markets in the browser.
- Phase 4's hidden inverse markets in the browser are dropped.

### 5.3 Volume (client) — superseded by 5.3a
- Coin-margined perps as hidden other-markets: Binance `dapi` (`BTCUSD_PERP`), Bybit
  `inverse` (`BTCUSD`), OKX `BTC-USD-SWAP`. Klines: volume in contracts → coins via contract
  value; USD volume = contracts × face value (exact), linear = quote volume field where the
  venue provides it (Binance `q`, Bybit `turnover`, OKX `volCcyQuote`), else `volume × close`
  marked approximate.
- Frost: new built-in `tradoor.velovolume` (or extend `aggregatedvolume` with a "Velo" preset
  and "Two series" view): perp series over VELO8, spot series over VELO_SPOT4, Dollars default.
  Needs a Frost accessor for quote volume (`quotevolume(market)` or a served column) — the
  builder picks the smaller change in `crates/frost-script` / `others.ts`.

### 5.4 Panes in the study system
- Funding, Premium, Liquidations as Frost built-ins reading served kinds; served names gain
  a venue list, e.g. `premium:BTC@binance-usdt,bybit-usdt,…` (exact syntax builder's call; must
  be parseable by `readServed` and cacheable per venue set). Venue checkboxes in the script
  inputs, same labels and order as Velo.
- OI stays the native `oi` study; fix the bitmask so VELO8 is selectable (new encoding with a
  version marker for saved layouts, so old "255 meant all of then" layouts still widen and new
  explicit choices don't). Default for a newly added OI study: VELO8, Coins, Candles.
  *Deferred (2026-12-26, review Minor 4):* the default of a newly added OI study stays all 15
  venues for now. Saved layouts keep the bare default token, so changing the default would
  silently move every existing OI study to 8 venues. VELO8 comes from the Velo view (Task 4.3) or
  a "save as default". To be decided before Task 4.3.
- Every pane's legend shows `n/8 venues` for the hovered bar; a bar with a missing venue is
  drawn dimmed. Hover detail lists the missing venues.
- "Velo view": one entry in the indicator picker that adds all five panes with Velo defaults
  (last phase).

### 5.5 Units and normalisation
- OI: coins (default) or USD (coins × mark at the bucket close, already in the OI recorder).
- Funding: % per N hours, N default 1 (Velo), running rate.
- Premium: % (default) or USD (`mark − index`, aggregated the same way).
- Volume: Dollars default; Coins option. Liquidations: Coins default (Velo), Dollars option.
- Timeframe bucketing: server steps 1m/5m/15m/30m/1h/1d (existing `STEPS`), folded client-side
  into chart bars as `served.ts` does today; bar boundaries UTC as the rest of tradoor.

### 5.6 Pi cost estimate (Raspberry Pi, PostgreSQL 18, native)
Assumptions: 10 coins, VELO8, row ≈ 130 B incl. PK index.
- `perp_minute`: 8 × 1,440 = 11.5 k rows/coin/day → ≈ 1.5 MB/coin/day → **≈ 15 MB/day**; DB holds
  open days only (archive files the rest): DB steady state ≈ 7 d minutes ≈ 105 MB + 5-min rows
  ≈ 25 MB; archive files (compressed TDS) ≈ 1–2 MB/day.
- `liquidation_venue_minute`: sparse (only minutes with a hit); worst case 11.5 k rows/coin/day,
  typical < 2 k → **< 3 MB/day** for 10 coins.
- Backfill once per coin: ≈ 30 d × 1,440 × 8 rows ≈ 350 k rows/coin (≈ 45 MB), throttled.
- CPU: ≈ 14 HTTP requests/min + JSON parse (all symbols in a few calls) and one batched
  upsert per minute: well under 1 % of a Pi 5 core. Liquidation parse adds negligible load.
- Connections: +2–3 websockets (Binance dstream, Bybit inverse; OKX reuses its socket); DB
  pool unchanged.
- Client: hidden inverse markets add up to 3 kline series per chart using the volume pane.

### 5.6a Pi cost, measured (2026-12-26, details in `.claude/docs/velo-reference/results.md`)
Branch (e1961fc) against the baseline before the new recorders (c7d5f25), both `--release`,
10 coins, same database contents, 57 min steady state on an Apple M5 Pro:
- CPU **+0.18 % of a core** (≈ +0.8 % of a Pi 5 core at a 4.5× single-core ratio; budget < 2 %).
- RSS **+2 MB** (noise; budget < 40 MB). Postgres connections unchanged; +8 TCP sockets.
- DB: `perp_minute` ≈ 16 MB/day, `volume_minute` ≈ 7 MB/day, `liquidation_venue_minute` sparse;
  open days only (≈ 25 MB steady); metric files ≈ 1.7 MB/day for 10 coins.
- Requests: one small request a coin per venue family the OI recorder does not already read
  (Binance USDT premium, OKX index), OKX marks for every swap in one; all-symbol answers were
  measured and rejected for bandwidth (≈ 800 MB/day vs ≈ 130 MB/day).

### 5.6c Accuracy before Velo parity (Thorben, 2026-12-27)
- The panes show the market as exactly as tradoor can, not as Velo shows it. Funding drives
  buy and sell decisions here, as the sign of whether perps or spot move the market.
- Bybit's open interest stays one-sided (`singleOpenInterest`). Velo counts both sides, so
  tradoor's VELO8 OI is lower by Bybit's figure (≈ 12 % for BTC).
- Funding stays weighted by each venue's one-sided OI, Hyperliquid included. Velo's average
  comes out lower: per-venue rates match, but Velo appears to leave Hyperliquid out or give it
  less weight (results.md, 2026-12-27).
- A comparison with Velo counts as within tolerance where the gap is explained by these two.
- An hourly funding check (`funding_check.rs`, at :30) reads every venue's running rate again by
  a second road (the period from next settlement less last settled; Hyperliquid's period from
  `predictedFundings`) and holds it against the last stored reading. It warns on a venue apart
  (more than 0.00005 %/h and 20 %), on a rate the venue has and nothing stored, and on a stored
  rate it could not read again; one summary line an hour. First live runs, 9 coins: 58 agree,
  0 apart, 14 not listed.
- OKX's funding, read every two minutes, stands for ten at most: a rate no longer read is not
  stored as the venue's.

### 5.6b Load after the review fixes (2026-12-27, details in results.md)
- Volume and perp metrics keep `TRADOOR_OPEN_INTEREST`'s coins only (Thorben), so the load is
  what the list makes it.
- Catch-ups and backfills run in turn, after a 2 min wait, within 15 % of each exchange counted
  inside the server's share.
- 9 coins, steady: OKX 171 of 300 a minute with none held back; Hyperliquid 418 of 600 weight.
  About +11 OKX a minute per coin, so keep the list at about 15 or fewer.
- First run ≈ 6 h for 9 coins.

### 5.7a Efficiency budgets (Thorben, 2026-12-26: as efficient as possible on mobile and on the Pi)
Binding for every phase; each phase's acceptance measures them.

Client (mobile first):
- A served pane (OI, funding, premium, liquidations) costs one compact columnar HTTP request
  on load and one small top-up per 30 s; no websocket of its own; aggregation, weighting and
  coverage are computed on the server, never in the browser.
- Requests sized to the chart: step = largest server step ≤ bar, only the bars the chart holds
  (existing `served.ts` logic); hidden or off-screen panes neither fetch top-ups nor compute
  (existing rule for studies extended to served kinds).
- One request on load means one while the chart's history comes in chunks (2026-12-28, plan
  `2026-12-28-served-pane-history.md`): a served pane asks back as far as the history is loading,
  and later only for the steps before those it holds (scrolled back, or a script deepening the
  series); a new step starts over. OI re-reads the resulting range to calibrate venue joins together.
  An older request for an endpoint with coarse archive rows includes the end of the UTC day at the seam.
- Volume pane: every extra market is a kline series plus a stream. Budget on a mid-range
  phone (Chrome remote profile, 4× CPU throttle): adding all five panes costs ≤ 10 % more
  frame time, ≤ 30 MB more JS heap, ≤ 15 requests on first load. Phase 1 measures the
  client-side volume pane against this budget; if it exceeds it, volume moves to a served kind
  (server sums per-venue minute volume from klines it polls once a minute for the coin list)
  and Phase 4's hidden inverse markets are dropped in favour of the server.
- Frost scripts: venue lists built from inputs once (not per bar), as `cvdaggregated` does.

Server (Raspberry Pi):
- Polls use all-symbol endpoints (one request per venue family regardless of coin count);
  one batched upsert per minute per table; no per-request exchange calls.
- Responses cached in memory per `(kind, coin, step, venues, view)` for 15 s and shared by all
  clients (pattern: `liquidations.rs` `STATS_FRESH`); long ranges read from the hourly/daily
  archive files, not from minute rows.
- Queries index-backed and bounded (`MAX_BUCKETS`); aggregation in one pass over rows.
- Budget: average CPU added by all new recorders and endpoints < 2 % of one Pi core, RSS
  < 40 MB extra, DB open-day footprint per §5.6; measured on a local build under
  `--release` with the coin list and documented in `results.md`.

### 5.7b Fork tables without migration files (ruling 2026-12-26)
refinery (0.9, `abort_missing` and `abort_divergent` on) refuses to start when an applied
version is missing from the files, when a file has a version at or below the latest applied
one, or when one version has two names. A fork migration `V72` collides with upstream's next
one; a high `V9001` makes every later upstream migration "missing". So the fork's new tables
(`volume_minute`, `perp_minute`, `liquidation_venue_minute`) are created by their own module at
start with `CREATE TABLE IF NOT EXISTS`, and never through `migrations/`.

### 5.7 Upstream merge friendliness
- New code in new files (`perp_metrics.rs`, new Frost sources, new migration); edits to
  existing files limited to registration lines (`api.rs` routes, `main.rs` start, `archive.rs`
  kinds, `feed.rs` feed list, `formula-sources.ts`, `served.ts` name regex).
- Migration numbering: refinery (`crates/store/src/db.rs`) applies `V<n>` in order and refuses
  divergence; upstream may add `V72`. Builder must choose a numbering that survives upstream
  merges (check refinery's `set_abort_missing`/ordering behaviour) and document it.

## 6. Validation (acceptance for every pane)
- Phase 0 builds `scripts/velo-compare` (or a test fixture) printing tradoor's value for a coin,
  timeframe and list of timestamps from the local API.
- Reference values: Thorben reads Velo's crosshair values for BTC 15m and 1h at ≥ 10 timestamps
  per pane (screenshots), plus at least one independent check per venue against the exchange's
  own API.
- Tolerances (proposal, confirm in Phase 0): OI ±1 %; funding ±0.0005 %/h abs; premium ±0.005 %
  abs; volume ±2 %; liquidations: Binance-dominated minutes within ±10 % (lossy source),
  per-venue totals otherwise ±2 %. Deviations beyond tolerance are explained in writing or block
  the phase.

## 7. Thorben's decisions (recorded)
1. Premium via server recorder of mark/index (B), not client-side approximation. (2026-12-25)
2. Acceptance by comparison against Velo for every pane. (2026-12-25)
3. Venues: Velo's sets as default — VELO8 for derivatives, VELO_SPOT4 for spot (screenshots
   2026-12-26); broader sets only as labelled opt-in.
4. Coins: one shared list for all panes — BTC, ETH, SOL, XRP, BNB, DOGE, HYPE, SUI, XAU — plus
   coins requested by charts as OI does today.
5. Units/defaults: as Velo shows them (OI coins/candles, volume dollars, funding % per 1 h
   close, premium % average, liquidations coins).
6. Order: Phase 1 client-only parity of existing panes, Phase 2 perp metrics recorder
   (premium + funding per venue), Phase 3 liquidations per venue + coin-margined, Phase 4
   coin-margined volume + "Velo view".

## 8. Left to the builder
Exact served-name syntax; bitmask versioning scheme; whether `aggregatedvolume` is extended or
a new script added; the Frost accessor for quote volume; migration numbering scheme; how
coverage is drawn (dim vs hatch) within existing pane styling.
