// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="deno.ns" />
import { assertEquals } from 'jsr:@std/assert@1';
import { keptOrder, weightsSent } from './pane-weights.ts';

Deno.test("heights nobody set are marked as the page's own defaults", () => {
  assertEquals(weightsSent('', ['price', 'fx0'], null, []), 'price:~3,fx0:~1');
});

Deno.test('saved heights go as they are, in the saved order, a newer pane after them', () => {
  assertEquals(weightsSent('fx0:2,price:5', ['price', 'fx0', 'vol'], null, []), 'fx0:2,price:5,vol:~1');
});

Deno.test("a maximized or folded pane is the reader's own doing", () => {
  assertEquals(weightsSent('', ['price', 'fx0'], 'fx0', []), 'price:0,fx0:50');
  assertEquals(weightsSent('', ['price', 'fx0'], null, ['fx0']), 'price:~3,fx0:0.1');
});

Deno.test('a pane about to go keeps its place: the order shown is written down, heights nobody set still marked', () => {
  assertEquals(keptOrder('', ['price', 'pct', 'fx0']), 'price:~3,pct:~1,fx0:~1');
  assertEquals(keptOrder('fx0:2,price:5', ['price', 'pct', 'fx0']), 'fx0:2,price:5,pct:~1');
  // Back again, it is sent where it was.
  assertEquals(weightsSent(keptOrder('', ['price', 'pct', 'fx0']), ['price', 'fx0', 'pct'], null, []), 'price:~3,pct:~1,fx0:~1');
});
