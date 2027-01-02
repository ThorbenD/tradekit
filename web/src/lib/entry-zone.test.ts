// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="deno.ns" />
import { assert, assertAlmostEquals, assertEquals } from 'jsr:@std/assert@1';
import { FakeTime } from 'jsr:@std/testing@1/time';
import * as window from './entry-zone.ts';
import { entryZone, livePrice, riskReward, rrPart, zoneParts, type Bars, type ZoneInput } from './entry-zone.ts';
import * as entries from './pattern-entry.ts';
import { createRoot, createSignal } from 'solid-js';

const H4 = 4 * 3_600_000;
// A short: the third drive near 110, the stop over it, the take-profits under it.
const BEAR = { tp: [103, 100, 96], sl: 113 };
const BULL = { tp: [97, 100, 104], sl: 87 };
const short = (over: Partial<ZoneInput> = {}): ZoneInput => ({ side: 'bear', entry: 104.5, enteredAt: H4 * 10, levels: BEAR, limit: { price: 108, until: H4 * 22 }, barMs: H4, ...over });

/** Bars from `from` on, each its time with a high and a low. */
const bars = (from: number, hl: [number, number, number?, number?][]): Bars => ({
  time: hl.map((_, i) => (from + i) * H4), high: hl.map((b) => b[0]), low: hl.map((b) => b[1]),
  open: hl.map((b) => b[2] ?? (b[0] + b[1]) / 2), close: hl.map((b) => b[3] ?? (b[0] + b[1]) / 2),
});

Deno.test('list, notifications and Latest use the scan entry, not the turn candle', () => {
  const row = { entryAt: H4 * 10, entry: 108, levels: BEAR };
  for (const payload of [row, { ...row, turnedAt: H4 * 9 }]) {
    const entry = entries.patternEntry(payload);
    assertEquals(entry.enteredAt, H4 * 10);
    const z = entryZone(short({ ...entry, bars: bars(9, [[113, 102], [108, 102], [108, 104]]) }))!;
    assertEquals([z.from, z.until, z.ended], [H4 * 10, H4 * 11, true]);
  }
});

Deno.test('the first touch or intrabar fill candle can stop out but cannot take TP1', () => {
  for (const mode of ['touch', 'fill'] as const) {
    const limit = { price: 108, from: H4 * 10, until: H4 * 22 };
    const first = short({ mode, limit, bars: bars(9, [[107, 104], [109, 102], [109, 102]]) });
    assertEquals(entryZone(first)!.until, H4 * 12);
    assertEquals(entryZone({ ...first, bars: bars(9, [[107, 104], [113, 102]]) })!.until, H4 * 11);
  }
  const closeFill = entryZone(short({ mode: 'fill', limit: { price: 108, from: H4 * 10, until: H4 * 22 }, bars: bars(9, [[109, 104, 107, 108], [109, 102]]) }))!;
  assertEquals(closeFill.until, H4 * 11);
});

Deno.test('an intrabar entry with a gap still skips TP1 on its first available candle', () => {
  const history = { ...bars(9, [[107, 104], [109, 102], [109, 102]]), time: [H4 * 9, H4 * 11, H4 * 12] };
  const z = entryZone(short({ mode: 'touch', bars: history }))!;
  assertEquals(z.until, H4 * 13);
});

Deno.test('limit-only rows keep their fill time, wait time and evaluation time', () => {
  const limit = { price: 108, setAt: H4 * 10, until: H4 * 22, levels: BEAR, filledAt: H4 * 13, entry: 109 };
  assertEquals(entries.patternEntry({ limit }), {
    enteredAt: H4 * 13, entry: 109, levels: BEAR, mode: 'fill',
    limit: { price: 108, from: H4 * 10, until: H4 * 22 }, outcomeAt: undefined, settled: false,
  });
  const missed = entries.patternEntry({ limit: { ...limit, filledAt: null, entry: null, outcome: 'missed', outcomeAt: H4 * 15 } });
  assertEquals([missed.enteredAt, missed.entry, missed.mode, missed.outcomeAt, missed.settled], [H4 * 10, 108, 'wait', H4 * 15, true]);
  const z = entryZone(short({ ...missed, bars: bars(10, [[109, 101, 102]]) }))!;
  assertEquals([z.until, z.ended, rrPart(z, 107, H4 * 10)], [H4 * 11, true, null], 'TP1 at the open precedes a later fill');
  const filledFirst = entryZone(short({ ...missed, bars: bars(10, [[109, 101, 105]]) }))!;
  assertEquals(filledFirst.until, H4 * 15, 'a bar that reaches the limit first cannot be a missed limit');
});

