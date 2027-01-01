// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="deno.ns" />
import { assert, assertEquals } from 'jsr:@std/assert@1';
import { addDesktop, freshLayout, removeDesktop } from './desktop-edits.ts';
import { moveTo, pack, unpack } from './desktops.ts';
import { aheadOf, keepMarkets, merge, merge3 as mergeCopies, sameDoc } from './desktop-merge.ts';
import { defaultWorkspace, MAX_DESKTOPS, readPanel, validate, type WorkspaceDoc } from './model.ts';
import { firstWorkspace } from './first.ts';

const merge3 = (ours: WorkspaceDoc, theirs: WorkspaceDoc, base: WorkspaceDoc | null, agreed = false, fresh = false) => mergeCopies(ours, theirs, base, readPanel, agreed, fresh);
const stored = (doc: WorkspaceDoc): WorkspaceDoc => validate(JSON.parse(JSON.stringify(doc)))!;
const chartsOf = (doc: WorkspaceDoc) => Object.values(doc.panels).filter((p) => p.type === 'chart').length;

Deno.test('a document from before desktops is one desktop, its layout as it was', () => {
  const old = defaultWorkspace() as Partial<WorkspaceDoc>;
  delete old.desktops;
  delete old.desktopsAt;
  const doc = stored(old as WorkspaceDoc);
  assertEquals(doc.desktops.length, 1);
  assertEquals(Object.keys(doc.desktops[0]!.panels!), Object.keys(doc.panels));
});

Deno.test('a desktop added, switched to and back, each keeps its own layout through a save', () => {
  let { doc, active } = unpack(defaultWorkspace(), null);
  const first = active;
  const second = addDesktop(doc, freshLayout(), 5)!;
  assert(moveTo(doc, active, second));
  active = second;
  assertEquals(chartsOf(doc), 1, 'the new desktop: one chart');
  const back = unpack(stored(pack(doc, active)), first);
  assertEquals(back.active, first);
  assertEquals(Object.keys(back.doc.panels).length, 8, 'the first desktop as it was');
  assertEquals(back.doc.desktops.find((d) => d.id === first)!.root, undefined, 'the one on screen holds no copy');
});

Deno.test('two tabs on two desktops merge, neither undoing the other', () => {
  const base = stored(defaultWorkspace());
  const second = addDesktop(base, freshLayout(), 10)!;
  const a = unpack(structuredClone(base), base.desktops[0]!.id);
  const b = unpack(structuredClone(base), second);
  // Tab A drops a panel from desktop 1 at 20; tab B recolours its desktop 2 at 30.
  const dropped = Object.keys(a.doc.panels)[1]!;
  delete a.doc.panels[dropped];
  a.doc.savedAt = 20;
  a.doc.desktops[0]!.savedAt = 20;
  b.doc.theme = { up: '#0f0' };
  b.doc.savedAt = 30;
  b.doc.desktops[1]!.savedAt = 30;
  const m = merge(pack(a.doc, a.active), pack(b.doc, b.active));
  assert(!(dropped in m.desktops[0]!.panels!), 'tab A’s edit kept');
  assertEquals(m.desktops[1]!.theme, { up: '#0f0' }, 'tab B’s colours, on its desktop alone');
  assertEquals(m.theme, {}, 'desktop 1 keeps its own');
  assertEquals(m.desktops[1]!.savedAt, 30);
  assert(aheadOf(m, pack(b.doc, b.active)), 'B still needs A’s desktop');
});

/** As the server hands a copy back: every object's keys sorted. */
const sorted = (v: unknown): unknown =>
  Array.isArray(v) ? v.map(sorted) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : 1)).map(([k, x]) => [k, sorted(x)])) : v;

Deno.test('two PCs on one desktop: a watchlist symbol from one survives a market switch on the other', () => {
  const base = sorted(stored(defaultWorkspace())) as WorkspaceDoc;
  const pc = (at: number, edit: (doc: WorkspaceDoc) => void) => {
    const u = unpack(structuredClone(base), null);
    edit(u.doc);
    u.doc.savedAt = at;
    u.doc.desktops.find((d) => d.id === u.active)!.savedAt = at;
    return pack(u.doc, u.active);
  };
  const ofType = (doc: WorkspaceDoc, type: string) => Object.values(doc.panels).find((p) => p.type === type)! as { id: string; markets?: string[]; market?: string; studies?: string };
  // PC A adds a symbol at 20 and saves; PC B, not yet told, switches its chart at 30.
  const a = pc(20, (d) => ofType(d, 'watchlist').markets!.push('binance-perp:SOLUSDT'));
  const b = pc(30, (d) => void (ofType(d, 'chart').market = 'binance-perp:ETHUSDT'));
  const m = merge3(b, sorted(a) as WorkspaceDoc, base);
  assert(ofType(m, 'watchlist').markets!.includes('binance-perp:SOLUSDT'), 'A’s symbol kept');
  assertEquals(ofType(m, 'chart').market, 'binance-perp:ETHUSDT', 'B’s market kept');
  assertEquals(m.desktops[0]!.panels, m.panels, 'the first desktop mirrored on top');
  assert(validate(JSON.parse(JSON.stringify(m))), 'a document that opens');
  // Both changed one chart: the newer one's.
  const a2 = pc(40, (d) => void (ofType(d, 'chart').studies = 'rsi:14'));
  assertEquals(ofType(merge3(b, a2, base), 'chart').studies, 'rsi:14');
  // Nothing changed here: the server's copy as it is, with no save owed.
  assert(sameDoc(merge3(base, a, base), a));
});

