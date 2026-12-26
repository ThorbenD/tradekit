# VELO8 endpoints, history depth and units (Phase 0, Task 0.1)

Probed 2026-12-26 against the live public APIs (no keys). "Depth" was measured by asking
for 1-minute bars at 30, 90, 365, 730 and 1460 days back and checking that the first bar
returned is the minute asked for (not the earliest the venue happens to have).

## Current readings (mark, index, running funding)

| Venue | Request (per coin) | Fields | Already fetched today by |
|---|---|---|---|
| binance-usdt | `GET fapi.binance.com/fapi/v1/premiumIndex?symbol=BTCUSDT` | `markPrice`, `indexPrice`, `lastFundingRate` (running), interval from `/fapi/v1/fundingInfo` (`fundingIntervalHours`, default 8) | funding.rs (60 s) |
| binance-usd | `GET dapi.binance.com/dapi/v1/premiumIndex?symbol=BTCUSD_PERP` | `markPrice`, `indexPrice`, `lastFundingRate` | open_interest.rs (15 s, for the coin→USD conversion) |
| bybit-usdt | `GET api.bybit.com/v5/market/tickers?category=linear&symbol=BTCUSDT` | `markPrice`, `indexPrice`, `fundingRate`, `fundingIntervalHour` | open_interest.rs (15 s) and funding.rs (60 s) |
| bybit-usd | `GET …/tickers?category=inverse&symbol=BTCUSD` | same fields | open_interest.rs (15 s) |
| okx-usdt | `GET www.okx.com/api/v5/public/mark-price?instType=SWAP&instId=BTC-USDT-SWAP`, `GET …/market/index-tickers?instId=BTC-USDT`, `GET …/public/funding-rate?instId=BTC-USDT-SWAP` | `markPx`; `idxPx`; `fundingRate`, interval = `(fundingTime − prevFundingTime)` | funding-rate only, funding.rs (60 s) |
| okx-usd | same with `BTC-USD-SWAP` / `BTC-USD` | same | — |
| deribit-usd | `GET www.deribit.com/api/v2/public/get_book_summary_by_instrument?instrument_name=BTC-PERPETUAL` | `mark_price`, `estimated_delivery_price` (= the perpetual's index; matched `ticker.index_price` to within a second's move), `funding_8h` | open_interest.rs (15 s) and funding.rs (60 s) |
| hyperliquid-usd | `POST api.hyperliquid.xyz/info {"type":"metaAndAssetCtxs"}` (all coins, ~60 KB) | `markPx`, `oraclePx` (Hyperliquid's index), `funding` (hourly) | open_interest.rs (15 s) and funding.rs (60 s) |

All-symbol variants exist (Binance `premiumIndex` without symbol: 986 entries ≈ 200 KB;
Bybit linear tickers: 950 entries ≈ 500 KB; OKX `mark-price?instType=SWAP` 573 entries,
`funding-rate?instId=ANY` 847 entries). At a 15 s poll they would download several GB a day
on the Pi, so per-coin requests are the efficient choice for a list of ~10 coins.

**Consequence (ruling, see ledger):** mark, index and funding are read from the responses
the OI recorder already fetches every 15 s wherever it has them (Binance USD, Bybit both,
Deribit, Hyperliquid); only Binance USDT `premiumIndex` and OKX mark/index/funding are new
requests. The separate 60 s funding poll becomes redundant once Phase 2 passes.

## History

| Series | Endpoint | Resolution | Depth (measured) |
|---|---|---|---|
| Binance USDT mark / index | `fapi/v1/markPriceKlines?symbol=`, `indexPriceKlines?pair=` | 1m | ≥ 4 years |
| Binance USD mark / index | `dapi/v1/markPriceKlines?symbol=BTCUSD_PERP`, `indexPriceKlines?pair=BTCUSD` | 1m | ≥ 4 years |
| Binance funding settled | `fapi/v1/fundingRate`, `dapi/v1/fundingRate` | per settlement | ≥ 4 years |
| Bybit linear / inverse mark / index | `v5/market/mark-price-kline`, `index-price-kline` (`category=linear|inverse`) | 1m | ≥ 4 years |
| Bybit funding settled | `v5/market/funding/history` | per settlement | ≥ 4 years |
| OKX USDT / USD mark / index | `market/history-mark-price-candles?instId=…-SWAP`, `history-index-candles?instId=BTC-USDT|BTC-USD` | 1m | ≥ 4 years |
| OKX funding settled | `public/funding-rate-history` | per settlement | ≈ 3 months only (oldest 2026-11-23 for BTC-USD-SWAP) |
| Deribit index + funding | `public/get_funding_rate_history` | hourly: `index_price`, `prev_index_price`, `interest_1h`, `interest_8h` | ≥ 4 years; **no mark history** |
| Hyperliquid premium + funding | `info {"type":"fundingHistory"}` | hourly: `fundingRate`, `premium` | since 2023-05-12 (BTC) |

Premium backfill per venue therefore: Binance, Bybit, OKX from 1m mark/index klines (as deep
as wanted; plan: 30 days like OI, more is cheap); Hyperliquid hourly from `fundingHistory.premium`
(premium index, close to but not identical with mark/index — flagged as backfilled); Deribit
only from the day recording starts.

## Volume of the coin-margined perps (Phase 4)

| Venue | Endpoint | Fields |
|---|---|---|
| binance-usd | `dapi/v1/klines?symbol=BTCUSD_PERP` | `[5]` volume in contracts (100 USD each, `exchangeInfo.contractSize`), `[7]` base asset volume in coins; ≥ 4 years |
| bybit-usd | `v5/market/kline?category=inverse&symbol=BTCUSD` | `volume` in USD (1 contract = 1 USD), `turnover` in coins; ≥ 4 years |
| okx-usd | `market/history-candles?instId=BTC-USD-SWAP` | `vol` contracts (100 USD each), `volCcy` coins, `volCcyQuote` USD; ≥ 4 years |

USD volume of these is exact from contracts × face value.

## Coin-margined liquidations (Phase 3)

Binance `wss://dstream.binance.com/ws/<symbol>@forceOrder` (same snapshot limit as fapi:
one order per symbol per second), Bybit `wss://stream.bybit.com/v5/public/inverse`
`allLiquidation.BTCUSD`, OKX `liquidation-orders` with `instType=SWAP` already carries
`-USD-SWAP` (the parser drops them today). Frames to be captured in Task 3.2.

## Samples (trimmed, captured 2026-12-26)

```json
{"symbol":"BTCUSDT","markPrice":"49214.36407971","indexPrice":"49234.17108696","lastFundingRate":"0.00008982","nextFundingTime":1798300800000,"time":1798272528000}
{"symbol":"BTCUSD_PERP","pair":"BTCUSD","markPrice":"49242.30000000","indexPrice":"49262.88298338","lastFundingRate":"0.00003353","nextFundingTime":1798300800000,"time":1798272635000}
{"retCode":0,"result":{"category":"inverse","list":[{"symbol":"BTCUSD","indexPrice":"49194.64","markPrice":"49161.05","fundingRate":"-0.00006718","fundingIntervalHour":"8"}]}}
{"code":"0","data":[{"instId":"BTC-USD-SWAP","instType":"SWAP","markPx":"49235.6","ts":"1798272638356"}]}
{"code":"0","data":[{"instId":"BTC-USD","idxPx":"49264.8","ts":"1798272635104"}]}
{"result":{"instrument_name":"BTC-PERPETUAL","mark_price":49273.98,"estimated_delivery_price":49264.62,"funding_8h":4.95e-06}}
[{"universe":[{"name":"BTC"}]},[{"funding":"0.0000125","premium":"-0.0003245239","oraclePx":"49303.0","markPx":"49287.0"}]]
{"timestamp":1766739600000,"index_price":88680.19,"interest_8h":9.419866383784767e-05,"interest_1h":3.4836417640526366e-05,"prev_index_price":88399.52}
{"coin":"BTC","fundingRate":"-0.0006133368","premium":"-0.0009133368","time":1683849600048}
```