Deno.test('limit duration falls back only when expiry is missing', () => {
  assertEquals(entryZone(short({ entry: 108, limit: null }))!.until, H4 * 22);
  assertEquals(entryZone(short({ limit: { price: 108, until: null } }))!.until, H4 * 22);
  assertEquals(entryZone(short({ limit: { price: 108, until: H4 * 9 } })), null);
});

Deno.test('a forming candle uses its extremes and its hit survives a pullback and same-count rollover', () => {
  const now = H4 * 14 + 1000;
  const hit = entryZone(short({ now, forming: { time: H4 * 14, open: 107, high: 108, low: 102 } }))!;
  assertEquals([hit.until, hit.ended], [H4 * 15, true]);
  const pullback = entryZone(short({ now, price: 107, hitUntil: hit.until, bars: bars(13, [[108, 104]]) }))!;
  assertEquals(rrPart(pullback, 107, now), null);
  const rollover = entryZone(short({ now: H4 * 15, hitUntil: hit.until, bars: bars(14, [[108, 104]]) }))!;
  assertEquals([rollover.until, rollover.ended], [H4 * 15, true]);
  const corrected = entryZone(short({ hitUntil: rollover.until, bars: bars(13, [[108, 102]]) }))!;
  assertEquals(corrected.until, H4 * 14, 'an earlier confirmed hit takes precedence');
});

Deno.test('weekly live hits end Monday UTC or at the earlier planned end', () => {
  const from = Date.UTC(2026, 11, 28);
  const now = Date.UTC(2026, 11, 30);
  const monday = Date.UTC(2027, 0, 4);
  const z = short({ entry: 108, enteredAt: from, barMs: 604_800_000, timeframe: '1w', price: 102, now, limit: null });
  assertEquals(entryZone(z)!.until, monday);
  assertEquals(entryZone({ ...z, limit: { price: 108, until: now + 60_000 } })!.until, now + 60_000);
});

Deno.test('both sides use a single neutral fill and captions outside opposite edges', () => {
  for (const [input, price, oneToOne] of [
    [short(), 108, 106.5],
    [short({ side: 'bull', entry: 95.5, levels: BULL, limit: { price: 92, until: H4 * 22 } }), 92, 93.5],
  ] as const) {
    const z = entryZone(input)!;
    assertEquals([z.reference, z.oneToOne, z.referenceLabel], [price, oneToOne, 'Limit']);
    const [box, reference, edge, below] = zoneParts(z, undefined, 2);
    assertEquals([box?.kind, box?.style.fill], ['rect', '#dfe6e01a']);
    assertEquals([reference?.style.width, reference?.style.priceLabels, edge?.style.dash, edge?.points[0]?.price], [1, undefined, 'dashed', oneToOne]);
    const refLabel = `Limit ${price.toFixed(2)}`;
    assertEquals([reference?.label, edge?.label, below?.label, below?.style.fillOn],
      z.side === 'bear' ? [refLabel, null, '1:1 TP2', false] : [null, '1:1 TP2', refLabel, false]);
  }
});

Deno.test('equality keeps one price line, while a reference beyond 1:1 draws no zone', () => {
  for (const limit of [null, { price: 106.5, until: H4 * 22 }]) {
    const z = entryZone(short({ entry: limit ? 105 : 106.5, limit }))!;
    assertEquals(zoneParts(z).length, 1);
    assertEquals(zoneParts(z, undefined, 2)[0]!.label, `${limit ? 'Limit' : 'Entry'} 106.50`);
    assertEquals(rrPart(z, 106.5, H4 * 12)!.label, 'R:R 1.0');
  }
  assertEquals(entryZone(short({ entry: 105, limit: null })), null);
});

