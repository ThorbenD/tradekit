// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { assertEquals } from 'jsr:@std/assert@1';
import type { Product } from './api.ts';
import { bookChoices, bookMarkets, BOOKS_MOST } from './book-markets.ts';

const product = (market: string, base: string, quote: string, quoteVolume24h: number, more: Partial<Product> = {}): Product => {
  const [venue, symbol] = market.split(':') as [string, string];
  return { market, venue, symbol, base, quote, kind: venue.endsWith('perp') ? 'perp' : 'spot', priceDecimals: null, quoteVolume24h, lastPrice: null, changePct: 0, ...more };
};
const PRODUCTS = [
  product('binance-perp:PEPEUSDT', '1000PEPE', 'USDT', 900),
  product('okx-perp:PEPEUSDT', 'PEPE', 'USDT', 500),
  product('bybit-perp:1000PEPEUSDT', '1000PEPE', 'USDT', 700),
  product('hyperliquid-perp:1000PEPEUSD', '1000PEPE', 'USD', 300),
  product('binance-spot:PEPEUSDC', 'PEPE', 'USDC', 50),
  product('upbit-spot:PEPEKRW', 'PEPE', 'KRW', 800),
  product('nado-perp:PEPEUSDT', 'PEPE', 'USDT', 100),
  product('index:PEPE', 'PEPE', 'USD', 1, { venue: 'index', kind: 'index' }),
  product('gate-spot:PEPEUSDT', 'PEPE', 'USDT', 40, { class: 'stock' }),
  product('okx-perp:DOGEUSDT', 'DOGE', 'USDT', 5_000),
];

Deno.test('the coin on every exchange with a book, in dollars, the busiest first', () => {
  assertEquals(bookChoices('okx-perp:PEPEUSDT', PRODUCTS).map((c) => c.market), ['binance-perp:PEPEUSDT', 'bybit-perp:1000PEPEUSDT', 'okx-perp:PEPEUSDT', 'hyperliquid-perp:1000PEPEUSD', 'binance-spot:PEPEUSDC']);
  assertEquals(bookChoices('upbit-spot:PEPEKRW', PRODUCTS).map((c) => c.market), ['upbit-spot:PEPEKRW'], 'won beside won alone');
  assertEquals(bookChoices('index:PEPE', PRODUCTS), []);
});

Deno.test('its own market first, listings by the thousand brought to its count', () => {
  const list = bookMarkets('okx-perp:PEPEUSDT', 'binance-perp@USDT,okx-perp@USDT,binance-spot@USDC', PRODUCTS);
  assertEquals(list, [{ market: 'okx-perp:PEPEUSDT', scale: 1 }, { market: 'binance-perp:PEPEUSDT', scale: 1 / 1000 }, { market: 'binance-spot:PEPEUSDC', scale: 1 }]);
  assertEquals(bookMarkets('binance-perp:PEPEUSDT', 'okx-perp@USDT', PRODUCTS)[1], { market: 'okx-perp:PEPEUSDT', scale: 1000 });
});

Deno.test('a venue without the dollar asked for gives the one it has, once', () => {
  assertEquals(bookMarkets('okx-perp:PEPEUSDT', 'hyperliquid-perp@USDT,hyperliquid-perp@USD', PRODUCTS).map((b) => b.market), ['okx-perp:PEPEUSDT', 'hyperliquid-perp:1000PEPEUSD']);
  assertEquals(bookMarkets('okx-perp:PEPEUSDT', 'kraken-perp@USD', PRODUCTS).length, 1);
});

Deno.test('alone until the catalogue is read, and never more than there is room for', () => {
  assertEquals(bookMarkets('okx-perp:PEPEUSDT', 'binance-perp@USDT', []), [{ market: 'okx-perp:PEPEUSDT', scale: 1 }]);
  const many = Array.from({ length: 20 }, (_, i) => product(`v${String.fromCharCode(97 + i)}-perp:XUSDT`, 'X', 'USDT', i));
  assertEquals(bookMarkets(many[0]!.market, many.map((p) => `${p.venue}@USDT`).join(','), many).length, BOOKS_MOST);
});

Deno.test('counted by its price where the name does not say, and another coin of the name left out', () => {
  const list = [
    product('binance-perp:1000PEPEUSDT', '1000PEPE', 'USDT', 900, { lastPrice: 0.0037278 }),
    product('bitunix-perp:PEPEUSDT', 'PEPE', 'USDT', 80, { lastPrice: 0.0037268 }),
    product('okx-perp:PEPEUSDT', 'PEPE', 'USDT', 500, { lastPrice: 0.000003725 }),
    product('mexc-spot:PEPEUSDT', 'PEPE', 'USDT', 5, { lastPrice: 0.41 }),
  ];
  assertEquals(bookMarkets('binance-perp:1000PEPEUSDT', 'bitunix-perp@USDT,okx-perp@USDT,mexc-spot@USDT', list).slice(1), [
    { market: 'bitunix-perp:PEPEUSDT', scale: 1 },
    { market: 'okx-perp:PEPEUSDT', scale: 1000 },
  ]);
});
