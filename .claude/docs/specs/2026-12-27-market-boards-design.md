# Market-state boards for BTC day and swing trading — design

Date: 2026-12-27 · Status: design, direction approved (data scope A, board proposal without corrections) ·
Branch: `ThorbenD/market-boards` (based on `ThorbenD/aggregated-panes`, not yet merged)

## 1. Intent

Thorben wants one or more boards that show a fixed indicator set together with the price chart, so the
state of the BTC market can be read reliably for day trades and swing trades. Today that read is put
together by hand from several charts and Velo. Every board answers four questions at a glance:

1. **Regime**: is BTC trending or ranging, and is a squeeze building?
2. **Driver**: is spot or leverage moving it?
3. **Zones**: where are the levels price reacts to?
4. **Timing**: is there a trigger now?

### Goals
- Two boards, **Swing BTC** (1D / 4h) and **Day BTC** (15m / 5m / 1h), each opened as a desktop of its own
  from the Layouts menu, with the indicator set below, in a calm and fixed arrangement.
- A one-line **state strip** on the main chart that answers the four questions in words, from the same
  numbers the panes show.
- The same board on an iPhone (390×844): the main chart, the strip and two panes open, the rest folded.
- New data only where the question cannot be answered otherwise. That means server CVD split into spot
  and perps, Deribit DVOL and the annualised basis of dated futures (scope A, §7).

### Non-goals
- Options skew, ATM IV and options OI by strike. These come in a later phase that needs its own approval (§6, Phase 6).
- ETF and stablecoin flows, DXY, ES. There is no free source the server may keep. The VIX, US02Y and
  TOTALES already exist and stay reachable from the indicator picker, but they are not on a board.
- Signals that trade. The strip describes the state of the market. It does not place orders and does not
  promise an edge.
- Coins other than BTC on the boards' defaults. A board follows the ticker you pick, and its served panes
  work for every coin in `TRADOOR_OPEN_INTEREST`.

### Anti-goals (a failure even if it works)
- A board so full that the price chart is no longer the main thing: on a phone, the price pane gets less
  than half the screen.
- A state word with nothing behind it on the chart. Every word in the strip must be traceable to a pane
  or level on the same board.
- A board that silently costs a phone what the Velo volume pane cost before it moved to the server: many
  extra market streams in the browser.
- Applying a board overwrites the desktop Thorben is working in.

## 2. How it works today (inventory, branch `ThorbenD/aggregated-panes` @ a22a3e3)

- **Layouts** (`web/src/workspace/presets.ts`): `LayoutPreset { id, name, note, build() }` returns a
  `root` split tree, panels, links and sync. The Layouts menu (`components/LayoutsMenu.tsx`) applies one
  to the desktop on screen through `applyLayout`, which replaces that desktop's panels. Watchlists and
  the theme are kept.
- **Desktops** (`workspace/desktops.ts`): up to ten per workspace. Only the one on screen draws or
  streams, so an extra desktop costs nothing while it is not shown.
- **Chart state** (`workspace/model.ts` `ChartPanelState`):
  - `studies` holds the study tokens. Native ones look like `rsi:14`; Frost built-ins are
    `fx-tradoor.<id>:<inputs>`.
  - `hidden` and `removed` cover the built-in layers `ribbon`, `ema200`, `volume` and `liquidations`.
  - `paneWeights` gives the pane heights (`price:3,…`). `paneShut` folds panes, and `paneMax` maximises one.
  - `heat` switches the heatmap on, `footprint` the footprint.
  - `legendShut` folds the legend.
- **Phone** (`workspace/MobileShell.tsx`): it shows one chart (the focused one, else the first) or two
  stacked charts (a per-desktop browser preference, `phonePair:<desktop>`). The other panels open as sheets.
  The saved layout is left untouched.
- **Served kinds** (`web/src/engine/served.ts`): `oi`, `funding`, `premium[-usd]`, `liquidations[-usd]`,
  `volume[-usd]`, `longshort*`. Names take a venue list and an aggregation (`premium:BTC@…~avg`), cost one
  request on load plus a 30 s top-up, and are aggregated on the server.