Deno.test('live R:R has a plot-edge label, neutral colours and a half-open time window', () => {
  const z = entryZone(short())!;
  const now = H4 * 12;
  assertAlmostEquals(riskReward('bear', 107, BEAR)!, 7 / 6);
  assertAlmostEquals(riskReward('bull', 92, BULL)!, 8 / 5);
  assertEquals(riskReward('bear', 99, BEAR), null);
  const rr = rrPart(z, 107.2, now)!;
  assertEquals([rr.kind, rr.label, rr.style.labelRight, rr.style.labelLeft, rr.style.textColor], ['horizontal', 'R:R 1.2', true, undefined, '#dfe6e0'], 'right end, clear of the logo at the left');
  assertEquals(rrPart(z, 104, now)!.style.textColor, '#dfe6e0a6');
  assertEquals(rrPart(z, 107, now, '#232823')!.style.textColor, '#232823');
  assertEquals(zoneParts(z, '#232823')[0]!.style.fill, '#2328231a');
  assertEquals(rrPart(z, 107, H4 * 9), null);
  assert(rrPart(z, 107, H4 * 10));
  assertEquals(rrPart(z, 107, H4 * 22), null);
  assertEquals(rrPart(z, null, now), null);
  assertEquals(rrPart(z, 113.5, now), null);
});

Deno.test('the window clock publishes start and expiry without a price update and cancels on close', () => {
  using time = new FakeTime(H4 * 10 - 1);
  const updates: number[] = [];
  const cancel = window.watchWindowClock(H4 * 10, H4 * 10 + 3, (at) => updates.push(at));
  time.tick(4);
  assertEquals(updates, [H4 * 10, H4 * 10 + 3]);
  cancel();
  window.watchWindowClock(H4 * 10 + 5, H4 * 10 + 9, (at) => updates.push(at))();
  time.tick(9);
  assertEquals(updates.length, 2);
});

Deno.test('live R:R reads the market price from a chart on another timeframe', () => {
  assertEquals(livePrice('binance-perp:XRPUSDT', { market: 'binance-perp:XRPUSDT', timeframe: '1h', price: 0.7199 }), 0.7199);
  assertEquals(livePrice('binance-perp:XRPUSDT', { market: 'binance-perp:BTCUSDT', timeframe: '4h', price: 46_600 }), null);
  assertEquals(livePrice('binance-perp:XRPUSDT', undefined), null);
  assertEquals(livePrice('binance-perp:XRPUSDT', { market: 'binance-perp:XRPUSDT', timeframe: '1h', price: Number.NaN }), null);
});

// A 4h short opened on a chart of 1h: the window keeps its own bar from that chart's prices.
const H1 = 3_600_000;
const mixedShort = { market: 'binance-perp:BTCUSDT', side: 'bear' as const, drives: [{ at: H4 * 7, price: 104 }, { at: H4 * 8, price: 106 }, { at: H4 * 9, price: 108 }], score: 60, divergence: false, levels: { tp: [103, 100, 96], sl: 113 }, enteredAt: H4 * 10, entry: 108, timeframe: '4h' };

type Tick = { price: number; closed?: window.CandleEdge; forming?: window.CandleEdge };
async function onOneHour(history: (calls: number, timeframe: string, from: number) => Bars, run: (step: (price: number | Tick, at: number) => Promise<void>, w: ReturnType<typeof window.watchPattern>) => Promise<void>, start = H4 * 10 + H1 / 2, chart = '1h') {
  const time = new FakeTime(start);
  try {
    await createRoot(async (dispose) => {
      const [tail, setTail] = createSignal<{ market: string; timeframe: string } & Tick | undefined>();
      let calls = 0;
      const w = window.watchPattern(mixedShort, tail, () => ({}), (_m, tf, _n, from) => Promise.resolve(history(tf === '4h' ? ++calls : calls, tf, from)));
      const step = async (tick: number | Tick, at: number) => {
        time.now = at;
        setTail({ market: mixedShort.market, timeframe: chart, ...(typeof tick === 'number' ? { price: tick } : tick) });
        await time.runMicrotasks();
        await Promise.resolve();
      };
      await run(step, w);
      dispose();
    });
  } finally {
    time.restore();
  }
}
const none: Bars = { time: [], open: [], high: [], low: [], close: [] };
const rect = (w: ReturnType<typeof window.watchPattern>) => w.drawings().find((d) => d.kind === 'rect');

