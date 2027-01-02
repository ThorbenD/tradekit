# Entry zone for the Three-Drives setup

Approved by Thorben on 2027-01-01. Updated on 2027-01-02 after review and the BTC backtest.

## Purpose

Opening a Three-Drives pattern from Signal shows the entry window, its reference price, and the price where reward to TP2 equals risk to SL. The window appears with the existing drives, take-profits and stop. Live R:R describes the current price. Hit probability is a separate project. The display leaves space for a later label.

## Signal sources and time

The active and ended lists, Record › Latest, notifications and deeplinks share one normalization. The server supplies the recorded entry time, trade levels and the limit's wait, fill, expiry and evaluation data.

- A confirmed pattern starts at the entry recorded by the confirming scan. The first candle opening at or after that time can hit TP1 or SL.
- A touch starts in the candle of the touch. A filled limit-only row starts at its fill. For a touch or intrabar fill, SL counts in the first eligible candle and TP1 counts from the next candle. A limit already crossed at the setting scan's close follows the confirmed-entry rule.
- A waiting or missed limit starts at the setting scan, including the first candle opening at that boundary. The waiting rules check TP1 at the open before considering a fill. A fill during the candle takes precedence over a later TP1 in that candle. A missed window uses its evaluation cutoff and has no live R:R.
- Limit expiry is a hard bound. The twelve-bar fallback applies when there is no expiry. A window ends at the earlier of that bound and the close of its first qualifying candle. Weekly closes are Mondays at 00:00 UTC.
- The chart uses closed candles and the forming candle's extremes. Once a candle has hit an exit for the displayed pattern, later price updates retain that hit. The clock updates at the window boundaries.

## Prices and drawings

For shorts the reference is the higher of the entry and limit prices. For longs it is the lower. The 1:1 level is the midpoint between SL and TP2. If the reference has R:R below 1:1, the zone is omitted. At equality the reference price line remains.

The window uses a single faint neutral rectangle, a thin solid `Limit` or `Entry` line with its price, and a thin dashed `1:1 TP2` line. The price of a waiting limit is labelled `Limit`. The neutral line also applies to the fallback limit drawing.

While the window is open, `R:R x.x` shows reward to TP2 divided by risk to SL at the current price. The text uses the chart's neutral colour, dimmed beyond the 1:1 edge. The R:R label is anchored inside the right edge of the plot, by the price axis, clear of the chart's logo at the left. It takes the market's live price from any chart the pattern is open on. On a chart of another timeframe the window keeps the pattern's own bar from that chart's prices over the same bar in the history, which is read again at each new bar, so a stop or TP1 ends it there too. Price and 1:1 captions sit on opposite sides of the zone. Opening a pattern frames the first drive and leaves room beyond the projected window end for the captions. Retaining a pattern waits for its history response. An explicit history failure permits saving the available geometry. The live R:R label remains transient.

## Implementation

`web/src/lib/pattern-entry.ts` normalizes the entry. `web/src/lib/entry-zone.ts` computes the window and creates existing drawing types. It loads when a pattern first opens. The server exports existing signal fields. The chart worker supplies candle extremes in its price messages.

## Addendum of 2027-01-02

The coordinator approved the neutral display on Thorben's behalf. In the BTC backtest, entries at the reference edge performed worst among the compared entry locations. The prior colour gradient implied an entry-quality ranking and was replaced by the neutral fill and the labelled reference and 1:1 lines. The review also established the timing and history rules above.
