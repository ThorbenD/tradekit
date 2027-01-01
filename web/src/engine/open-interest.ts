// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * Aggregated open interest for a chart that shows it: the server's summed
 * candles, fetched by `OpenInterestFeed` (served.ts) and folded by the engine
 * into the chart's bars. Here its venues and the study's bits.
 */

/** The server's venues, in the order the study's `venues` bits count them. */
export const OI_VENUES = ['binance-usdt', 'bybit-usdt', 'okx-usdt', 'deribit-usd', 'hyperliquid-usd', 'binance-usd', 'bybit-usd', 'okx-usd', 'blofin-usdt', 'binance-usdc', 'bybit-usdc', 'bitfinex-usdt', 'kraken-usd', 'htx-usdt', 'htx-usd', 'gate-usdt', 'bitget-usdt', 'bitget-usdc'] as const;
/** Those every total is made of, the server's `OiVenue::TOTAL`: Binance, Bybit, OKX, Hyperliquid, Gate and Bitget. The rest can be ticked. */
export const OI_ALL = 0x386f7;
/** Bit 15 on saved TradeKit layouts meant explicit venues before Gate was added.
 * New choices use bit 18, so Gate can also be selected on its own. See oi_venues in Rust. */
export const OI_EXPLICIT = 1 << 18;
export function oiBits(bits: number): number {
  if ([255, 511, 4095, 32767].includes(bits)) return OI_ALL;
  if (bits >= 0x8000 && bits <= 0xffff) return (bits & 0x7fff) || OI_ALL;
  return bits & (OI_EXPLICIT - 1);
}

/** The `oi` study's venue bits, or null when the chart does not show it. */
export function oiVenues(studies: string, hidden?: ReadonlySet<string>): number | null {
  for (const token of studies.split(',')) {
    const study = token.trim();
    const [kind, venues] = study.split(':');
    if (kind !== 'oi' || hidden?.has(study)) continue;
    return oiBits(Number(venues ?? OI_ALL)) || OI_ALL;
  }
  return null;
}

/** The coin behind a symbol: `BTCUSDT` → `BTC`, `1000PEPEUSDT` → `1000PEPE`. */
export function coinOf(symbol: string): string {
  return symbol.replace(/(USDT|USDC|FDUSD|BUSD|USD)$/, '') || symbol;
}
