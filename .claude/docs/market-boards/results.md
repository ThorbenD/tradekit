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