Deno.test('on a chart of another timeframe a stop ends the window and R:R stays gone after a pullback', async () => {
  await onOneHour((_c, tf) => (tf === '4h' ? bars(10, []) : none), async (step, w) => {
    await step(108, H4 * 10 + H1);
    assertEquals(w.rr()?.label, 'R:R 1.6');
    await step(114, H4 * 10 + H1 + 60_000);
    assertEquals(w.rr(), null);
    await step(108, H4 * 10 + H1 + 120_000);
    assertEquals(w.rr(), null, 'a pullback does not reopen it');
    assertEquals(rect(w)?.points[1]!.time, H4 * 11, 'the window ends with the stop bar, and Keep drawings saves that');
    // The next 4h bar: the history now has the stop bar closed.
    await step(108, H4 * 11 + H1);
    assertEquals(w.rr(), null);
    assertEquals(rect(w)?.points[1]!.time, H4 * 11);
  });
});

Deno.test('on a chart of another timeframe TP1 ends the window, after its first bar', async () => {
  await onOneHour((calls, tf) => (tf !== '4h' ? none : calls > 1 ? bars(10, [[108.5, 106]]) : bars(10, [])), async (step, w) => {
    await step(106, H4 * 10 + H1);
    assert(w.rr());
    await step(108, H4 * 11 + H1);
    assert(w.rr(), 'a new bar: TP1 counts from here');
    await step(102.5, H4 * 11 + H1 + 60_000);
    assertEquals(w.rr(), null);
    await step(106, H4 * 11 + H1 + 120_000);
    assertEquals(w.rr(), null);
    assertEquals(rect(w)?.points[1]!.time, H4 * 12);
  });
});

Deno.test('the bar live prices are on merges with the same bar in the history', () => {
  const seen = window.observe(window.observe(undefined, H4 * 11, 107), H4 * 11, 105);
  assertEquals(seen, { time: H4 * 11, open: 107, high: 107, low: 105 });
  assertEquals(window.observe(seen, H4 * 12, 104), { time: H4 * 12, open: 104, high: 104, low: 104 });
  const m = window.withForming(bars(10, [[109, 106], [112, 104]]), seen);
  assertEquals([m.bars!.time, m.forming], [[H4 * 10], { time: H4 * 11, open: 108, high: 112, low: 104 }]);
  assertEquals(window.withForming(bars(10, [[109, 106]]), seen).forming, seen);
});

// The review's probe: two price updates of 108, the chart's 1h bar reaching 114 (or 102) between them.
for (const [extreme, label] of [[{ high: 114, low: 107 }, 'the stop'], [{ high: 109, low: 102 }, 'TP1 past the entry bar']] as const) {
  Deno.test(`on a chart of another timeframe ${label} between two prices ends the window`, async () => {
    const at = label === 'the stop' ? H4 * 10 : H4 * 11;
    await onOneHour((_c, tf) => (tf === '4h' ? bars(10, at > H4 * 10 ? [[108.5, 107]] : []) : none), async (step, w) => {
      await step({ price: 108, forming: { time: at + H1, open: 108, high: 109, low: 107 } }, at + H1 + 60_000);
      assert(w.rr(), 'open while the extremes stay inside');
      await step({ price: 108, forming: { time: at + H1, open: 108, ...extreme } }, at + H1 + 120_000);
      assertEquals(w.rr(), null, 'the close is unchanged, the bar reached it');
      assertEquals(w.ready(), true);
      assertEquals(rect(w)?.points[1]!.time, at + H4);
    }, at + H1 + 30_000);
  });
}

Deno.test('on a chart of another timeframe a hit before the pattern was opened ends the window', async () => {
  // Opened at 2h into the 4h bar; its 5m bars so far reached the stop at 1h.
  const from = H4 * 10;
  const five = { time: [from, from + H1], open: [108, 108], high: [109, 113.5], low: [107, 107], close: [108, 108] };
  await onOneHour((_c, tf) => (tf === '4h' ? bars(10, []) : five), async (step, w) => {
    await step(108, from + 2 * H1);
    assertEquals(w.rr(), null);
    assertEquals(rect(w)?.points[1]!.time, from + H4);
  }, from + 2 * H1);
});

