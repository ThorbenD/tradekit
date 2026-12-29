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

## Review fixes: load at the configured coin count and the first run (2026-12-27)

After the review (I2, I3). Volume and perp metrics now keep the configured coins only
(`TRADOOR_OPEN_INTEREST`, decided by Thorben), not every coin a chart adds to open interest.
Their catch-ups and backfills run one at a time, two minutes after start, within a backfill's
share of each exchange: 15 %, which for OKX is 90 of the server's 300 a minute.

Measured with one server at a time (two side by side share the exchanges' per-address limits:
an attempt that ran two drew OKX refusals and was discarded). Every request was counted per
exchange in a build used for measuring only.

**Steady state, 9 coins** (BTC, ETH, SOL, XRP, BNB, DOGE, HYPE, SUI, XAU; WIF still in open
interest from the database), 30 min after the catch-up, 02:12–02:42 UTC, whole server:

| exchange | per minute, mean (max) | server's share |
|---|---|---|
| OKX | 171 requests (244) | 300 |
| Hyperliquid | 418 weight (660) | 600 |
| Binance futures | 225 weight (379) | 1 200 |
| Bybit | 136 requests (291) | 1 800 |

OKX was not held back once, and refused nothing. Getting there took two fixes the
measurement found. Bursts at OKX's per-endpoint limit of twenty in two seconds drew refusals
that paused every OKX read for one to four minutes:
- the perp poll's index reads now spread over the poll (6051e39);
- volume's minute reads now go a coin every two seconds (e805009).

Hyperliquid's figure includes the screener, which takes what room there is.

The recorders' own OKX load grows with the list by about 11 a minute per coin: the index for
two swaps every 15 s, funding every 2 min, three bar reads a minute. Keep the list at about 15
coins or fewer while the screener and open interest stay as they are.

**First run**, on a new database with 9 coins:
- each day's catch-up takes about 40 s a coin and kind;
- the history (400 days of hours, 16 days of minutes, volume and perp metrics) took about
  40 min for BTC and for ETH, so ≈ 6 h for 9 coins (OKX-bound at 90 a minute);
- in that time the server's OKX reads were held back rarely, and the refusals were the bursts
  fixed above;
- at the next start a coin's levels are marked filled and only the open stretch is caught up.

**Restart past midnight (I1), live:**
- a server stopped on the 26th and started at 01:23 on the 27th kept the 26th open until it
  had caught up every coin;
- it then closed the day at 01:30 with the hours it had been away for in the files.

**Release note (review Minor 8):** coin-margined liquidations now also count in the totals:
the legacy `aggregatedliquidations` pane and the served `liquidations` kind rise by what
Binance, Bybit and OKX liquidate in inverse contracts.

**After the verification (N1, 2026-12-27):**
- OKX's index reads now follow the poll's marks 120 ms apart instead of being spread over
  10 s. Nine coins' 18 reads are in within about 2 s of their marks, never 20 in two seconds.
- Measured again, 9 coins, 03:35–03:55 UTC: OKX 166 of 300 a minute (peak 182), none held
  back, nothing refused. Hyperliquid was 295 of 600 weight, Binance futures 219, Bybit 130.
- At that restart the perp metrics caught up every coin whole on the first round. XAU had come
  back incomplete before: Hyperliquid answers a coin it does not list with a 500 and `null`,
  and that now counts as unlisted.

## Velo comparison from Thorben's screenshots (BTCUSDT 15m, 2026-12-27 09:02–09:04 UTC)

The readings are in `readings-2026-12-27.md`. They were compared with `scripts/velo-compare.ts --reference reference.csv` against a local server at ae8efab:
- that server had caught the day up whole;
- the bar compared is the 09:00 UTC bar, read about ten minutes after Velo's.

| pane | tradoor | Velo | diff |
|---|---|---|---|
| premium (VELO8, avg) | −0.0398 % | −0.0410 % | +2.9 % |
| OI (VELO8, coins) | 281.94K | 321.56K | −12.3 % |
| funding (VELO8, OI-weighted, %/h) | 0.00047 | 0.0003 (four decimals: 0.00025–0.00035) | out |

**OI.** The whole gap is Bybit's two-sided figure:
- Bybit's `openInterest` counts both sides, and tradoor takes `singleOpenInterest` (open_interest.rs).
- Linear: 71 418 vs 35 709 BTC. Inverse: 8 394 vs 4 197 BTC.
- With Bybit two-sided, tradoor's sum is 321.85K, 0.09 % from Velo, well within tolerance.
- So Velo takes Bybit's two-sided open interest.