- **Net taker flow** (`bins/server/src/flow.rs`, `flow_minute`): exact buy and sell USD per minute from the
  trade streams of 36 BTC markets, spot and perp apart, Binance, Bybit, OKX, Coinbase, Hyperliquid and
  Deribit included. Kept for **48 h** only (`KEPT_MS`). BTC and ETH are always followed.

## 3. Gap analysis

Key to the cost columns. **Pi** means added load on the Raspberry Pi 5 server. **Phone** means the cost of
showing it on a mid-range phone. "Served" means one request on load plus a 30 s top-up.

| # | Indicator | Status | Where it is / what is missing | Data source | Pi cost | Phone cost |
|---|---|---|---|---|---|---|
| 1 | Trend filter: EMA 200 on the chart's timeframe | **exists** | built-in layer `ema200`, native `ema` | chart klines | none | negligible |
| 1 | Trend filter: 1D EMA 200 read on a 4h or 15m chart | **partial** | Frost `timeframe("1d", …)` can read it; no study shows it. Goes into the state strip (Phase 2) | chart klines of the higher timeframe (client) | none | one extra kline series of the higher timeframe |
| 1 | 4h Supertrend | **exists** | native `supertrend` | chart klines | none | negligible |
| 1 | ATR | **exists** | native `atr` (pane), Frost `atr` | chart klines | none | negligible |
| 1 | Bollinger bandwidth / squeeze | **partial** | `bb` and `keltner` draw the bands only; no width, no squeeze flag. Goes into the state strip as "Squeeze" (BB inside Keltner, or the width in the lowest 20 % of 120 bars); no extra pane | chart klines | none | negligible |
| 2 | CVD split into spot and perps | **partial** | `tradoor.cvdaggregated` with "Perp" and "Spot", one instance each: exact only where the venue reports taker buys, and **one market stream per venue in the browser** (8 for VELO8 linear plus VELO_SPOT4), over the §5.7a budget. **New: served `cvd` from `flow_minute`** (Phase 3) | server trade streams (exist), kept longer | small: one aggregate row per coin per minute plus archive files | served |
| 2 | OI (VELO8) | **exists** | native `oi`, explicit `x255` | server recorder | exists | served |
| 2 | Funding (VELO8, OI-weighted) | **exists** | `tradoor.velofunding` | server `perp_minute` | exists | served |
| 2 | Premium (VELO8) | **exists** | `tradoor.velopremium` | server `perp_minute` | exists | served |
| 2 | Annualised basis of dated futures | **missing** | the market catalogue filters dated futures out (`binance.rs:171`, `bybit.rs:94`). **New basis recorder** (Phase 4) | Binance COIN-M quarterlies (`dapi` premiumIndex/klines), Deribit futures (ticker, chart data), OKX `FUTURES` (mark, index), front and next quarter | about 4 requests a minute, 1 row/min/venue/expiry | served |
| 2 | Coinbase premium | **exists** | `tradoor.coinbasepremium` (Coinbase vs Binance close) | two spot klines (client) | none | two extra kline series (within budget) |
| 3 | VRVP / SVP | **exists** | native `vpvr`, `svp` (Asia/EU/US, yesterday's levels, standing) | klines (client) | none | moderate (1m candles for SVP) |
| 3 | Prior-session value areas | **exists** | `svp` "Yesterday's levels", `vwaplevels` (prior week/month VA) | klines | none | small |
| 3 | Naked POCs (untested POCs of past sessions) | **missing** | new SVP option "Naked POCs": a POC carried to the right until price trades through it (Phase 2) | 1m klines (client, as SVP) | none | negligible on top of SVP |
| 3 | Weekly / monthly open, Monday high and low | **exists** | Frost `keylevels` | klines | none | small |
| 3 | Previous day and week high and low, daily open | **missing** | new Frost `tradoor.htflevels` (Phase 2); a new file, not an edit of upstream `keylevels` | `timeframe("1d"/"1w", …)` (client) | none | small |
| 3 | Asia, London and NY session ranges | **exists** | native/Frost `sessions` | klines | none | negligible |
| 3 | Anchored VWAP with bands | **exists** | drawing tool `avwap` (bands), studies `vwap` (bands, period anchors) and `avwap` | klines | none | small |
| 3 | Order-book heatmap levels | **exists** | chart `heat` | server heatmap | exists | moderate (heatmap stream); off on the phone by default |
| 3 | Footprint | **exists** | chart `footprint` | server footprint | exists | moderate; desktop board only |
| 3 | Estimated liquidation levels | **exists** | native `liqmap` (server estimate from OI rises, 5–100×) | server `liq_map.rs` | exists | one request |
| 4 | WaveTrend | **exists** | `tradoor.wavetrendmtf` (MTF, Day/Swing panel) | klines plus higher timeframes | none | moderate (several timeframes; its own `barsBack` inputs) |
| 4 | RSI, MACD | **exists** | native `rsi`, `macd` | klines | none | negligible |
| S | Deribit DVOL | **missing** | **new recorder** (Phase 4), served `dvol` (OHLC) | Deribit `public/get_volatility_index_data` (resolution 1m…1D, deep history, backfillable) | 1 request a minute plus a one-off backfill | served |
| S | ATM IV, 25-delta skew | **missing** | Phase 6, needs separate approval | Deribit `get_book_summary_by_currency?kind=option` (≈300 KB a call) | 1 call / 5 min; history only from the start of recording | served |
| S | Options OI by strike around expiry | **missing** | Phase 6, same recorder | same | same | one request |
| S | Liquidations (VELO8) | **exists** | `tradoor.veloliquidations` | server | exists | served |
| C | Long/short ratio | **exists** | `tradoor.longshortratio` | server `long_short.rs` | exists | served |
| C | ETF / stablecoin flows | **missing / partial** | stablecoin market cap as `index:TOTALES` exists; no ETF flows. Not on a board | — | — | — |
| C | DXY, yields, ES | **partial** | `index:US02Y`, `index:VIX` exist; DXY and ES have no free source. Not on a board | — | — | — |

## 4. Approaches considered

**What a board is**
- A. One large chart with every pane. Rejected: 10+ panes leave no price chart. It fails the first anti-goal.
- **B. A layout preset applied to a new desktop (chosen).** It reuses `LayoutPreset` and desktops. A board
  is a few charts with fixed studies, and inactive desktops cost nothing. Thorben's current desktop stays.
- C. A new native "board" panel type with its own rendering. Rejected: a lot of new UI, and the phone
  shell already knows how to show charts.

**State strip**
- A. Native SolidJS component. Rejected: it would duplicate indicator logic in TypeScript, and alerts
  could not read it.
- **B. Frost built-in `tradoor.marketstate` drawing a panel (chosen).** WaveTrend shows that Frost panels
  can draw on the chart, and a Frost script can read served kinds and higher timeframes. It works the same
  on a phone ("Mobile" style), and its rules are readable in its source.

**CVD split**
- A. Two `cvdaggregated` instances in the browser. Rejected for the boards: about 12 extra market
  streams per chart.
- **B. Served `cvd` from the server's existing `flow_minute` (chosen, scope A).** The flow is exact (from
  trades), it is already streamed for BTC and ETH, and the server only has to keep it longer and
  aggregate it per coin.