Deno.test('a chart bar opened before the pattern bar lends it its price only', () => {
  const daily = { market: 'm', timeframe: '1d', price: 108, forming: { time: 0, open: 100, high: 130, low: 90 } };
  assertEquals(window.widen(undefined, H4 * 2, H4, daily), { time: H4 * 2, open: 108, high: 108, low: 108 });
  const together = { ...daily, forming: { time: H4 * 6, open: 107, high: 114, low: 106 } };
  assertEquals(window.widen(undefined, H4 * 6, H4, together), { time: H4 * 6, open: 107, high: 114, low: 106 }, 'a day opened with the pattern bar holds only its part so far');
  const hour = { market: 'm', timeframe: '1h', price: 108, closed: { time: H4 * 2, open: 107, high: 110, low: 106 }, forming: { time: H4 * 2 + H1, open: 108, high: 109, low: 105 } };
  assertEquals(window.widen(undefined, H4 * 2, H4, hour), { time: H4 * 2, open: 107, high: 110, low: 105 });
  const before = { ...hour, closed: { time: H4 * 2 - H1, open: 1, high: 999, low: 1 } };
  assertEquals(window.widen(undefined, H4 * 2, H4, before).high, 109, 'a bar from before the pattern bar is left out');
  assertEquals(window.early({ time: [H4 * 2, H4 * 2 + 300_000], open: [107, 1], high: [111, 109], low: [106, 104], close: [1, 1] }, H4 * 2, H4, { time: H4 * 2, open: 108, high: 112, low: 107 }), { time: H4 * 2, open: 107, high: 112, low: 104 });
});

// The pattern's 4h bars from the chart's bars, whatever their length: shorter, the same, longer.
const quiet = (n: number) => bars(10, Array.from({ length: n }, () => [108.5, 107] as [number, number]));

Deno.test('on a daily chart opened with the pattern bar a stop between two prices ends the window', async () => {
  // The review's probe: the day and the 4h bar open at 00:00; the day's high 109, then 114, at a price of 108.
  const day = H4 * 12;
  await onOneHour((_c, tf) => (tf === '4h' ? quiet(2) : none), async (step, w) => {
    await step({ price: 108, forming: { time: day, open: 108, high: 109, low: 107 } }, day + 60_000);
    assertEquals(w.rr()?.label, 'R:R 1.6');
    await step({ price: 108, forming: { time: day, open: 108, high: 114, low: 107 } }, day + 120_000);
    assertEquals(w.rr(), null);
    assertEquals(w.ready(), true);
    assertEquals(rect(w)?.points[1]!.time, day + H4);
  }, day + 30_000, '1d');
});

Deno.test('on a daily chart a high from before the pattern bar does not end it, its 5m bars do', async () => {
  const bar = H4 * 13;
  let asked = 0;
  const five = () => (Date.now() >= bar + 5 * 60_000 + 15_000 ? { time: [bar], open: [108], high: [114], low: [107], close: [108] } : none);
  await onOneHour((_c, tf) => (tf === '4h' ? quiet(3) : (asked++, five())), async (step, w) => {
    // The day opened at 00:00 and was at 130 before 04:00: not the pattern bar's.
    const daily = (high: number) => ({ price: 108, forming: { time: H4 * 12, open: 120, high: Math.max(130, high), low: 100 } });
    await step(daily(110), bar + 60_000);
    assertEquals(w.rr()?.label, 'R:R 1.6', 'the earlier high of the day is left out');
    await step(daily(114), bar + 3 * 60_000);
    assert(w.rr(), 'the bar of the day cannot tell when it reached 114');
    await step(daily(114), bar + 6 * 60_000);
    assertEquals(w.rr(), null, 'the 5m bar closed at 04:05 with 114, read again after it');
    assertEquals(rect(w)?.points[1]!.time, bar + H4);
    assert(asked >= 2);
  }, bar + 30_000, '1d');
});

Deno.test('on a chart of the pattern timeframe its own bar ends the window', async () => {
  await onOneHour((_c, tf) => (tf === '4h' ? quiet(1) : none), async (step, w) => {
    await step({ price: 108, forming: { time: H4 * 11, open: 108, high: 109, low: 107 } }, H4 * 11 + 60_000);
    assert(w.rr());
    await step({ price: 108, forming: { time: H4 * 11, open: 108, high: 114, low: 107 } }, H4 * 11 + 120_000);
    assertEquals(w.rr(), null);
    assertEquals(rect(w)?.points[1]!.time, H4 * 12);
  }, H4 * 11 + 30_000, '4h');
});
