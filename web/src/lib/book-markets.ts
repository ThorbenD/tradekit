// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * The books an Order Book panel adds together: its own market's, and the same
 * coin's on the exchanges asked for, each named by its venue and quote —
 * `bybit-perp@USDC` — so a panel that follows a chart to another coin keeps
 * them. A coin some exchanges list by the thousand is brought to the panel's
 * own count. Pure.
 */
import type { Product } from './api';
import { coinOf } from './liquidation-venues';
import { parseMarket } from './markets';

export interface BookMarket {
  market: string;
  /** Its prices times this, and its sizes over it, are the panel's own. */
  scale: number;
}

export interface BookChoice extends BookMarket {
  name: string;
  volume: number;
}

/** Books at most: a column each in the matrix. */
export const BOOKS_MOST = 12;
/** Exchanges that stream a page no book. */
const BOOKLESS = new Set(['index', 'nado-perp', 'woofi-perp']);
export const DOLLARS = /^(USDT|USDC|USD)$/;

const parts = (base: string): [coin: string, each: number] => {
  const m = /^(.*?)x(10{2,})$/.exec(coinOf(base));
  return m ? [m[1]!, Number(m[2])] : [base, 1];
};

/**
 * What a market's prices are multiplied by to be `own`'s: by what the two last
 * traded at, as some list a coin by the thousand and do not say so (Bitunix's
 * PEPE); by their names where a price is not known. Null, another coin of the
 * same name: its price is neither the same nor thousands of times it.
 */
function scaleOf(own: Product, p: Product): number | null {
  const named = parts(own.base)[1] / parts(p.base)[1];
  if (p === own || !(own.lastPrice! > 0 && p.lastPrice! > 0)) return named;
  const ratio = own.lastPrice! / p.lastPrice!;
  const power = Math.round(Math.log10(ratio));
  const scale = 10 ** power;
  return (power === 0 || Math.abs(power) >= 3) && Math.abs(ratio / scale - 1) < 0.15 ? scale : null;
}

/** Every market of the panel's coin with a book to show, the busiest first; another quote than dollars only beside its own kind. */
export function bookChoices(market: string, products: readonly Product[]): BookChoice[] {
  const own = products.find((p) => p.market === market);
  if (!own || BOOKLESS.has(own.venue)) return [];
  const [coin] = parts(own.base);
  const best = new Map<string, BookChoice>();
  for (const p of products) {
    if (BOOKLESS.has(p.venue) || p.kind === 'index' || p.symbol.endsWith('_TESTNET') || parts(p.base)[0] !== coin) continue;
    if (DOLLARS.test(own.quote) ? !DOLLARS.test(p.quote) : p.quote !== own.quote) continue;
    // A stock's token beside a coin of the same name is another thing.
    if ((p.class ?? '') !== (own.class ?? '')) continue;
    const scale = scaleOf(own, p);
    if (scale === null) continue;
    const name = `${p.venue}@${p.quote}`;
    const volume = p.quoteVolume24h ?? 0;
    const held = best.get(name);
    if (p.market === market || !held || (volume > held.volume && held.market !== market)) best.set(name, { name, market: p.market, volume, scale });
  }
  return [...best.values()].sort((a, b) => b.volume - a.volume || (a.name < b.name ? -1 : 1));
}

/** The panel's market first, then those asked for that exist, once each; in another dollar where a venue has not the one named. */
export function bookMarkets(market: string, names: string, products: readonly Product[]): BookMarket[] {
  const out: BookMarket[] = [{ market, scale: 1 }];
  const choices = names ? bookChoices(market, products) : [];
  const wanted = names.split(',').filter(Boolean);
  const add = (c: BookChoice | undefined) => {
    if (c && out.length < BOOKS_MOST && !out.some((b) => b.market === c.market)) out.push({ market: c.market, scale: c.scale });
  };
  for (const name of wanted) {
    const venue = name.split('@')[0];
    add(choices.find((c) => c.name === name) ?? choices.find((c) => c.name.startsWith(`${venue}@`) && !wanted.includes(c.name)));
  }
  return out;
}

/** What a market is called beside others of its coin: `Futures USDT`, as its header reads. */
export function bookKind(market: string, products: readonly Product[]): { perp: boolean; quote: string } {
  const p = products.find((x) => x.market === market);
  return { perp: parseMarket(market)?.venue.endsWith('perp') ?? false, quote: p?.quote ?? '' };
}