## 5. Design

### 5.1 Boards as layouts
- New entries in the Layouts menu under a heading "Boards": **Swing BTC** and **Day BTC**. Picking one
  **adds a desktop** named after the board and switches to it. If the ten desktops are all in use, the
  menu asks first, like `surplus` in templates. It never replaces the desktop on screen.
- Code: a new file `web/src/workspace/boards.ts` (fork file). `presets.ts` and `LayoutsMenu.tsx` get only
  registration lines.
- All charts on the green link (one ticker, default `binance-perp:BTCUSDT`), each at its own timeframe.
  Sync: symbol on, crosshair on, interval and time off.
- No side panels by default (calm); watchlist and alerts stay reachable from the menu. Legends open on
  the main chart and folded on the others.
- Venue sets are explicit (`oi:x255…`), so the deferred OI default (aggregated-panes spec §5.4) does not
  matter here.

### 5.2 Swing BTC (desktop)
```
┌──────────────────────────── 1D · BTCUSDT ───────────────┬──────── 4h ─────────────┐
│ STATE  Trend ↑ · Spot-led · Above PDVA · WT long 2d     │ Supertrend, EMA 200     │
│ price: EMA200, HTF levels (PW H/L, M/W open),           │ SVP off, sessions off   │
│ VWAP levels, VRVP right, liq levels (30 d)              │ price            (3)    │
│                                        (4)              │ Premium          (0.8)  │
│ CVD spot / perp                        (1.1)            │ Liquidations     (0.8)  │
│ OI VELO8 candles                       (1)              │ WaveTrend        (1)    │
│ Funding %/8h avg                       (0.8)            │ RSI 14           (0.7)  │
│ DVOL · basis (Phase 4)                 (0.8)            │                         │
│ WaveTrend MTF (panel off)              (1)              │                         │
└─────────────────────── 62 % ────────────────────────────┴──────── 38 % ───────────┘
```
- 1D main chart:
  - Price layers: built-in `ema200` shown, `tradoor.htflevels` (previous week H/L, weekly and monthly
    open), `vwaplevels`, `vpvr` (right, 24 % width), `liqmap` (30 days).
  - Panes: `tradoor.cvdsplit` (Phase 3; until then nothing in that slot), `oi:x255` coins/candles,
    `velofunding` (per 8 h, average, because daily bars read better averaged), `tradoor.volbasis`
    (Phase 4), `wavetrendmtf`.
  - State strip in Swing mode.
