# Phase 4 exchange endpoints

Public API probes on 2026-12-28, UTC. The history dates below are verified
samples within the requested windows rather than exchange retention limits.

| Source | Live inputs | History observed |
|---|---|---|
| Deribit DVOL | `public/get_volatility_index_data`, BTC and ETH, 60-second OHLC. A full-day minute probe returned 1,000 newest rows and a continuation, so the recorder requests half-days. | ETH minutes on 2026-11-28 (30 days). BTC hours on 2025-12-28 (365 days). |
| Binance COIN-M | `exchangeInfo` gives the quarterly delivery time and USD contract size. `premiumIndex` gives mark and index for the sampled minute. `openInterest` gives contract count, converted to USD and refreshed every two minutes. The exchange may publish OI several minutes later, so its weight can be reused for at most five minutes. | Both `continuousKlines` quarterly types and `indexPriceKlines` returned aligned 1h rows on 2026-07-01 (180 days). The historical futures close is a trade-price proxy. |
| Deribit inverse futures | `public/get_instruments` identifies quarterly expiries. `public/ticker` gives mark, index and OI in USD in one response per contract. | `public/get_tradingview_chart_data` returned trade candles on 2026-07-01 for BTC-25DEC26. `public/get_mark_price_history` returned an empty list for BTC-26MAR27. Futures mark history is unavailable from that endpoint. |
| OKX inverse futures | `public/instruments` gives quarterly aliases and expiry. `public/mark-price`, `market/index-tickers` and `public/open-interest` provide the mark, BTC-USD index and USD OI. | Aligned 1h mark and index closes on 2026-11-28 for BTC-USD-270326 (30 days). The expired BTC-USD-261225 still returned mark candles from its expiry day. |

The BTC recorder backfills 180 days of hourly basis. In the most recent 30 days
it prefers matched OKX mark and index closes. Where those are unavailable it
uses the corresponding Binance quarterly futures and index closes. These
hourly snapshots describe one venue each, since equivalent historical USD OI
by contract is missing for the blend. The JSON `source` column identifies the
latest observation in each returned bucket (0 live mark/index, 1 Binance
futures-close proxy, 2 OKX mark/index close). Live values use the USD OI of every
available venue for that tenor and minute.

The pre-expiry roll moves the first eligible contract into front. Next stays
empty when there is no second eligible contract. Both the recorder and the
backfill value each contract against its own expiry.

[Binance COIN-M market data](https://developers.binance.com/docs/derivatives/coin-margined-futures/market-data/rest-api/Get-Funding-Info)
· [Deribit market data](https://docs.deribit.com/articles/market-data-collection-best-practices)
· [OKX public market data](https://www.okx.com/docs-v5/en/)
