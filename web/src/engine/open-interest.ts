// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * Aggregated open interest for a chart that shows it: the server's summed
 * candles, fetched by `OpenInterestFeed` (served.ts) and folded by the engine
 * into the chart's bars. Here its venues and the study's bits.
 */

/** The server's venues, in the order the study's `venues` bits count them. */
export const OI_VENUES = ['binance-usdt', 'bybit-usdt', 'okx-usdt', 'deribit-usd', 'hyperliquid-usd', 'binance-usd', 'bybit-usd', 'okx-usd', 'blofin-usdt', 'binance-usdc', 'bybit-usdc', 'bitfinex-usdt', 'kraken-usd', 'htx-usdt', 'htx-usd'] as const;
export const OI_ALL = (1 << OI_VENUES.length) - 1;
/** Set on venues chosen in the settings since it exists: the bits are then exactly the venues chosen (Velo's eight are 255). As tradoor_core::OI_EXPLICIT. */
export const OI_EXPLICIT = 1 << 15;

/** The `oi` study's venue bits, or null when the chart does not show it. */
export function oiVenues(studies: string, hidden?: ReadonlySet<string>): number | null {
  for (const token of studies.split(',')) {
    const study = token.trim();
    const [kind, venues] = study.split(':');
    if (kind !== 'oi' || hidden?.has(study)) continue;
    const bits = Number(venues ?? OI_ALL) || OI_ALL;
    // An explicit choice is that choice; unflagged, every venue there was when it was saved with them all (the first 8, then 9, then 12) is every venue now.
    if (bits & OI_EXPLICIT) return bits & OI_ALL || OI_ALL;
    return [255, 511, 4095].includes(bits) ? OI_ALL : bits & OI_ALL || OI_ALL;
  }
  return null;
}

/** The coin behind a symbol: `BTCUSDT` → `BTC`, `1000PEPEUSDT` → `1000PEPE`. */
export function coinOf(symbol: string): string {
  return symbol.replace(/(USDT|USDC|FDUSD|BUSD|USD)$/, '') || symbol;
}
