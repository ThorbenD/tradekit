# BTC intraday study: trade management, Three Drives as a filter, forward logging

Pre-registration, written 02.01.2027 before any holdout figure of the variants below was computed. The holdout figures of the product plan (M0) are already known from the previous study (`.claude/sdd/btc-backtest/report.md`); M0 is reported only as the reference and is not one of the tested variants.

## Question

The previous study found no edge for Three Drives on BTC: net −0.17 R per trade on 15m and −0.11 R on 1h, with TP1 at only 0.3–0.4 R explaining the hit rate. This study asks two fixed questions and sets up a third:

1. Does a different trade management on the same signals give a positive net result after costs?
2. Does Three Drives work as context next to another signal (WaveTrend cross, WaveTrend divergence, a flow condition) rather than on its own?
3. Forward logging on live data, rules unchanged, re-checked after about 100 new cases (see the plan `.claude/docs/plans/2027-01-02-btc-forward-logging.md`).

## Fixed setup (all variants)

- **Market and data:** Binance BTCUSDT perpetual only, 01.01.2022–31.12.2026. 5m bars with taker buy volume from the squeeze study archive, aggregated to complete UTC bars of 15m and 1h (4h as a comparison, no verdict). Funding from the real 8h rates. Spot flow: Binance BTCUSDT spot 5m bars with taker buy volume. Open interest: Binance 5m metrics (`sum_open_interest`).
- **Signals:** unchanged `bins/server/src/drives.rs` at `6379502c`, replayed as in the previous study (`history`, `sightings`, `Rules::FOUR_HOURS` on every timeframe; the constants count bars). The existing sightings files `.claude/sdd/btc-backtest/results/sightings_{15,60}m.tsv` are reused.
- **Trade set:** the turn entry ("Wende") only, at the close of the first scan bar that sees the turn, as a taker order. Limit entries are not tested (adverse selection, previous study section 5). A turn whose product TP1 is already behind the entry is excluded, as before, for every variant, so all variants share the same signal set.
- **Stop:** the product stop, 1.5 ATR beyond the pattern's extreme (`drives::levels`). 1 R = entry-to-stop distance.
- **Simulation:** every trade played on 5m bars. A 5m bar touching stop and target counts as stop. A stop moved to break-even applies from the next 5m bar. Time exit at the close of the last bar of the horizon.
- **Costs:** the base scenario of the previous study (taker 0.05 % per fill, slippage 0.01 %, stops 0.02 %), funding per 8h settlement held. Cheap and conservative scenarios as sensitivity.
- **Periods:** development 01.01.2022–31.12.2024, holdout 01.01.2025–31.12.2026, assigned by entry time. Detection runs over the whole series.

## Variants

Three management variants on all turn trades (question 1) and three filter variants (question 2). Each is evaluated on 15m and on 1h, so there are 12 tested cells.

### Management

| ID | Name | Exit rule | Horizon |
|---|---|---|---|
| M0 | Product plan (reference only) | half at TP1 (38.2 % of the third push), a quarter each at TP2 (61.8 %) and TP3 (100 %), stop to entry after TP1 | 24 bars |
| **V1** | 1 R fixed | whole position at entry ± 1 R, no partials, no break-even | 24 bars |
| **V2** | 2 R with break-even | whole position at entry ± 2 R; once +1 R is touched the stop moves to entry | 48 bars |
| **V3** | Structure target | whole position at TP3 (100 % retrace of the third push); once TP2 is touched the stop moves to entry | 48 bars |

### Filters (Three Drives as context)

The filter variants use one management, chosen per timeframe **on the development period only**: the one of V1–V3 with the best development net R over all turn trades of that timeframe (tie: V1). The choice is written into the report before the holdout run.

