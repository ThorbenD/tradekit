# Order Blocks with Point of Control and RSI divergence

## Chart behaviour

Add **Order Blocks** to the built-in Indicator Picker. It draws bullish demand zones in green and bearish supply zones in red, with translucent fills, thin borders and a dashed Point of Control (POC) line. Zones begin at the origin candle and project a few bars past the latest candle. A short right-aligned label gives the timeframe, retest status where applicable and POC price, for example `4h · Touched · POC ≈ 169.72`. Lower timeframes use lighter styling when zones overlap.

The four source timeframes are 15m, 1h, 4h and 1D, each enabled by default and independently selectable. The overlay displays the selected sources at or above the chart timeframe. A 15m chart can thus show all four, a 4h chart shows 4h and 1D, and a weekly chart shows none. Each source keeps its three newest active zones in each direction. The limit stays fixed for the initial version.

### Origin and retests

- Confirm a swing high or low with three source candles on each side. Use the latest confirmed, unbroken swing in each direction. On the first source close strictly beyond that swing, a zone qualifies if the breakout candle moves in the breakout direction and its body is at least the preceding ATR(14). A wick alone does not break structure. Each swing can be broken once.
- The zone spans the full high–low range of the last opposing candle within the six source candles preceding the break. Skip dojis when choosing that candle and require a positive zone height. A zone first becomes visible when the breakout candle closes, with its left edge back at the origin.
- After confirmation, a source candle whose range overlaps the zone marks it touched. A touched zone becomes reacted when a source candle closes beyond the near edge in the expected direction. A later overlapping candle marks it retouched. A touch and reaction may share a candle. Touched zones draw more faintly, with the retest status in their labels.
- A close strictly across the far edge removes the zone, taking precedence over a touch. Wicks beyond the zone leave it active. If the three-zone limit is exceeded, discard the oldest active zone on that source and side. Evaluate changes in source order using closed candles. Same-timeframe results may first appear when the next candle opens. Replay uses only data available at the cursor.

### Point of Control

The POC is the busiest price row in the **origin candle**. For 15m use recorded minute footprints. For 1h, 4h and 1D use the existing server history at one recorded tick per row. Sum base-unit buy and sell volume across the origin interval at each row. Use the centre of the busiest row clipped to the zone, breaking ties toward the lower row. Recorded tick size determines its precision.

Treat the recording as usable when it has positive volume, contributes within the candle's price range and its total volume is within 2% of the origin candle's reported base volume. This rejects visibly incomplete or incomparable recordings, including missing history. Without a usable footprint, estimate the POC by distributing the origin's 1m candle volume over price rows, following the calculation of Frost's intrabar POC. Mark that price with `≈`. A zone with no usable price remains visible without a POC line or price label. Neither zoom, progressive retests nor newly traded volume after the origin changes the calculation.

Request data only for retained zones with drawing enabled. Load by market, origin start and duration, with bounded concurrency, caching and suppression of stale responses after a market or timeframe change. Await the data asynchronously while showing the zones. Reuse the existing footprint and candle endpoints. POC availability follows the history available on the selected market.

### Divergence

An optional **RSI divergence** setting adds confluence markers on the price chart. Use RSI(14) and regular divergences from two consecutive confirmed chart swing lows or highs. Use two chart candles on each side to confirm the pivot, and at most 60 chart candles between pivots. A bullish divergence has a lower second price low and higher RSI at that swing. A bearish divergence has a higher second price high and lower RSI.

The second swing's extreme must be inside an enabled zone of the corresponding direction that already existed when the swing candle opened and is still active when the divergence confirms. Display one marker per direction and occurrence, even if several zones qualify. Place it at confirmation so users can distinguish when it became known. The existing WaveTrend MTF or RSI study can be added separately for an oscillator pane. Notifications and automatic trading are outside this version.

## Implementation approach

- **Selected approach** A built-in Frost Script handles the zone and divergence rules, settings and chart shapes. Its existing timeframe feed gives it exchange candles and replay alignment. The worker supplies the POC through an origin-span extension of the existing intrabar lookup. The one-argument `intrapoc(time)` used by PVSRA retains its current meaning. Only the extended lookup asks the worker for trade data. Use the existing lazy loading boundaries for the overlay and its data.
- **Native Rust study** This would give direct access to the renderer and volume profile functions. It would also require threading those extra timeframe feeds through the native study path, adding draw-specific logic to the chart engine and spending its space budget. The existing Frost shapes and timeframes cover the chart behaviour.
- **Two separate indicators** Independent zones and oscillator markers would be easy to toggle, but a separate divergence indicator would need the zone history to confirm confluence. Keep the confluence toggle within Order Blocks and make the oscillator display independently selectable through the existing picker.

Use the existing serialized Frost settings and chart study visibility. Maintain the CI bundle limits, notably 81.2 kB App JS, 33.6 kB engine worker and 199.9 kB engine WASM. Verify host and scoped Frost behaviour with fixtures, native and web suites with Rust 1.95 and the configured tooling, and the chart, picker and settings in a local Orca browser preview.
