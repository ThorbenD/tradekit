// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="deno.ns" />
import { assertEquals } from 'jsr:@std/assert@1';
import { entryOf } from './pattern-entry.ts';

const BEAR = { tp: [103, 100, 96], sl: 113 };

Deno.test('the entry: the signal’s own, else a limit-only trade’s fill or price', () => {
  assertEquals(entryOf({ entry: 104.5, levels: BEAR, limit: { price: 108, entry: 108, levels: BEAR } }), 104.5);
  assertEquals(entryOf({ entry: null, levels: null, limit: { price: 108, entry: 108.4, levels: BEAR } }), 108.4);
  assertEquals(entryOf({ entry: null, levels: null, limit: { price: 108, entry: null, levels: BEAR } }), 108);
  assertEquals(entryOf({ entry: null, levels: null, limit: null }), undefined);
});