**Funding.** Per venue, tradoor's rates match the venues' own (Bybit −0.0044 %/8 h = −0.00055 %/h). Velo's weighting is the open question:
- with tradoor's OI weights: 0.00047;
- with Bybit's OI weight doubled: 0.00036;
- without Hyperliquid: 0.00030.

A reading at more decimals, or Velo's funding with one venue at a time, would tell which.

**History** (Velo crosshair values, so bar extremes only). For 26 Dec 03:45 UTC the local database has no OI for Deribit, Hyperliquid or Binance coin-margined: they have no history API and were not recorded locally then. Estimate:
- the other five venues, Bybit two-sided: 235.2K;
- plus the three missing venues at today's level (78.9K): ≈ 314K;
- against Velo's 312.3K low, within the cursor's accuracy.

Liquidations need the per-venue minutes recorded for ≥ 3 days (Task 3.3), so they were not compared.

**Funding, one venue at a time** (Thorben, 1D close, 09:22 UTC):

| venue(s) | Velo | tradoor, 09:15 bar |
|---|---|---|
| Hyperliquid alone | 0.0013 | 0.00125 |
| Bybit USD alone | 0.0002 | 0.000215 |
| all eight | 0.0002 | 0.00041 |

The per-venue rates match. The weighted average that fits both of Velo's readings (0.0003 at 09:02, 0.0002 at 09:22) is not tradoor's:

| weighting | 09:00 | 09:15 |
|---|---|---|
| tradoor's (one-sided OI) | 0.00047 | 0.00041 |
| Bybit two-sided | 0.00035 | 0.00030 |
| without Hyperliquid | 0.00030 | 0.00022 |
| Bybit two-sided, Hyperliquid at half weight | 0.00027 | 0.00022 |

Only the last two fit both readings. Hyperliquid's +0.00125 %/h is what moves tradoor up.

**Decided (Thorben, 2026-12-27): accuracy before Velo parity.**
- Bybit stays one-sided, and funding stays weighted by one-sided OI with Hyperliquid in (spec §5.6c).
- Velo's lower funding and higher OI are known deviations, not defects.
- OI, with Bybit's two sides put back for the comparison, is within 0.1 % of Velo.

## Client cost on a phone (Task 1.4, spec §5.7a) — measured 2026-12-28

Setup:
- Build: `ThorbenD/market-boards` e4ce912, wasm built with rustc 1.95, production build (`vite build`, `vite preview`).
- Server: local `tradoor-server --release` from the same commit, its own Postgres, coins BTC only. It had been running about 30 min.
  - Open interest held its full history (29 days).
  - Volume, premium and funding per venue held minutes since 00:00 UTC only: 66 of the chart's 15m steps. Their hourly history was backfilled.
  - So the served answers are smaller than on a server with 16 days of minutes; the request count does not change with depth.
- Browser: headless Chromium 1260, phone 390×844 at 3×, touch, mobile UA, 4× CPU throttle via CDP.
- Every chart BTCUSDT 15m, without the panes and with the five Velo panes: `oi` VELO8, `velovolume`, `velofunding`, `velopremium`, `veloliquidations`.
- Per run: reload, count every request for 25 s, then 10 s of frames, then the page's JS heap after a forced GC. Three runs each, alternated; the runs agreed within 0.02 ms and 0.1 MB.
- Local preview, not the Pi.

| | Without panes | With the five panes | Change | Budget §5.7a |
|---|---|---|---|---|
| First-load requests | 209 | 217–218 | +8 to +9 | ≤ 15: **met** |
| of them served history | 0 | 6 (OI, funding, premium, liquidations, volume perps and spot) | +6 | one each: **met** |
| Frame avg / p95 | 16.63 / 16.8 ms | 16.63 / 16.7–16.8 ms | +0 % | ≤ +10 %: **met** |
| JS heap (page) | 10.9 MB | 11.1–11.2 MB | +0.3 MB | ≤ +30 MB: **met** |

- The other requests that come with the panes are the frost script wasm and a second `/api/catalog`.
- `velovolume` keeps the budget: its two served series are two requests, no kline series and no stream of its own. Nothing to ask Thorben.
- Not measured:
  - The heap of the engine workers, where the steps are folded. CDP did not reach the dedicated workers from Playwright.
  - The Pi page. Its API needs a sign-in, and it cannot be throttled from here without changing it.
