// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="deno.ns" />
import { assertEquals } from 'jsr:@std/assert@1';
import { coinOf, oiBits, OI_VENUES, oiVenues, OI_ALL, OI_EXPLICIT } from './open-interest.ts';
import { OpenInterestFeed, stepFor } from './served.ts';

Deno.test('the study, its venues, the coin and the step', () => {
  assertEquals(oiVenues('ema:50,oi:5:1:0'), 5);
  assertEquals(oiVenues('oi'), OI_ALL);
  assertEquals([oiVenues('oi:255:1'), oiVenues('oi:511'), oiVenues('oi:4095'), oiVenues('oi:3')], [OI_ALL, OI_ALL, OI_ALL, 3], 'all of them when saved is all of them now');
  assertEquals([oiVenues('oi:32767'), oiVenues('oi:65535'), oiVenues('oi:262143')], [OI_ALL, 32767, 262143], 'one that is in no total is asked for when it is ticked');
  assertEquals([...new Set(OI_VENUES.filter((_, i) => OI_ALL & (1 << i)).map((v) => v.split('-')[0]))], ['binance', 'bybit', 'okx', 'hyperliquid', 'gate', 'bitget'], 'a total is the six big exchanges');
  assertEquals([...new Set(OI_VENUES.filter((_, i) => !(OI_ALL & (1 << i))).map((v) => v.split('-')[0]))], ['deribit', 'blofin', 'bitfinex', 'kraken', 'htx'], 'and every market of theirs');
  assertEquals([oiBits(32767), oiBits(3), oiBits(0)], [OI_ALL, 3, 0], 'the boxes ticked are those asked for');
  assertEquals([oiBits(33023), oiBits(OI_EXPLICIT | 32768), oiBits(OI_EXPLICIT | 65535)], [255, 32768, 65535]);
  assertEquals(oiVenues('ema:50'), null);
  assertEquals([oiVenues(`oi:${OI_EXPLICIT | 255}:0:0`), oiVenues(`oi:${OI_EXPLICIT | 3}`), oiVenues(`oi:${OI_EXPLICIT}`)], [255, 3, OI_ALL], 'an explicit choice is exactly that choice');
  assertEquals([coinOf('BTCUSDT'), coinOf('1000PEPEUSDT'), coinOf('ETHUSDC'), coinOf('BTCUSD')], ['BTC', '1000PEPE', 'ETH', 'BTC']);
  assertEquals([stepFor(60_000), stepFor(900_000), stepFor(14_400_000), stepFor(86_400_000)], [60_000, 900_000, 3_600_000, 86_400_000]);
});

Deno.test('open interest asks once while the chart’s history comes in and recalibrates when extended', async () => {
  const asked: string[] = [];
  const real = globalThis.fetch;
  globalThis.fetch = ((input: string | URL | Request) => {
    const href = String(input);
    asked.push(href);
    const q = new URLSearchParams(href.slice(href.indexOf('?')));
    const step = Number(q.get('step'));
    const time: number[] = [];
    for (let t = Math.floor(Number(q.get('from')) / step) * step; t < Number(q.get('to') ?? Date.now()); t += step) time.push(t);
    return Promise.resolve(new Response(JSON.stringify({ time, open: time, high: time, low: time, close: time })));
  }) as typeof fetch;
  let held: number[] = [];
  const feed = new OpenInterestFeed(([time]) => (held = [...time]));
  const Q = 900_000;
  const settle = () => new Promise((r) => setTimeout(r, 0));
  try {
    const last = Math.floor(Date.now() / Q) * Q;
    const reach = last - 5_999 * Q;
    // The chart's first bar moving back as its history comes in, the reach it loads to known from the start.
    for (const first of [last - 599 * Q, last - 2_099 * Q, last - 5_999 * Q]) {
      feed.follow('BTC', Q, Math.min(first, reach), 255);
      await settle();
    }
    assertEquals(asked.length, 1, 'one request on load');
    feed.follow('BTC', Q, reach - 1_000 * Q, 255);
    await settle();
    const q = new URLSearchParams(asked[1]!.split('?')[1]);
    assertEquals([asked.length, q.get('from'), q.get('to')], [2, String(reach - 1_000 * Q), null]);
    assertEquals([held.length, held[0], held[1]! - held[0]!], [7_000, reach - 1_000 * Q, Q]);
  } finally {
    feed.stop();
    globalThis.fetch = real;
  }
});

Deno.test('a hidden open interest study fetches nothing: its venues read as none', () => {
  assertEquals(oiVenues('rsi:14,oi:33023', new Set(['oi:33023'])), null);
  assertEquals(oiVenues('oi:33023', new Set(['ribbon'])), 255);
});