Deno.test('a later timeframe change from a stale client keeps the saved Velo studies', () => {
  const base = stored(defaultWorkspace());
  const desktop = addDesktop(base, freshLayout(), 10)!;
  const id = Object.keys(base.desktops.at(-1)!.panels!)[0]!;
  const velo = 'fx-tradoor.velovolume,oi:33023,fx-tradoor.velofunding,fx-tradoor.velopremium,fx-tradoor.veloliquidations,vpvr';
  const saved = structuredClone(base);
  const local = structuredClone(base);
  const savedDesk = saved.desktops.at(-1)!;
  const localDesk = local.desktops.at(-1)!;
  const savedChart = savedDesk.panels![id]!;
  const localChart = localDesk.panels![id]!;
  assert(savedChart.type === 'chart' && localChart.type === 'chart');
  savedChart.studies = velo;
  savedChart.paneWeights = 'price:3,fx0:1,oi:1,fx1:1,fx2:1,fx3:1';
  saved.savedAt = savedDesk.savedAt = 20;
  localChart.timeframe = '15m';
  local.savedAt = localDesk.savedAt = 30;

  const merged = unpack(merge3(local, saved, base), desktop).doc.panels[id]!;
  assert(merged.type === 'chart');
  assertEquals(merged.studies, velo);
  assertEquals(merged.timeframe, '15m');
  assertEquals(merged.paneWeights, savedChart.paneWeights);
});

Deno.test('a newer timeframe edit keeps studies added to a fresh chart before validation', () => {
  const base = defaultWorkspace();
  const desktop = addDesktop(base, freshLayout(), 10)!;
  const id = Object.keys(base.desktops[1]!.panels!)[0]!;
  const ours = structuredClone(base);
  const theirs = stored(base);
  const localChart = ours.desktops[1]!.panels![id]!;
  const remoteChart = theirs.desktops[1]!.panels![id]!;
  assert(localChart.type === 'chart' && remoteChart.type === 'chart');
  localChart.studies = 'oi:33023,vpvr,rsi:14';
  ours.savedAt = ours.desktops[1]!.savedAt = 20;
  remoteChart.timeframe = '1h';
  theirs.savedAt = theirs.desktops[1]!.savedAt = 30;

  const merged = unpack(merge3(ours, theirs, base), desktop).doc.panels[id]!;
  assert(merged.type === 'chart');
  assertEquals(merged.studies, 'oi:33023,vpvr,rsi:14');
  assertEquals(merged.timeframe, '1h');
});

Deno.test('concurrent study edits keep the winning chart layout together', () => {
  const base = stored(defaultWorkspace());
  const chartOf = (doc: WorkspaceDoc) => Object.values(doc.panels).find((p) => p.type === 'chart')!;
  const preset = structuredClone(base);
  const stale = structuredClone(base);
  Object.assign(chartOf(preset), {
    studies: 'oi:33023,vpvr',
    studyPanes: 'oi:33023=price',
    paneWeights: 'price:3,oi:1',
    studyStyles: { 'oi:33023:0:0/up': '#ffffff,,' },
    hidden: 'volume,liquidations',
    removed: 'volume,liquidations',
    paneShut: 'oi',
    paneMax: 'price',
    phoneFold: 'oi',
    legendShut: true,
    pctApart: true,
    footprint: true,
    heat: true,
    line: true,
    tpo: '1d',
  });
  preset.savedAt = preset.desktops[0]!.savedAt = 20;
  chartOf(stale).studies += ',ema:50';
  stale.savedAt = stale.desktops[0]!.savedAt = 30;
  assertEquals(chartOf(merge3(stale, preset, base)), chartOf(stale));
});

/** The first layout as a browser makes it, its ids its own, arranged at `at` by its owner: 0 for never. */
const arranged = (at: number, change: (d: WorkspaceDoc) => void = () => {}): WorkspaceDoc => {
  const doc = firstWorkspace();
  doc.savedAt = doc.desktops[0]!.savedAt = at;
  change(doc);
  return stored(doc);
};
const ids = (doc: WorkspaceDoc) => doc.desktops.map((d) => d.id);

Deno.test('a new device takes the account’s layout, and never puts the first layout over it', () => {
  const account = arranged(1000, (d) => (d.timeframes = ['4h']));
  assertEquals(ids(merge3(arranged(0), account, null, false, true)), ids(account));
  // The chart moved before the server had answered: that is no reason either.
  const moved = merge3(arranged(5000, (d) => (d.timeframes = ['1m'])), account, null, false, true);
  assert(sameDoc(moved, account), 'as it is on the server, nothing left to send');
});

