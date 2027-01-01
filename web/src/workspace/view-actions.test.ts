// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { assert, assertEquals } from 'jsr:@std/assert';
import { FakeTime } from 'jsr:@std/testing@1/time';
import { toasts } from '../lib/toasts.ts';
import { addDesktop, freshLayout } from './desktop-edits.ts';
import { activeDesktop, doc, patchPanel, switchDesktop, update } from './store.ts';
import { foldedOnPhone, phoneFold, setPhoneFold } from './phone-fold.ts';
import { applyChartView } from './view-actions.ts';
import { CHART_VIEWS } from './views.ts';

Deno.test('the Apply notice restores the original chart layout even after switching desktops', () => {
  using _time = new FakeTime();
  const id = Object.values(doc.panels).find((p) => p.type === 'chart')!.id;
  const desk = activeDesktop();
  patchPanel(id, { studies: 'rsi:14', paneShut: 'pct', studyStyles: { 'rsi:14/line': '#ff0000,,' } });
  setPhoneFold(desk, id, null);
  let second = '';
  update((draft) => { second = addDesktop(draft, freshLayout(), Date.now())!; });

  applyChartView(id, CHART_VIEWS[0]!, 'Velo view applied');
  const chart = doc.panels[id]!;
  assert(chart.type === 'chart');
  assert(chart.studies.includes('vpvr'));
  patchPanel(id, { timeframe: '15m' });
  switchDesktop(second);
  const active = Object.values(doc.panels)[0]!;
  assert(active.type === 'chart');
  const untouched = active.studies;

  const undo = toasts().at(-1)?.action;
  assert(undo);
  undo();
  assertEquals(active.studies, untouched);
  switchDesktop(desk);
  const restored = doc.panels[id]!;
  assert(restored.type === 'chart');
  assertEquals(restored.studies, 'rsi:14');
  assertEquals(restored.studyStyles, { 'rsi:14/line': '#ff0000,,' });
  assertEquals(restored.paneShut, 'pct');
  assertEquals(restored.timeframe, '15m');
  assertEquals(phoneFold(desk, id), null);
});

Deno.test('applying Flow-Check folds its phone panes and Undo restores the previous layout', () => {
  const view = CHART_VIEWS.find((v) => v.label === 'Flow-Check')!;
  const chart = Object.values(doc.panels).find((p) => p.type === 'chart')!;
  const before = chart.studies;
  const desk = activeDesktop();
  setPhoneFold(desk, chart.id, 'oi');
  applyChartView(chart.id, view, 'Flow-Check applied');
  assertEquals(chart.studies, view.layout.studies);
  assertEquals(foldedOnPhone(phoneFold(desk, chart.id), chart), 'fx1,fx2,fx3,fx4');
  const undo = toasts().at(-1)?.action;
  assert(undo);
  undo();
  assertEquals(chart.studies, before);
  assertEquals(phoneFold(desk, chart.id), 'oi');
});
