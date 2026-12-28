# Market boards — measurements

## Phase 1 (2026-12-27, branch ThorbenD/market-boards on f98bb38)

Setup: local preview (Vite dev, port 5179) against a local `tradoor-server --release` built from this branch
(own Postgres, fresh database, `TRADOOR_OPEN_INTEREST=BTC,ETH`), Orca browser (Electron 45, Chromium 156),
1440×900 and 390×844 (mobile). Local preview, not the deployed state.

### Functional (browser check)
- Swing BTC and Day BTC open as new desktops from Layouts → Boards; the desktop in use stays as it was.
- Swing: 1D with EMA 200, VWAP levels (week, month), VRVP, liquidation levels 30 d, OI VELO8 candles (8 venues),
  funding 8 h average OI-weighted, WaveTrend; 4h with EMA 200, SuperTrend, premium, liquidations, WaveTrend, RSI,
  MACD hidden.
- Day: 15m with heatmap, sessions, SVP Asia/EU/US with yesterday's levels and standing, session VWAP ±1/±2,
  liquidation levels 1 d, OI, funding 1 h close, premium, liquidations, WaveTrend; 5m footprint with profile;
  1h with EMA 200, SuperTrend, WaveTrend.
- Phone 390×844, Day main chart: price pane ≈ 68 % of the chart height (budget ≥ 55 %), OI and funding open,
  premium, liquidations and WaveTrend folded to their legend rows, heatmap off. "Open pane" on premium changes only
  the phone's fold; widened again, every pane is open as on the desktop.
- Velo view in the indicator picker adds OI, funding, premium, liquidations, volume and VPVR once each.

### Cost (partial)
| Desktop | Page-level data requests on load (25 s) | JS heap (page) |
|---|---|---|
| Main (Classic) | 28 | 34.0 MB |
| Swing BTC | 18 | 30.5 MB |
| Day BTC | 26 | 34.2 MB |

- The Orca browser's request log holds the page's own requests only, not those of the chart worker (klines,
  served kinds, exchange streams), so the §5.7 request and stream budgets are **not yet verified**.
- Frame time and idle CPU could not be measured: the Orca browser gives no CPU throttle, and its frames run at
  65–170 ms even on the Classic layout (embedded, not composited on screen), so the numbers say nothing about
  the boards.
- Open: measure with a Chromium that exposes CDP (worker requests, Performance metrics, 4× CPU throttle).

## Phase 2 (2026-12-28, branch ThorbenD/market-boards rebased on 14b6778, v0.15.0.3)

Setup: production build (`vite preview`, port 5180) against a local `tradoor-server --release` from this branch (own
Postgres), headless Chromium 1260 (Playwright) with CDP: every request of the page and its workers counted, desktop
1440×900, phone 390×844 at 3× with touch and 4× CPU throttle. Each run opens the board on a clean desktop list,
reloads, counts the first 25 s, then 60 s idle. Local preview, not the deployed state.

| Run | First-load requests | of them klines (Binance) | served kinds | Idle CPU | Frame avg / p95 | JS heap |
|---|---|---|---|---|---|---|
| Desktop, Classic | 35 | 21 | 0 | 1.07 % | 16.6 / 16.7 ms | 15.7 MB |
| Desktop, Swing BTC | 62 | 30 | 17 | 0.77 % | 16.6 / 16.7 ms | 16.1 MB |
| Desktop, Day BTC | 84 | 47 | 17 | 1.27 % | 16.6 / 16.7 ms | 21.5 MB |
| Phone, Classic | 34 | 21 | 0 | 1.89 % | 16.6 / 16.8 ms | 14.6 MB |
| Phone, Swing BTC main chart | 51 | 29 | 7 | 1.43 % | 16.5 / 16.8 ms | 15.2 MB |
| Phone, Day BTC main chart | 38 | 21 | 1 | 1.59 % | 16.6 / 16.8 ms | 18.6 MB |

Against §5.7 (Classic stands in for the bare chart on the phone; the phone's default chart):
- Phone frame time +0 % (≤ +15 %), heap +4 MB at most (≤ +40 MB): **met**. First-load requests: Day +4 **met**,
  Swing +17 **over** (≤ 15).
- Desktop idle CPU: Swing 0.72×, Day 1.19× Classic (≤ 1.2×): **met**, Day at the edge (an earlier run 0.92×).
  One market stream (Binance), none beyond: **met**.
- Desktop first-load requests over Classic: Swing +27 **met**, Day +49 **over** (≤ 35). What they are: each served
  pane pages back with its chart's history (Day 15m: four pages each of OI, funding, premium and liquidations,
  back to 2026-10), and three charts page their klines, the HTF series with them.
- `marketstate` adds no request: the boards opened with and without it ask for the same URLs (Day identical but
  for the footprint's timestamps; Swing two history pages fewer with the strip, timing). **Met.**
- The earlier Phase 2 runs (before this one) reloaded into whichever desktop the server had last, once a stale
  "Day BTC" holding the Main desktop's layout; not reproduced since (reload right after opening, a second device
  open, a phone context), noted as open.

## Phase 3 · CVD Split against the Flow panel

Local server (`--release`, BTC and ETH recorded) on 2026-12-28, the five closed minutes 10:23–10:27 UTC.
`/api/cvd?step=60000` for the pane's two names, set against the same minutes in `flow_minute`, the table
the Flow panel reads, summed over the same markets:

