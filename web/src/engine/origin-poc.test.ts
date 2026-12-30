// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { assertEquals } from 'jsr:@std/assert@1';
import { OriginPocFeed, footprintRequest, recordedPoc, sourceOrigins, type Origin } from './origin-poc.ts';

const origin: Origin = [1_767_571_200_000, 900_000, 100, 100, 110];

Deno.test('the footprint POC sums both taker sides, takes the lower tie and stays within the zone', () => {
  assertEquals(recordedPoc(origin, 1, [[99, 10, 40], [106, 49, 1]]), 100);
  assertEquals(recordedPoc(origin, 1, [[101, 49, 1], [103, 1, 49]]), 101.5);
  assertEquals(recordedPoc(origin, 1, [[102, 96, 1]]), undefined, 'an incomplete recording falls back');
  assertEquals(recordedPoc(origin, 1, [[80, 100, 0]]), undefined, 'a price from elsewhere cannot be the POC');
});

Deno.test('a footprint request uses the exact origin window', () => {
  const [start] = origin;
  const short = footprintRequest('binance-perp:BTCUSDT', origin);
  assertEquals(short, `/api/footprint?market=binance-perp%3ABTCUSDT&from=${start}&to=${start + 899_999}`);
  const daily: Origin = [start, 86_400_000, 100, 100, 110];
  assertEquals(footprintRequest('binance-perp:BTCUSDT', daily), `/api/footprint/history?market=binance-perp%3ABTCUSDT&from=${start}&to=${start + 86_399_999}&bar=86400000&unit=coins&ticks=1`);
});

Deno.test('an origin gets volume and bounds from its own source timeframe', () => {
  const [start] = origin;
  const cols = { time: Float64Array.of(start), volume: Float64Array.of(100), low: Float64Array.of(100), high: Float64Array.of(110) };
  const series = [{ timeframe: '15m', cols }];
  assertEquals(sourceOrigins([-4 * start - 1, -4 * start - 2], series, start + 900_000), [origin]);
  assertEquals(sourceOrigins([-4 * start - 1], series, start + 899_999), []);
});

Deno.test('an unavailable footprint gives the origin minutes once', async () => {
  const [start] = origin;
  const settled = Promise.withResolvers<void>();
  let reads = 0;
  const feed = new OriginPocFeed({
    recorded: () => Promise.resolve(undefined),
    minutes: (from, to) => {
      reads++;
      assertEquals([from, to], [start, start + 900_000]);
      const time = Float64Array.of(start, to - 60_000);
      const price = Float64Array.of(101, 104);
      return Promise.resolve({ time, open: price, high: price, low: price, close: price, volume: Float64Array.of(20, 80), buy: Float64Array.of(-1, -1) });
    },
    due: settled.resolve,
  });
  feed.want([origin]);
  feed.want([origin]);
  await settled.promise;
  const cols = feed.columns()!;
  assertEquals([cols.time[0], cols.low[0], cols.volume[0]], [-4 * start - 1, 104, 0]);
  assertEquals(feed.columns(start + 899_999), undefined);
  assertEquals(reads, 1);
});

Deno.test('a detached request cannot publish its late result', async () => {
  const read = Promise.withResolvers<number | undefined>();
  let due = 0;
  const feed = new OriginPocFeed({
    recorded: () => read.promise,
    minutes: () => Promise.reject(new Error('no minutes')),
    due: () => due++,
  });
  feed.want([origin]);
  feed.want([]);
  read.resolve(105);
  await new Promise((done) => setTimeout(done, 0));
  assertEquals(feed.columns(), undefined);
  assertEquals(due, 0);
});
