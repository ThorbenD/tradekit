// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="deno.ns" />
import { assert, assertAlmostEquals, assertEquals } from 'jsr:@std/assert@1';
import { entryOf, entryZone, riskReward, rrPart, zoneParts, type Bars, type ZoneInput } from './entry-zone.ts';

const H4 = 4 * 3_600_000;
// A short: the third drive near 110, the stop over it, the take-profits under it.
const BEAR = { tp: [103, 100, 96], sl: 113 };
const BULL = { tp: [97, 100, 104], sl: 87 };
const short = (over: Partial<ZoneInput> = {}): ZoneInput => ({ side: 'bear', entry: 104.5, enteredAt: H4 * 10, levels: BEAR, limit: { price: 108, until: H4 * 22 }, barMs: H4, ...over });

/** Bars from `from` on, each its time with a high and a low. */
const bars = (from: number, hl: [number, number][]): Bars => ({ time: hl.map((_, i) => (from + i) * H4), high: hl.map((b) => b[0]), low: hl.map((b) => b[1]), barMs: H4 });

Deno.test('a short’s ideal is the higher of entry and limit, its worst edge the middle of the stop and TP2', () => {
  const z = entryZone(short())!;
  assertEquals([z.ideal, z.worst, z.idealLabel, z.from, z.until, z.ended], [108, 106.5, 'Limit', H4 * 10, H4 * 22, false]);
});

Deno.test('a long mirrors it: the lower of entry and limit, down to the middle of the stop and TP2', () => {
  const z = entryZone({ side: 'bull', entry: 95.5, enteredAt: H4 * 10, levels: BULL, limit: { price: 92, until: H4 * 22 }, barMs: H4 })!;
  assertEquals([z.ideal, z.worst, z.idealLabel], [92, 93.5, 'Limit']);
});

Deno.test('the entry is the ideal where it beats the limit', () => {
  const z = entryZone(short({ entry: 108.5, limit: { price: 104, until: H4 * 22 } }))!;
  assertEquals([z.ideal, z.idealLabel], [108.5, 'Entry']);
});

Deno.test('no box where even the ideal entry has less than 1:1 to TP2', () => {
  assertEquals(entryZone(short({ entry: 105, limit: null })), null);
  assertEquals(entryZone({ side: 'bull', entry: 95, enteredAt: H4 * 10, levels: BULL, limit: null, barMs: H4 }), null);
});

Deno.test('without a limit, or with one that ends before the entry, the window is twelve bars', () => {
  assertEquals(entryZone(short({ entry: 108, limit: null }))!.until, H4 * 22);
  assertEquals(entryZone(short({ entry: 108, limit: { price: 107, until: H4 * 9 }, barMs: 86_400_000 }))!.until, H4 * 10 + 12 * 86_400_000);
});

Deno.test('the first bar after the entry to reach TP1 or the stop ends the window at its close', () => {
  const tp1 = entryZone(short({ bars: bars(10, [[104, 102], [105, 104], [106, 104], [105, 102.9], [104, 100]]) }))!;
  assertEquals([tp1.until, tp1.ended], [H4 * 14, true], 'the entry bar itself reaching TP1 does not count');
  const stop = entryZone(short({ bars: bars(11, [[107, 104], [113, 106]]) }))!;
  assertEquals([stop.until, stop.ended], [H4 * 13, true]);
  const calm = entryZone(short({ bars: bars(11, [[107, 104], [108, 104]]) }))!;
  assertEquals([calm.until, calm.ended], [H4 * 22, false]);
  const long = entryZone({ side: 'bull', entry: 92, enteredAt: H4 * 10, levels: BULL, limit: null, barMs: H4, bars: bars(11, [[95, 91], [97.2, 94]]) })!;
  assertEquals([long.until, long.ended], [H4 * 13, true]);
  const late = entryZone(short({ bars: bars(30, [[104, 100]]) }))!;
  assertEquals([late.until, late.ended], [H4 * 22, false], 'bars past the window do not end it');
});

