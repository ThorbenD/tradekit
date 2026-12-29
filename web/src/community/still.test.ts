// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="deno.ns" />
/// <reference lib="dom" />
import { assertEquals } from 'jsr:@std/assert@1';
import { boxOf, paint, sizeOf, type Still } from './still.ts';

const text = (align: CanvasTextAlign, baseline: CanvasTextBaseline): Still['texts'][number] => [-1, 100, 50, '1.00', '#ffffff', align, baseline, 20, 0, '#000000', 0];

Deno.test('a text has its box around it wherever it is anchored', () => {
  assertEquals(boxOf(text('left', 'middle'), 40, 2), [100, 36, 40, 28]);
  assertEquals(boxOf(text('center', 'top'), 40, 2), [80, 46, 40, 28]);
  assertEquals(boxOf(text('right', 'bottom'), 40, 1), [60, 28, 40, 24]);
});

Deno.test('a card is asked for in whole pixels of the screen', () => {
  assertEquals(sizeOf(472.5, 264.9, 1, 2), { w: 472, h: 264, dpr: 1 });
  assertEquals(sizeOf(400, 225, 1.25, 2), { w: 500, h: 281, dpr: 1.25 });
  assertEquals(sizeOf(343, 193, 3, 2), { w: 686, h: 386, dpr: 2 });
});

Deno.test('words behind the candles are drawn before them, the others after', () => {
  const drawn: string[] = [];
  const ctx = new Proxy({} as Record<string, unknown>, {
    get: (o, k: string) => (k === 'fill' ? (path: { d: string }) => drawn.push(path.d) : k === 'fillText' ? (t: string) => drawn.push(t) : k in o ? o[k] : () => ({ width: 10 })),
    set: (o, k: string, v) => ((o[k] = v), true),
  });
  const canvas = { getContext: () => ctx } as unknown as HTMLCanvasElement;
  const page = globalThis as { Path2D?: unknown };
  const had = page.Path2D;
  page.Path2D = class {
    constructor(readonly d: string) {}
  };
  const word = (t: string): Still['texts'][number] => [-1, 0, 0, t, '#fff', 'left', 'top', 12, 0, 0, 0];
  const card: Still = { w: 10, h: 10, dpr: 1, ground: '#000', clips: [], shapes: [[-1, '#111', 'grid'], [-1, '#222', 'box'], [-1, '#333', 'candles']], texts: [word('SWEEP'), word('64,000')] };
  try {
    paint(canvas, card);
    assertEquals(drawn.splice(0), ['grid', 'box', 'candles', 'SWEEP', '64,000']);
    paint(canvas, { ...card, back: [2, 1] });
    assertEquals(drawn, ['grid', 'box', 'SWEEP', 'candles', '64,000']);
  } finally {
    page.Path2D = had;
  }
});