| Minute | Perp CVD Δ (USD) | Flow, perps | Spot CVD Δ (USD) | Flow, spot |
|---|---|---|---|---|
| 10:23 | −1,050,917 | −1,050,917 | −410,733 | −410,733 |
| 10:24 | 468,162 | 468,162 | 2,699 | 2,699 |
| 10:25 | −3,124,297 | −3,124,297 | −376,342 | −376,342 |
| 10:26 | −10,207,168 | −10,207,168 | −714,129 | −714,129 |
| 10:27 | 2,407,928 | 2,407,928 | 830,334 | 830,334 |

Equal to the dollar in every minute (largest difference 4·10⁻⁹ USD, floating point). The panel's own
`/api/flow/minutes` answers only a signed-in reader, so the comparison reads its table. The Pi budget
run waits for the server fixes of the re-review (archive and restart, B1/B2/I4–I6).

## Phase 3 · Pi budget

Two separate readings, 2026-12-28; neither is the branch on the Pi.

**The Pi as deployed (v0.15.0.3, without CVD), read-only over SSH.** Raspberry Pi 4 Model B, 4 cores,
7.8 GB RAM, Debian 13. Server up since 09:47 CET (2.5 h at the reading).

| Reading | Value |
|---|---|
| Load average (1/5/15 min) | 0.23 / 0.39 / 0.42 |
| tradoor-server CPU, 60 s sample | 11 % of one core (13 % averaged since start) |
| tradoor-server memory | RSS 955 MB, peak 969 MB, 6 threads |
| PostgreSQL | nine backends, about 150 MB RSS each (mostly shared buffers) |
| RAM available | 6.3 GB of 7.8 GB; swap unused |
| Disk | 11 GB of 917 GB |
| SoC temperature | 57.9 °C |
| Requests | not logged by the server; no open browser connection to :8080 at the reading |

The database was not read: its role needs the service's credentials, which stayed unread.

**The branch locally (`--release`, Mac, BTC and ETH recorded, at 5e3d3ea).** Five minutes, not the
planned hour. The whole server used 2.7 % of one core at 362 MB RSS. Its CPU cannot be compared with
the Pi's, but the CVD part can:

- `cvd_minute` gained 10 rows in 5 minutes, one per coin a minute, with 0 updates. After the server
  fixes, a minute is written once, not three times.
- `cvd_minute` holds 1,328 rows in 584 kB, about 0.6 MB a day for two coins.
- The recorder reads the last closed minutes of `flow_minute` (95,000 rows, 19 MB here) once a
  minute. It sends no request to an exchange.

What is left for the Pi is a reading after the branch is deployed: the same table, plus `/api/cvd`
answer times with two CVD panes open.

## Phase 4 · DVOL and quarterly basis

Local production web build and `tradoor-server` on PostgreSQL 18, 2026-12-28. Deribit BTC and ETH
each returned 366 daily DVOL bars from 2025-12-28 through today, including 30 days backfilled from
minute candles. Basis returned 181 front and 175 next daily samples from 2026-07-01. During the
seven-day roll the `next` tenor is empty if the venue has no second eligible contract. Historical
sources and coverage are described in [endpoints.md](endpoints.md).

Each pair below gives Tradoor and the independently sampled venue value, respectively. All basis
readings use the BTC contract expiring 2027-03-26. Basis is in percentage points per year.
[Deribit DVOL and ticker](https://docs.deribit.com/articles/options-data-collection-best-practices) ·
[Binance COIN-M mark and index](https://developers.binance.com/docs/derivatives/coin-margined-futures/market-data/rest-api/Get-Funding-Info) ·
[OKX mark and index](https://www.okx.com/docs-v5/en/).

| UTC minute | BTC DVOL close | Binance basis | Deribit basis | OKX basis | API basis, 3 venues |
|---|---:|---:|---:|---:|---:|
| 15:53 | 63.82 / 63.82 | 3.90195 / 3.90189 | 3.60966 / 3.60966 | 4.24090 / 4.24090 | 3.7634 |
| 15:54 | 63.84 / 63.84 | 3.90721 / 3.90308 | 3.59500 / 3.59500 | 4.24861 / 4.25204 | 3.7551 |
| 15:55 | 63.85 / 63.85 | 3.89979 / 3.89978 | 3.60418 / 3.60418 | 4.23283 / 4.23798 | 3.7577 |

All four DVOL values matched in each candle. The greatest venue basis difference was 0.0052 percentage
points per year. Recomputing the USD-OI-weighted blend from the recorded venue readings agreed with the
API to four decimal places. Binance OI was sometimes several minutes old, so the recorder uses it for
up to five minutes while requiring mark and index from the sampled minute. A Deribit 13025 response
interrupted the first local history backfill. The next local start completed it, and minute polling resumed.

The Swing 1D chart uses one pane with a DVOL line on the left axis and a basis histogram on the right.
The phone starts with that pane folded, with CVD and open interest open. The strip takes the same
DVOL feed and shows `· Vol ↑` after a rise strictly greater than 10% in five days.

Orca browser checks ran against the local production web build at 1440 × 900 and 390 × 844. In a separate
Chromium request capture, the desktop loaded one `/api/dvol` and one `/api/basis` request in the first
12 seconds, with or without the strip. The phone loaded one `/api/dvol` and zero `/api/basis` requests.
The two daily series load their retained history once as the chart fills. After 30 seconds the desktop
made one top-up per series from today's UTC boundary.

The size check passed with Rust 1.95-built WASM. App JS was 81.145 kB, engine worker JS 33.591 kB,
engine WASM 198.108 kB and Frost WASM 123.337 kB. The engine worker limit was raised to 33.6 kB with
Thorben's approval. The combined Phase 3–4 Pi measurement remains with the separately assigned Pi run.
