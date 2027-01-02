// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="deno.ns" />
import { assertEquals } from 'jsr:@std/assert@1';
import { patternEntry } from './pattern-entry.ts';

const BEAR = { tp: [103, 100, 96], sl: 113 };
const LIMIT = { price: 108, setAt: 10, until: 22, filledAt: 14, entry: 108.4, levels: BEAR };

Deno.test('the entry: the signal’s own, else a limit-only trade’s fill or price', () => {
  assertEquals(patternEntry({ entry: 104.5, entryAt: 12, levels: BEAR, limit: LIMIT }).entry, 104.5);
  assertEquals(patternEntry({ entry: null, levels: null, limit: LIMIT }).entry, 108.4);
  assertEquals(patternEntry({ entry: null, levels: null, limit: { ...LIMIT, filledAt: null, entry: null } }).entry, 108);
  assertEquals(patternEntry({ entry: null, levels: null, limit: null }).entry, undefined);
});