- 4h chart: `supertrend`, `ema200`. Panes: `velopremium`, `veloliquidations`, `wavetrendmtf`, `rsi:14`.
  MACD is in the board but hidden (one tap in the legend), to keep it calm.

### 5.3 Day BTC (desktop)
```
┌──────────────────── 15m · BTCUSDT ──────────────────┬──── 5m footprint ─────┐
│ STATE  Range · Leverage-led · In PDVA · WT —        │ profile on, VA on     │
│ heatmap, sessions, SVP Asia/EU/US + prior + state,  │                (60 %) │
│ session VWAP ±1/2σ, HTF levels (PD H/L, D/W open),  ├──── 1h context ───────┤
│ naked POCs, liq levels (1 d)              (4)       │ EMA200, Supertrend    │
│ CVD spot / perp                           (1.1)     │ WaveTrend             │
│ OI VELO8                                  (1)       │                (40 %) │
│ Funding %/1h close                        (0.7)     │                       │
│ Premium                                   (0.7)     │                       │
│ Liquidations                              (0.8)     │                       │
│ WaveTrend MTF                             (1)       │                       │
└───────────────────── 58 % ──────────────────────────┴──────── 42 % ─────────┘
```
- 15m main chart:
  - Price: `heat` on, `sessions`, `svp` (Asia/EU/US, yesterday's levels on, standing on, naked POCs on
    from Phase 2), `vwap` (session, bands 1 and 2), `tradoor.htflevels` (previous day H/L, daily and
    weekly open, previous week H/L), `liqmap` (1 day).
  - Panes: `cvdsplit`, `oi:x255`, `velofunding` (1 h, close), `velopremium`, `veloliquidations`,
    `wavetrendmtf`.
  - State strip in Day mode.
- 5m footprint (profile and value area on), and a 1h chart with `ema200`, `supertrend` and `wavetrendmtf`.
  The footprint is not linked by timeframe, only by ticker.

