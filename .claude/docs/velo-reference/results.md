# Velo comparison and Pi cost — results

Plan: `.claude/docs/plans/2026-12-25-aggregated-market-panes.md`; spec §5.6, §5.7a, §6.

## Velo comparison (Tasks 2.7, 3.3) — open

Thorben's Velo crosshair readings (BTC 15m and 1h, ≥ 10 timestamps per pane) are still
outstanding. `scripts/velo-compare.ts` reads every pane from a tradoor server and prints the
CSV beside them once `reference.csv` exists:

```
deno run --allow-net --allow-read scripts/velo-compare.ts --api http://127.0.0.1:8080 \
  --coin BTC --tf 15m --pane premium --at 2026-12-26T16:00Z,2026-12-26T18:00Z
deno run --allow-net --allow-read scripts/velo-compare.ts --api http://127.0.0.1:8080 \
  --reference .claude/docs/velo-reference/reference.csv
```

Panes: `oi`, `funding` (%/h × `--hours`, OI-weighted, `--view close|avg`), `premium` and
`premium-usd` (venues alike, `--agg avg|oi`, `--view avg|close`), `volume`, `spot-volume`,
`liq`, `liq-long`, `liq-short`; `--venues` narrows Velo's eight.

Values printed on 2026-12-26 from a local server (no Velo reading to compare yet):

| pane | coin | tf | time (UTC) | tradoor |
|---|---|---|---|---|
| premium | BTC | 15m | 16:00 | −0.04741 % |
| premium | BTC | 15m | 18:00 | −0.04946 % |
| premium-usd | BTC | 15m | 16:00 | −23.38 USD |
| funding | BTC | 15m | 16:00 | 0.001159 %/h |
| funding | BTC | 15m | 18:00 | 0.001132 %/h |
| oi | BTC | 15m | 16:00 | 280 566.8 BTC |
| volume | BTC | 15m | 16:00 | 129.16 M USD |
| spot-volume | BTC | 15m | 16:00 | 12.11 M USD |
| liq-short | SOL | 15m | 19:45 | 16 SOL (first hit after recording began) |

### Independent check per venue (premium, against the exchanges' own 1m mark and index klines)

BTC, 2026-12-26 ~20:00 UTC, the server's last reading of each minute against
`(mark close − index close) / index close × 100` from Binance (fapi, dapi), Bybit
(linear, inverse) and OKX (USDT, USD swaps): the definitions agree — where a poll fell close
to the minute's end the two are equal to five decimals (bybit-usd, okx-usdt +0.00000); the rest
spread by ±0.005 % (outliers to 0.03 % in a fast minute) because the last reading is taken up
to 15 s before the kline closes. No systematic offset on any venue. Deribit and Hyperliquid
have no minute mark/index klines; their premium is read from the same answers the open
interest recorder already takes (book summary, `metaAndAssetCtxs`).

## Pi cost (Task 2.7, spec §5.7a) — measured 2026-12-26

Method: two `--release` servers side by side on one machine (Apple M5 Pro), the same coin
list `BTC,ETH,SOL,XRP,BNB,DOGE,HYPE,SUI,XAU` (+ WIF from the database: 10 coins),
`TRADOOR_LIQUIDATIONS=BTCUSDT`, the same database contents (a copy) and data directory:

- **branch** = this branch at e1961fc (volume, perp metrics, liquidations per venue,
  coin-margined liquidation sockets);
- **baseline** = c7d5f25, the branch before any of the new recorders.

The branch's backfills were marked done for the window (they run once per coin and are
throttled); both had caught up their open day. Sampled every minute for 57 min
(20:48–21:45 UTC): process CPU time, RSS, established TCP sockets, Postgres connections,
table sizes.

| | baseline | branch | added | budget |
|---|---|---|---|---|
| CPU, % of one M5 Pro core | 2.99 | 3.17 | **+0.18** (10-min slices +0.09…+0.45) | — |
| CPU, % of one Pi 5 core (×4.5, single-core ratio) | ≈ 13 | ≈ 14 | **≈ +0.8** | < 2 % ✓ |
| RSS, mean (min–max) | 374 MB (355–441) | 376 MB (352–447) | **+2 MB** (noise) | < 40 MB ✓ |
| TCP sockets, mean | 170 | 178 | +8 (2 liquidation sockets, HTTP keep-alive to Coinbase/Hyperliquid/OKX) | +2–3 ws ✓ |
| Postgres connections | 16 | 15 | 0 | pool unchanged ✓ |
| `perp_minute` | — | +0.67 MB/h → **≈ 16 MB/day** (10 coins) | | ≈ 15 MB/day ✓ |
| `volume_minute` | — | +0.30 MB/h → ≈ 7 MB/day | | (§5.3a) |
| `liquidation_venue_minute` | — | 29 rows in 1.5 h for 5 tickers (quiet day) | | < 3 MB/day ✓ |
| metric files (closed days) | — | ≈ 165 KB a coin a day (perp-avg 20, perp-last 53, volume 92) → ≈ 1.7 MB/day | | 1–2 MB/day ✓ |

The tables hold open days only: closed days go to the files within the hour and the rows
are dropped (perp: once both of its kinds have the day), so the database stays at about one
day of minutes, ≈ 25 MB for 10 coins.

Requests a minute added for 10 coins: perp metrics ≈ 40 Binance (premiumIndex a coin), ≈ 85
OKX (one mark answer for every swap, the index a coin, funding every 2 min); the rest of the
eight venues ride on the open interest recorder's answers. Volume ≈ 120 (12 markets × 10
coins, the last three 1m klines each). All small; per-coin answers were kept over the
all-symbol endpoints because those are 219 KB (Binance), 49 KB (OKX marks), 230 + 225 KB (OKX
index) every 15 s — ≈ 800 MB/day against ≈ 130 MB/day.

Found by the measurement and fixed (e1961fc): with 10 coins the first version's per-coin OKX
mark and index reads took more than half of the server's OKX allowance (300 a minute) and held
the screener's OKX lists back (66 "okx held back" in 40 min, baseline 2); after the fix 3 in
the measured hour (baseline 2).
