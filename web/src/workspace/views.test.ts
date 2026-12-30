// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { assert, assertEquals } from 'jsr:@std/assert';
import { pack, unpack } from './desktops.ts';
import { merge3 } from './desktop-merge.ts';
import { defaultWorkspace, readPanel, validate } from './model.ts';
import { CHART_VIEWS, viewPatch } from './views.ts';

Deno.test('applying Velo replaces the chart panes with the complete view through a conflicting save', () => {
  const base = defaultWorkspace();
  const id = Object.values(base.panels).find((p) => p.type === 'chart')!.id;
  const starting = base.panels[id]!;
  assert(starting.type === 'chart');
  Object.assign(starting, {
    studies: 'rsi:14,fx-tradoor.velovolume',
    studyPanes: 'rsi:14=price',
    studyStyles: { 'rsi:14/line': '#ff0000,,' },
    paneShut: 'fx0',
    paneMax: 'pct',
    phoneFold: 'fx0',
    timeframe: '15m',
    view: '9.957,8.33',
  });

  const { doc, active } = unpack(structuredClone(base), null);
  Object.assign(doc.panels[id]!, viewPatch(CHART_VIEWS[0]!));
  doc.savedAt = doc.desktops[0]!.savedAt = 20;
  const other = structuredClone(base);
  other.panels[id]!.timeframe = '30m';
  other.savedAt = other.desktops[0]!.savedAt = 30;
  const roundTrip = validate(JSON.parse(JSON.stringify(merge3(other, pack(doc, active), base, readPanel))))!;
  const chart = roundTrip.panels[id]!;
  assert(chart.type === 'chart');
  assertEquals(chart.studies, 'fx-tradoor.velovolume:1:1:1:1:1:1:1:1:1:1:1:1:0:1,oi:33023:0:0,fx-tradoor.velofunding,fx-tradoor.velopremium,fx-tradoor.veloliquidations,vpvr:800:70:20:0:0:0:0');
  assertEquals(chart.paneWeights, 'price:3.13,fx0:1.09,oi:1,fx1:0.63,fx2:0.47,fx3:1.16');
  assertEquals(chart.studyStyles, {
    'oi:33023:0:0/up': '#ffffff,,',
    'oi:33023:0:0/down': '#d1d4dc,,',
    'vpvr:800:70:20:0:0:0:0/value': '#5b9cf680,,',
    'vpvr:800:70:20:0:0:0:0/profile': '#2962ff30,,',
    'vpvr:800:70:20:0:0:0:0/va': ',,1',
  });
  assertEquals([chart.paneShut, chart.paneMax, chart.studyPanes, chart.phoneFold], [undefined, undefined, undefined, '']);
  assertEquals(chart.removed, 'ribbon,volume,liquidations');
  assertEquals([chart.market, chart.timeframe, chart.view], [starting.market, '30m', '9.957,8.33']);
});

Deno.test('editing an applied Velo style does not change the preset for the next chart', () => {
  const applied = viewPatch(CHART_VIEWS[0]!);
  applied.studyStyles['oi:33023:0:0/up'] = '#ff0000,,';
  assertEquals(viewPatch(CHART_VIEWS[0]!).studyStyles['oi:33023:0:0/up'], '#ffffff,,');
});