### 5.4 State strip (`tradoor.marketstate`, Frost built-in, Phase 2–4)
One line in the top-left corner of the price pane. On a phone it is two short lines ("Mobile" style, as
WaveTrend's panel has it). Four fields, each a word with a colour (green, red or grey) plus a detail on
hover or tap. The rules are tradoor's own, labelled "our rules, not tested for profit", and every
threshold is an input.

| Field | Rule (defaults) | Swing / Day reference |
|---|---|---|
| Regime | **Trend ↑** if the close is above the 1D EMA 200 and the 4h Supertrend is up; **Trend ↓** if both point the other way; else **Range**. Suffix **· Squeeze** when BB(20, 2) is inside Keltner(20, 1.5) on the chart's timeframe, or the BB width is in the lowest 20 % of the last 120 bars. Detail: ATR 14 as % of price. | same rule on both; the HTF read via `timeframe()`. Thorben's decision (2026-12-28): for this version the Swing board's daily chart reads the Supertrend on its own 1D bars, since a 1D chart cannot read 4h; a 4h Supertrend on Swing stays a later option. |
| Driver | Over a window (Swing 3 days, Day 4 h): Δ spot CVD, Δ perp CVD (USD), Δ OI %. **Spot-led** if spot CVD moves with price and \|Δspot\| ≥ \|Δperp\|. **Leverage-led** if OI rose ≥ 1 % and \|Δperp\| > \|Δspot\|. Else **Mixed**. Flag **· Crowded long/short** when funding is in the top or bottom 10 % of 30 days or premium is beyond ±0.05 %. Phase 2 uses OI, funding and premium only; Phase 3 adds CVD. | window per board |
| Zone | **Above / In / Below** the prior-day value area (Day) or prior-week VWAP value area (Swing); detail: the nearest HTF level and its distance in ATR. | prior day / prior week |
| Timing | The last WaveTrend dot on the chart's timeframe and its age (**WT long 3 bars**), or **—** if it is older than 10 bars. Detail: RSI 14. | chart timeframe |

- It reads only what the board's panes read (same served names, same timeframes), so a word is never
  without a pane behind it.
- It needs no data of its own. Phase 4 adds **· Vol ↑** to Regime on the Swing board when DVOL rose more
  than 10 % in 5 days.

### 5.5 Phone (390×844)
- `MobileShell` shows the board's main chart (the first chart). Pair mode stays available but off.
- The price pane gets at least 55 % of the chart height. The state strip uses the Mobile style.
- Open on the phone: **CVD split and OI** (Day), **CVD split and OI** (Swing). Every other pane is folded
  to its legend row and opens with one tap. Phase 1 has no CVD pane yet, so OI and funding are open.
- The folding is the phone's own. It is kept as a browser preference per desktop, like `phonePair`, so
  the desktop layout keeps all panes open. How the phone fold is stored is the builder's call: a
  preference that `ChartPanel` reads on top of `paneShut`.
- On the phone the heatmap and footprint are off, and VRVP stays narrow (18 %).

### 5.6 New served data (scope A)
**CVD split (Phase 3)**
- `flow.rs` gets a per-coin aggregate. A new table `cvd_minute(coin, time, buy_usd[], sell_usd[])` holds
  one array entry per market of a fixed list: VELO8 linear perps covered by the flow (Binance, Bybit, OKX
  USDT, Deribit, Hyperliquid) plus VELO_SPOT4 (Binance, Coinbase, Bybit, OKX spot). It is created at start
  (`CREATE TABLE IF NOT EXISTS`, aggregated-panes spec §5.7b), written once a minute from the flow
  minutes, and filed to the metric archive (kind `cvd`) for closed days. `flow_minute` keeps 48 h as today.
- `GET /api/cvd?coin&step&from&to&venues` returns summed buy and sell per bucket plus a venue count.
  Served kinds: `cvd:BTC@<ids>` delta in USD, with a column for each side.
- History before recording: none for the server CVD. The pane says "since <date>". Backfilling from
  Binance klines' taker-buy volume is an option for later, labelled when used.
- Coins: BTC and ETH (always followed); others while they are followed (existing `flow` rules).

**DVOL (Phase 4)**
- A new module `bins/server/src/vol_index.rs` reads Deribit `get_volatility_index_data` for BTC and ETH
  every minute (1-minute OHLC), backfilling 1 year hourly and 30 days of minutes on first start.
  Archive kind `dvol`.
- `GET /api/dvol`, served kind `dvol:BTC` (OHLC).

**Basis (Phase 4)**
- A new module `bins/server/src/basis.rs` covers front and next quarterly on Binance COIN-M, Deribit and
  OKX. For each it records mark, index and expiry once a minute. Annualised basis = (mark − index) /
  index × 365 / days to expiry × 100.
- Aggregate: OI-weighted over venues, per tenor (front, next). The roll is the builder's call: switch to
  the next contract when the front has under 7 days left.
- History: Binance `continuousKlines` (`CURRENT_QUARTER`, `NEXT_QUARTER`) plus index klines, and Deribit
  and OKX where they have history (verify).
- `GET /api/basis`, served kind `basis:BTC~front|next`.

**Pane** `tradoor.volbasis`: DVOL as a line on the left axis and front basis % p.a. as a histogram on
the right. If one axis per pane is the Frost limit, there are two thin panes; that is the builder's call.

### 5.7 Efficiency budgets (binding; aggregated-panes spec §5.7a applies)
Client, measured on BTCUSDT in Chrome with a mobile profile (4× CPU throttle):
- **Phone**, board main chart with the strip, against a bare chart: frame time ≤ +15 %, JS heap ≤ +40 MB,
  first-load requests ≤ 15.
- **Desktop**, whole board, against the Classic layout: first-load requests ≤ 35, no market stream beyond
  the charts' own tickers and the served kinds, plus at most 2 for Coinbase premium if added. Idle CPU
  ≤ 1.2× Classic.
- A desktop that is not on screen streams nothing (existing rule; verified).
- `marketstate` adds no request beyond what the board's panes already ask for. It shares the served names
  and `timeframe()` series (cache check in the acceptance), works out its words once per closed bar, and
  only the forming bar on top-ups.

Server (Raspberry Pi 5), measured as in `results.md` (local `--release`, coin list, ≥ 1 h):
- CVD aggregate plus DVOL plus basis together: < 0.5 % of one Pi core, < 10 MB RSS, < 10 exchange
  requests a minute on average.
- DB open days ≈ 1 MB/day (`cvd_minute` for 2 coins, `dvol` and `basis` rows). Archive ≤ 0.5 MB/day.
- Response cache 15 s per `(kind, coin, step, venues)` (existing pattern).

### 5.8 Upstream merge friendliness
New behaviour goes in new files: `boards.ts`, `marketstate.frost`, `htflevels.frost`, `cvdsplit.frost`,
`volbasis.frost`, `vol_index.rs` and `basis.rs`. Edits to existing files are limited to registration
lines and to `flow.rs` (aggregate writer), `MobileShell.tsx`/`ChartPanel.tsx` (phone fold) and the SVP
option in `crates/core` (naked POCs).

## 6. Phasing (detail in the plan)
1. **Boards with what exists.** Swing BTC and Day BTC desktops, phone fold, and the Velo view picker
   entry (taken over from aggregated-panes Task 4.3). Slots for missing panes are left out, not shown empty.
2. **Small client additions.** `htflevels`, SVP naked POCs, and `marketstate` (Regime, Zone, Timing;
   Driver from OI, funding and premium).
3. **Server CVD split.** `cvd_minute`, `/api/cvd`, served `cvd`, `cvdsplit` pane on both boards, and the
   strip's Driver gets CVD.
4. **DVOL and basis.** Recorders, served kinds, the `volbasis` pane on Swing BTC, and the strip's **Vol ↑**.
5. **Measurements and acceptance** (each phase measures its own budget; Phase 5 is the final run of both
   boards on desktop and phone).
6. **Later, separate approval:** options IV, 25-delta skew and OI by strike.

## 7. Thorben's decisions (recorded)
1. Data scope **A** (2026-12-27): server CVD split from the flow minutes with longer retention, plus
   Deribit DVOL and the basis of dated futures. Skew, ATM IV and options OI come in a later phase of
   their own.
2. Board proposal accepted without corrections (2026-12-27): two additional desktops, Swing BTC and Day
   BTC; the state strip as a Frost panel; an iPhone variant with folded panes; the order existing →
   Frost scripts → server CVD → DVOL/basis → options.

## 8. My calls (open for Thorben to correct)
- Boards add a desktop and never replace the one on screen.
- The Velo view picker entry (aggregated-panes Task 4.3) is built in Phase 1 with the boards, and the
  board-and-preset work is owned here from now on.
- Bollinger squeeze lives in the state strip, not in a pane of its own.
- Swing funding shown per 8 h, average; Day funding per 1 h, close.
- MACD is on the Swing board's 4h chart but hidden by default.
- The thresholds in §5.4 are starting values, as inputs. They are tuned with Thorben on live charts in
  Phase 2 acceptance.
- Server CVD has no backfill. History starts with recording.

## 9. Left to the builder
How the phone fold is stored; the exact Frost panel API usage for the strip; how naked POCs are drawn
(line to the right edge, faint); the DVOL and basis pane layout (one or two panes); the roll rule for
basis; the served-name syntax for `cvd` within `served.ts`'s existing pattern.