Deno.test('two layouts that never met are both kept, and both devices end with the same', () => {
  const [a, b] = [arranged(1000), arranged(2000)];
  const onA = merge3(a, b, null);
  assertEquals([...ids(onA)].sort(), [...ids(b), ids(a)[0]!].sort(), 'the one never arranged is not kept twice');
  assertEquals(ids(onA)[0], ids(b)[0], 'the later first');
  assertEquals(ids(merge3(b, onA, null)), ids(onA));
  assertEquals(ids(merge3(a, onA, null)), ids(onA));
  // Closed since on one of them: closed.
  const closed = stored(onA);
  assert(removeDesktop(closed, ids(a)[0]!, ids(b)[0]!, 3000));
  assertEquals(ids(merge3(a, closed, null)), ids(closed));
  assert(ids(merge(arranged(1), { ...b, desktops: Array.from({ length: MAX_DESKTOPS }, (_, i) => ({ ...b.desktops[0]!, id: `d${i}` })) })).length === MAX_DESKTOPS);
});

Deno.test('ten at most; the last one and the one on screen stay', () => {
  const { doc, active } = unpack(defaultWorkspace(), null);
  while (addDesktop(doc, freshLayout(), 1));
  assertEquals(doc.desktops.length, MAX_DESKTOPS);
  assert(!removeDesktop(doc, active, active, 2));
  const one = unpack(defaultWorkspace(), null);
  assert(!removeDesktop(one.doc, one.active, 'other', 2));
});

Deno.test('each desktop keeps its own colours, a new one starting from the one it was made on', () => {
  const { doc, active } = unpack(defaultWorkspace(), null);
  doc.theme = { up: '#0f0' };
  const second = addDesktop(doc, freshLayout(), 5)!;
  moveTo(doc, active, second);
  assertEquals(doc.theme, { up: '#0f0' }, 'copied when made');
  doc.theme = { up: '#00f' };
  const back = unpack(stored(pack(doc, second)), active);
  assertEquals(back.doc.theme, { up: '#0f0' });
  assertEquals(unpack(stored(pack(doc, second)), second).doc.theme, { up: '#00f' });
});

Deno.test('two tabs on one desktop: the layout follows, each keeps its own markets', () => {
  const base = stored(defaultWorkspace());
  const a = unpack(structuredClone(base), null);
  const b = unpack(structuredClone(base), null);
  const [chart, gone] = Object.keys(b.doc.panels);
  b.doc.panels[chart!]!.market = 'binance-perp:ETHUSDT';
  b.doc.links.green.market = 'binance-perp:ETHUSDT';
  delete b.doc.panels[gone!];
  b.doc.savedAt = b.doc.desktops[0]!.savedAt = 30;
  const seen = keepMarkets(unpack(merge(pack(a.doc, a.active), pack(b.doc, b.active)), a.active).doc, a.doc);
  assertEquals(seen.panels[gone!], undefined, 'the dropped panel goes in both');
  assertEquals(seen.panels[chart!]!.market, a.doc.panels[chart!]!.market);
  assertEquals(seen.links.green.market, a.doc.links.green.market);
});

Deno.test('a desktop whose stored entry holds no layout never opens as the first one under its name', () => {
  const base = stored(defaultWorkspace());
  const board = addDesktop(base, freshLayout(), 10)!;
  const broken = structuredClone(base);
  const entry = broken.desktops.find((d) => d.id === board)!;
  delete entry.root;
  delete entry.panels;
  delete entry.theme;
  const opened = unpack(broken, board);
  assertEquals(opened.active, broken.desktops[0]!.id, 'the first desktop opens, under its own name');
});

Deno.test('a desktop neither copy holds a layout of is left out of the merge, not given the first one’s', () => {
  const base = stored(defaultWorkspace());
  const board = addDesktop(base, freshLayout(), 10)!;
  const bare = (doc: WorkspaceDoc) => {
    const copy = structuredClone(doc);
    const entry = copy.desktops.find((d) => d.id === board)!;
    delete entry.root;
    delete entry.panels;
    delete entry.theme;
    return copy;
  };
  for (const m of [merge(bare(base), bare(base)), merge3(bare(base), bare(base), base)]) {
    assertEquals(m.desktops.map((d) => d.id), base.desktops.map((d) => d.id).filter((id) => id !== board), 'only those with a layout');
  }
});

Deno.test('a newer copy of a desktop holding no layout does not lose the older copy that holds one', () => {
  const base = stored(defaultWorkspace());
  const board = addDesktop(base, freshLayout(), 10)!;
  const good = structuredClone(base);
  const broken = structuredClone(base);
  const entry = broken.desktops.find((d) => d.id === board)!;
  delete entry.root;
  delete entry.panels;
  delete entry.theme;
  entry.savedAt += 1000;
  broken.savedAt = broken.desktopsAt = base.savedAt + 1000;
  const layout = good.desktops.find((d) => d.id === board)!.root;
  for (const m of [merge(good, broken), merge(broken, good), merge3(broken, good, null), merge3(good, broken, base)]) {
    assertEquals(m.desktops.find((d) => d.id === board)?.root, layout, 'the copy with a layout stands');
  }
});
