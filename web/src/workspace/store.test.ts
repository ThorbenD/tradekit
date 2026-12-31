// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { assert, assertEquals } from 'jsr:@std/assert';
import { merge3 } from './desktops.ts';
import { validate } from './model.ts';
import { doc, localIsOurs, resetWorkspace, update } from './store.ts';

Deno.test('a layout kept in this browser is only opened with when it is this browser’s', () => {
  assert(localIsOurs('abc123', 'abc123'), 'the copy this browser saved');
  assert(localIsOurs(null, 'abc123'), 'a copy from before the stamp existed is this browser’s own');
  assert(
    !localIsOurs('abc123', 'def456'),
    'pasting another browser’s id asks for their layout: opening with this one would save it over theirs',
  );
});

const PRESETS = { 'study:vwap': [{ name: 'Weekly', params: [1], styles: {} }] };

// Each change sets the timers that save it, which outlast the test.
Deno.test({ name: 'a reset brings the first layout back and keeps the presets', sanitizeOps: false, sanitizeResources: false }, () => {
  update((d) => {
    d.name = 'Mine';
    d.studyDefaults = { vwap: { params: [2], styles: {} }, '~presets': structuredClone(PRESETS) };
  });
  resetWorkspace();
  assert(doc.name !== 'Mine');
  assertEquals(JSON.parse(JSON.stringify(doc.studyDefaults)), { '~presets': PRESETS });
});

Deno.test('presets saved here stand beside what another device changed meanwhile', () => {
  const stored = (change: object) => validate(JSON.parse(JSON.stringify({ ...doc, studyDefaults: {}, ...change })))!;
  const merged = merge3(stored({ savedAt: 5, studyDefaults: { '~presets': PRESETS } }), stored({ savedAt: 9, timeframes: ['1h'] }), stored({ savedAt: 1 }));
  assertEquals([merged.studyDefaults, merged.timeframes], [{ '~presets': PRESETS }, ['1h']]);
});
