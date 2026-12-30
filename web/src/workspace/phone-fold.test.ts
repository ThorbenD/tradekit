// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="deno.ns" />
import { assert, assertEquals } from 'jsr:@std/assert@1';
import { unpack } from './desktops.ts';
import { defaultWorkspace, type ChartPanelState } from './model.ts';
import { BOARDS, openBoard } from './boards.ts';
import { foldedOnPhone, idleStudies, phoneFold, setPhoneFold, toggled } from './phone-fold.ts';
import { validate } from './model.ts';

Deno.test('a phone fold leaves the layout alone', () => {
  const doc = unpack(defaultWorkspace(), null).doc;
  const got = openBoard(doc, BOARDS[0]!);
  assert(got !== 'full');
  const main = doc.desktops.find((d) => d.id === got.desktop)!.panels![got.main] as ChartPanelState;
  const before = structuredClone(main);
  setPhoneFold(got.desktop, got.main, 'oi,fx0');
  assertEquals(phoneFold(got.desktop, got.main), 'oi,fx0');
  assertEquals(main, before, 'paneShut and the rest as they were');
});

Deno.test('without a phone fold the phone follows the layout', () => {
  assertEquals(phoneFold('desk-none', 'chart-none'), null);
});

Deno.test('a board folds on the phone all but CVD and open interest', () => {
  const day = BOARDS.find((b) => b.id === 'day-btc')!;
  const swing = BOARDS.find((b) => b.id === 'swing-btc')!;
  assertEquals([day.phone.fold, swing.phone.fold], ['fx1,fx2,fx3,fx4', 'fx1,fx2,fx3']);
});

Deno.test('the phone fold travels with the board: opened on one device, a phone without a pref of its own folds', () => {
  const doc = unpack(defaultWorkspace(), null).doc;
  const got = openBoard(doc, BOARDS.find((b) => b.id === 'day-btc')!);
  assert(got !== 'full');
  // As another device reads the synced document: no pref of its own there.
  const synced = validate(JSON.parse(JSON.stringify(doc)))!;
  const main = synced.desktops.find((d) => d.id === got.desktop)!.panels![got.main] as ChartPanelState;
  assertEquals(main.phoneFold, 'fx1,fx2,fx3,fx4', 'the board default is part of the layout');
  assertEquals(foldedOnPhone(null, main), 'fx1,fx2,fx3,fx4', 'no pref: the board default, so the heatmap is off too');
  assertEquals(foldedOnPhone('fx2', main), 'fx2', 'the phone’s own taps win');
  assertEquals(foldedOnPhone(null, { phoneFold: undefined }), null, 'a chart that is no board’s follows the layout');
});

Deno.test('a phone fold read from a stored document is a short list or nothing', () => {
  const doc = defaultWorkspace();
  const chart = Object.values(doc.panels).find((p) => p.type === 'chart')!;
  (chart as unknown as Record<string, unknown>).phoneFold = 42;
  const back = validate(JSON.parse(JSON.stringify(doc)))!;
  assertEquals((back.panels[chart.id] as ChartPanelState).phoneFold, undefined);
});

Deno.test('folded panes idle like hidden ones: their studies are sent as hidden', () => {
  const studies = [{ id: 'oi:33023', group: 'oi' }, { id: 'fx-tradoor.velopremium', group: 'fx1' }, { id: 'fx-tradoor.wavetrendmtf', group: 'fx3' }, { id: 'sessions', group: 'price' }];
  assertEquals(idleStudies(studies, ['fx1', 'fx3']), ['fx-tradoor.velopremium', 'fx-tradoor.wavetrendmtf']);
  assertEquals(idleStudies(studies, ['price']), [], 'the price pane never folds its studies away');
  assertEquals(idleStudies(studies, []), []);
});

Deno.test('a pane toggled in a phone fold', () => {
  assertEquals([toggled('fx1,fx2', 'fx1'), toggled('fx1', 'oi'), toggled('', 'oi')], ['fx2', 'fx1,oi', 'oi']);
});