| ID | Name | Rule |
|---|---|---|
| **F1** | WaveTrend trigger | After a turn on scan bar t, enter at the close of the first bar j in [t, t+6] at which the WaveTrend wave is on the trade's side of its signal (bull: wt1 > wt2 and wt2 < 0; bear: wt1 < wt2 and wt2 > 0) **and** the wave crossed its signal in the trade's direction at some bar in [z, j] (z = third drive). No entry if no such bar, or if a 5m bar between the close of t and the close of j touched the stop or the product TP1. Stop unchanged, R measured from the new entry. |
| **F2** | WaveTrend divergence | Keep a turn only if a confirmed WaveTrend divergence of the same direction (the product algorithm of `wavetrendmtf.frost`: signal-line pivots 2 bars either side, zones 45/53 bearish and −53/−65 bullish, pivots at most 60 bars apart) was confirmed on a bar in [z, t]. Entry at the turn entry. |
| **F3** | Flow: spot distributes, leverage buys | Keep a turn only if over the third push, from the opposite extreme between drive 2 and drive 3 (bar p) to the third drive z, open interest rose by at least +0.3 % (close of p to close of z) **and** the spot taker imbalance Σ(2·taker buy − volume) / Σ volume over p..z opposes the push (≤ 0 for an up push, i.e. a bearish pattern; ≥ 0 for a down push). Signals with missing OI or spot data are excluded and counted. Entry at the turn entry. |

WaveTrend as in the product: hlc3, EMA 9 for esa and d, wave = EMA 12 of (hlc3 − esa) / (0.015·d), signal = SMA 3 of the wave, on the signal timeframe's bars. F3 is the "31.12. picture" of the squeeze study (section 6), moved to the third drive.

## Metrics

Per variant, timeframe and period: n; net R per trade (base costs) with a 95 % bootstrap interval; gross R; net R under cheap and conservative costs; hit rate (target before stop; M0: TP1 before stop) with a 95 % Wilson interval; sum R; maximum drawdown in R; longest losing streak. Descriptive only: bull/bear split, per year, median holding time. For F1–F3 the share of turns kept.

## Pass criteria (fixed now)

A cell (variant × timeframe) is judged on the holdout, once:

- **Passed (candidate):** holdout net R ≥ +0.05 R per trade under base costs **and** > 0 under conservative costs, development net R > 0, and holdout n ≥ 30.
- **Strong:** passed and the lower bound of the holdout 95 % bootstrap interval > 0.
- **Too few cases:** holdout n < 30. No verdict; the cell goes to forward logging only.
- **Failed:** everything else.

**Tradeable** (added at approval, 02.01.2027): only a cell that is *strong* **and** passes on both 15m and 1h, or whose holdout net R is clearly stable across the two holdout years (positive in 2025 and in 2026). The verdict states this explicitly for every passing cell.

F3 data coverage (added at approval): if OI or spot history does not cover the whole development period, F3 is not silently shortened; it is either restricted to the covered period and labelled so, or dropped and only logged forward.

With 12 cells, one false pass by chance is plausible. A pass therefore only makes a variant a candidate for the forward check; it is not a trading recommendation. No parameter is changed after the holdout run. Whatever the result, the report shows every cell, failures included.

## Forward check

Logged live from the release after this study on: every Three Drives turn on BTCUSDT 15m and 1h under the unchanged rules, with the outcome of M0 and V1–V3 and the filter states F1–F3. Re-check after 100 new turn trades per timeframe with the same criteria, on the forward data alone. At the previous study's rate (about 45 turns a year on 15m and 10 on 1h) that takes some two years on 15m; on 1h 100 cases are out of reach in useful time, so 1h gets an interim look at its first 30 cases, as orientation only, and is judged like 15m once 100 are in (`scripts/drives-forward-eval.py`). Funding counts one finite rate per 8h settlement: a duplicated row is merged, two rates for one settlement stop the evaluation. Turns whose bars from the first drive to the turn include a bar Binance never had are not recorded; the gap stays in `drives_forward_gap`.

## Approval

Approved 02.01.2027 by the orchestrator on Thorben's behalf, with the additions marked above. Logged signals are not shown in the interface; they are available through the API and the database only.

## Out of scope

Changes to the pattern rules (`drives.rs`), other coins, limit entries, further variants, and any display of the logged signals as trade recommendations in the interface.
