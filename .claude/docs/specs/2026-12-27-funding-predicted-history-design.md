# Funding history as it ran: the predicted rate, not the settled one

Decided by Thorben on 2026-12-27 ("B with A as the fallback"). Branch `ThorbenD/funding-predicted-history`, from `origin/main` 34eb061.

## Why

Thorben saw the funding pane on a Day board, served by a local server that had started that day. It showed even steps up to 08:45, a gap until the server started at 12:37, and then bars that moved. Behind each part:

- **Steps.** The server records the *predicted* rate live, every 15 s. It fills the stretches it was away for (catch-up and backfill) from the venues' *settled* rates, held for a whole period: eight hours at Binance, Bybit and OKX.
- **Gap.** The period still running when the server starts has no settled rate yet, so it stayed empty, up to eight hours.
- **Faint history.** Weighted by open interest, Deribit and Hyperliquid fell out of the history: neither keeps an open interest history, so their weights started only when the server did.

On the Pi this shows after every restart, for the time it was down plus the open period. Velo draws its history minute by minute, as the rate ran.

## What

- **B: put the rate back together.** At the minute level (the catch-up and the 16-day minute backfill), the rate of Binance (USDT and USD), Bybit (USDT and USD) and OKX (USDT and USD) is rebuilt from their premium index history:
  - Formula: `F = P + clamp(I − P, −0.05 %, 0.05 %)`.
  - `P` is the premium averaged with rising weights 1…n.
  - `I` is 0.01 % per eight hours, in proportion for other periods. The ±0.05 % limit does not scale.
  - Window: Bybit averages from its period's start. Binance and OKX average over the last period's length, wherever the period stands.
  - Minute value: Binance takes the mean of its bar's four prices, Bybit its close, OKX its last reading.
  - Sources: Binance `premiumIndexKlines` (fapi and dapi), Bybit `premium-index-price-kline`, OKX `public/premium-history`.
- **A: the fallback.** Where the premium does not cover a window (90 % of its minutes), the settled rate still stands. Past the last settlement, the last settled rate carries on. Deribit and Hyperliquid, both paid hourly, carry the last hour into the hour not yet paid.
- **Weights.** Where other venues weigh, a venue whose open interest was recorded only later weighs with its first hour. Weights are read up to now, so that an older chunk a chart loads finds that hour.
- **Unchanged.**
  - The hour level (400 days): settled rates, as before.
  - Days the Pi has already filed: its minute backfill is marked done and does not run again.
  - Live recording.

## Checked (2026-12-27, BTC)

- **Settlements.** At the end of each period the rebuilt rate meets the settled one. The mean error per period was 0.3–4 × 10⁻⁶ (as a fraction; Binance worst), against rates of about 2 × 10⁻⁵ per eight hours, over 8–11 settlements per venue.
- **4-hour period** (Binance HYPEUSDT): half the interest and the full ±0.05 % limit match, mean error 4.8 × 10⁻⁶. The other combinations miss by 40–175 × 10⁻⁶.
- **Within the period**, against the rates a local server recorded live (median error, in %/h):

  | Venue | Median error | Typical rate |
  |---|---|---|
  | Bybit | 0.000002 | 0.0005 |
  | OKX | 0.0000005–0.0000008 | 0.0003 |
  | Binance | 0.00002–0.00003 | 0.0002–0.0006 |

  Weighting since the period's start instead, for Binance and OKX, misses by about ten times as much.
- **Fresh server, end to end** (BTC, 15m, four days, eight venues weighted by open interest): no gap, all eight venues in every bar, no two adjacent 15m closes equal. A restart left no gap either.
- **Deribit:** its hourly paid rate is still unlike its live `funding_8h`. Unchanged and left as is.

## Left

- Thousand-coins have no coin-margined swaps; nothing changes for them.
- The venues' cap and floor on the rate (Binance's ±0.3 % for BTC) are not applied. They are far from the rates seen.
- Premium history (Day board): the historic premium sits about 0.01 points below the live one, because both come from different sources. Not part of this change.
