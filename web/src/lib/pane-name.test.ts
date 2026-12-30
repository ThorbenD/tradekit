// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="deno.ns" />
import { assertEquals } from 'jsr:@std/assert@1';
import { paneName } from './pane-name.ts';

Deno.test('a folded legend keeps one short name a pane: what the pane is, not its settings', () => {
  assertEquals(paneName(['Velo · Aggregated Funding · 1h · Close · OI-weighted · 8 venues']), 'Velo · Aggregated Funding');
  assertEquals(paneName(['Aggregated OI Coins Candles · 8 venues']), 'Aggregated OI Coins Candles · 8 venues');
  assertEquals(paneName(['RSI 14', 'MACD 12 26 9']), 'RSI 14 · MACD 12 26 9', 'two studies in a pane, both named');
  assertEquals(paneName(['A · x', 'B', 'C']), 'A · B · C');
  assertEquals(paneName([]), '');
});