Deno.test('the live price past TP1 or the stop ends the window at the close of the bar under way', () => {
  const now = H4 * 14 + 1000;
  const tp1 = entryZone(short({ price: 102.5, now }))!;
  assertEquals([tp1.until, tp1.ended], [H4 * 15, true]);
  const stop = entryZone(short({ price: 113.2, now }))!;
  assertEquals([stop.until, stop.ended], [H4 * 15, true]);
  const calm = entryZone(short({ price: 105, now }))!;
  assertEquals([calm.until, calm.ended], [H4 * 22, false]);
  const after = entryZone(short({ price: 102.5, now: H4 * 30 }))!;
  assertEquals([after.until, after.ended], [H4 * 22, false], 'a price after the window has nothing to end');
  const long = entryZone({ side: 'bull', entry: 92, enteredAt: H4 * 10, levels: BULL, limit: null, barMs: H4, price: 97.1, now })!;
  assertEquals([long.until, long.ended], [H4 * 15, true]);
});

Deno.test('risk:reward is to TP2, and none where the price is past the stop or TP2', () => {
  assertAlmostEquals(riskReward('bear', 107, BEAR)!, 7 / 6);
  assertEquals(riskReward('bear', 113.5, BEAR), null);
  assertEquals(riskReward('bear', 99, BEAR), null);
  assertAlmostEquals(riskReward('bull', 92, BULL)!, 8 / 5);
  assertEquals(riskReward('bull', 86, BULL), null);
});

Deno.test('the zone is six borderless bands from green at the ideal to yellow at the worst, and the ideal’s line', () => {
  const z = entryZone(short())!;
  const parts = zoneParts(z);
  const bands = parts.filter((p) => p.kind === 'rect');
  assertEquals(bands.length, 6);
  assertEquals(bands[0]!.points[0]!.price, 108);
  assertEquals(bands[5]!.points[1]!.price, 106.5);
  for (let i = 1; i < 6; i++) assertEquals(bands[i]!.points[0]!.price, bands[i - 1]!.points[1]!.price, 'the bands tile the zone');
  for (const b of bands) assertEquals([b.points[0]!.time, b.points[1]!.time, String(b.style.color).slice(7)], [H4 * 10, H4 * 22, '00']);
  assert(String(bands[0]!.style.fill).startsWith('#089981'));
  assert(String(bands[5]!.style.fill).startsWith('#ffc247'));
  const line = parts.at(-1)!;
  assertEquals([line.kind, line.label, line.points, line.style.priceLabels], ['trendline', 'Limit', [{ time: H4 * 10, price: 108 }, { time: H4 * 22, price: 108 }], true]);
});

Deno.test('the risk:reward number follows the price while the window is open, in the colour of its band', () => {
  const z = entryZone(short())!;
  const now = H4 * 12;
  const mid = rrPart(z, 107.2, now)!;
  assertEquals([mid.kind, mid.label, mid.points], ['text', 'R:R 1.2', [{ time: H4 * 10, price: 107.2 }]], 'at the window’s left edge, always in view, at the price’s height');
  assert(String(mid.style.textBg).length === 9, 'on a faint backing over the candles');
  assert(!['#089981', '#ffc247', '#787b86'].includes(String(mid.style.textColor)), 'between the edges it is a mix');
  assertEquals(rrPart(z, 109, now)!.style.textColor, '#089981', 'better than the ideal is green');
  assertEquals(rrPart(z, 104, now)!.style.textColor, '#787b86', 'past the worst edge is grey');
  assertEquals(rrPart(z, 107, H4 * 22), null, 'the window has passed');
  assertEquals(rrPart({ ...z, ended: true }, 107, now), null, 'TP1 or the stop ended it');
  assertEquals(rrPart(z, null, now), null);
  assertEquals(rrPart(z, 113.5, now), null, 'past the stop');
  assertEquals(rrPart(z, 103, now), null, 'at TP1 the trade has gone');
  const long = entryZone({ side: 'bull', entry: 92, enteredAt: H4 * 10, levels: BULL, limit: null, barMs: H4 })!;
  assertEquals(rrPart(long, 97.5, now), null, 'a long past TP1');
});

Deno.test('the entry: the signal’s own, else a limit-only trade’s fill or price', () => {
  assertEquals(entryOf({ entry: 104.5, levels: BEAR, limit: { price: 108, entry: 108, levels: BEAR } }), 104.5);
  assertEquals(entryOf({ entry: null, levels: null, limit: { price: 108, entry: 108.4, levels: BEAR } }), 108.4);
  assertEquals(entryOf({ entry: null, levels: null, limit: { price: 108, entry: null, levels: BEAR } }), 108);
  assertEquals(entryOf({ entry: null, levels: null, limit: null }), undefined);
});
