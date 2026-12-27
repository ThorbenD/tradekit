/// <reference lib="deno.ns" />
import { assert, assertEquals } from 'jsr:@std/assert@1';
import { unpack } from './desktops.ts';
import { defaultWorkspace, type ChartPanelState } from './model.ts';
import { BOARDS, openBoard } from './boards.ts';
import { phoneFold, setPhoneFold, toggled } from './phone-fold.ts';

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

Deno.test('a board folds on the phone all but open interest and funding', () => {
  const day = BOARDS.find((b) => b.id === 'day-btc')!;
  const swing = BOARDS.find((b) => b.id === 'swing-btc')!;
  assertEquals([day.phone.fold, swing.phone.fold], ['fx1,fx2,fx3', 'fx1']);
});

Deno.test('a pane toggled in a phone fold', () => {
  assertEquals([toggled('fx1,fx2', 'fx1'), toggled('fx1', 'oi'), toggled('', 'oi')], ['fx2', 'fx1,oi', 'oi']);
});
