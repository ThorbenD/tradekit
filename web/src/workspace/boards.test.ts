/// <reference lib="deno.ns" />
import { assert, assertEquals } from 'jsr:@std/assert@1';
import { addDesktop, freshLayout } from './desktop-edits.ts';
import { unpack } from './desktops.ts';
import { defaultWorkspace, MAX_DESKTOPS, validate, type ChartPanelState, type LayoutNode, type WorkspaceDoc } from './model.ts';
import { BOARD_LINK, BOARDS, MOST_STUDIES, openBoard, VELO8_OI, veloLeftOut, veloPaneWeights, veloView } from './boards.ts';

const board = (id: string) => BOARDS.find((b) => b.id === id)!;
const placed = (node: LayoutNode): string[] => (node.kind === 'tabs' ? node.panels : node.children.flatMap(placed));
const fresh = (): WorkspaceDoc => unpack(defaultWorkspace(), null).doc;
/** The board's charts in the order the layout shows them. */
const chartsOf = (id: string): ChartPanelState[] => {
  const { root, panels } = board(id).build();
  return placed(root).map((p) => panels[p]!).filter((p): p is ChartPanelState => p.type === 'chart');
};
const studies = (c: ChartPanelState) => c.studies.split(',');
const hidden = (c: ChartPanelState) => c.hidden.split(',');

Deno.test('opening a board adds a desktop named after it and leaves the others as they were', () => {
  const doc = fresh();
  const before = structuredClone(doc);
  const got = openBoard(doc, board('swing-btc'));
  assert(got !== 'full');
  assertEquals(doc.desktops.length, before.desktops.length + 1);
  const added = doc.desktops.find((d) => d.id === got.desktop)!;
  assertEquals(added.name, 'Swing BTC');
  assertEquals([doc.root, doc.panels, doc.sync], [before.root, before.panels, before.sync], 'the desktop on screen and the shared sync untouched');
  for (const d of before.desktops) assertEquals(doc.desktops.find((x) => x.id === d.id), d);
});

Deno.test('a board takes the board link to BTC only while no panel anywhere follows that link', () => {
  const doc = fresh();
  doc.links[BOARD_LINK] = { market: 'binance-perp:ETHUSDT', timeframe: '1h' };
  openBoard(doc, board('day-btc'));
  assertEquals(doc.links[BOARD_LINK].market, 'binance-perp:BTCUSDT', 'a link no one follows is the board’s');

  const used = fresh();
  const chart = Object.values(used.panels).find((p) => p.type === 'chart')!;
  chart.link = BOARD_LINK;
  used.links[BOARD_LINK] = { market: 'binance-perp:ETHUSDT', timeframe: '1h' };
  openBoard(used, board('day-btc'));
  assertEquals(used.links[BOARD_LINK].market, 'binance-perp:ETHUSDT', 'a chart already on it keeps its ticker');
});

Deno.test('ten desktops: a board is refused and nothing changes', () => {
  const doc = fresh();
  while (addDesktop(doc, freshLayout(), 1));
  assertEquals(doc.desktops.length, MAX_DESKTOPS);
  const before = structuredClone(doc);
  assertEquals(openBoard(doc, board('swing-btc')), 'full');
  assertEquals(doc, before);
});

Deno.test('swing board: a daily chart over its flow and positioning, a 4h chart beside it', () => {
  const [daily, four] = chartsOf('swing-btc');
  assertEquals(chartsOf('swing-btc').map((c) => c.timeframe), ['1d', '4h']);
  assert(chartsOf('swing-btc').every((c) => c.link === BOARD_LINK), 'one ticker for the board');
  for (const s of [`oi:${VELO8_OI}`, 'fx-tradoor.velofunding:1:1:1:1:1:1:1:1:1:1', 'fx-tradoor.wavetrendmtf', 'vpvr:800:70:24', 'vwaplevels:6', 'liqmap:5', 'ema:200', 'fx-tradoor.htflevels:0:1:0:1:1', 'fx-tradoor.marketstate:1:1:0:200:10:3:20:2:1.5:20:120:1:10:0.05:3:30']) assert(studies(daily!).includes(s), `daily holds ${s}`);
  for (const s of ['ema:200', 'supertrend:10:3', 'fx-tradoor.velopremium', 'fx-tradoor.veloliquidations', 'fx-tradoor.wavetrendmtf', 'rsi:14', 'macd:12:26:9']) assert(studies(four!).includes(s), `4h holds ${s}`);
  assert(hidden(four!).includes('macd:12:26:9'), 'MACD there, hidden');
  assertEquals([daily!.legendShut, four!.legendShut], [false, true]);
});

Deno.test('day board: a 15m chart kept readable, a 5m footprint and a 1h chart for context', () => {
  const charts = chartsOf('day-btc');
  assertEquals(charts.map((c) => c.timeframe), ['15m', '5m', '1h']);
  const [main, footprint, hour] = charts as [ChartPanelState, ChartPanelState, ChartPanelState];
  // One element a question: value (SVP whole day, levels and naked POCs), fair price (session VWAP, no bands), the day's levels, liquidity (liq map).
  assertEquals(studies(main).filter((s) => ['sessions'].includes(s)), [], 'no session boxes');
  assert(main.heat !== true && main.legendShut === true, 'heatmap off, legend folded');
  for (const s of ['fx-tradoor.marketstate:0:1', 'fx-tradoor.htflevels:1:0:1:0:0', 'svp:0:10:800:70:30:0:0:1:0:1:0:1:1', 'vwap:0:0', 'liqmap:1', `oi:${VELO8_OI}`, 'fx-tradoor.velofunding', 'fx-tradoor.velopremium', 'fx-tradoor.veloliquidations', 'fx-tradoor.wavetrendmtf']) assert(studies(main).includes(s), `15m holds ${s}`);
  assertEquals([footprint.footprint, footprint.footprintProfile, footprint.footprintValueArea], [true, true, true]);
  assert(studies(hour).includes('supertrend:10:3') && studies(hour).includes('ema:200'), '1h: SuperTrend and the 200 EMA');
});

Deno.test('every board reads back whole, every panel placed', () => {
  for (const b of BOARDS) {
    const doc = fresh();
    const id = openBoard(doc, b);
    assert(id !== 'full');
    const back = validate(JSON.parse(JSON.stringify(doc)))!;
    const desk = back.desktops.find((d) => d.id === id.desktop)!;
    assertEquals(desk.panels![id.main]!.type, 'chart', `${b.id}: its main chart named`);
    assert(desk.root && desk.panels, `${b.id} kept its layout`);
    assertEquals(placed(desk.root).sort(), Object.keys(desk.panels).sort(), `${b.id}: every panel placed`);
    for (const p of Object.values(desk.panels)) if (p.type === 'chart') assert(p.studies.split(',').length <= 12, `${b.id}: within a chart's twelve studies`);
  }
});

Deno.test('velo view adds the five panes once, in order, and the visible-range profile', () => {
  const kinds = (s: string) => s.split(',').filter(Boolean).map((t) => t.split(':')[0]);
  assertEquals(veloView('rsi:14'), `rsi:14,fx-tradoor.velovolume:1:1:1:1:1:1:1:1:1:1:1:1:0:1,oi:${VELO8_OI}:0:0,fx-tradoor.velofunding,fx-tradoor.velopremium,fx-tradoor.veloliquidations,vpvr:800:70:20:0:0:0:0`);
  assertEquals(veloView('fx-tradoor.velovolume:0:1').split(',')[0], 'fx-tradoor.velovolume:0:1:1:1:1:1:1:1:1:1:1:1:0:1', 'switches to signed delta while keeping venue choices');
  assertEquals(kinds(veloView('oi:255,vpvr:800:70:24,fx-tradoor.velofunding:1:1')), ['oi', 'vpvr', 'fx-tradoor.velofunding', 'fx-tradoor.velovolume', 'fx-tradoor.velopremium', 'fx-tradoor.veloliquidations'], 'none twice: those there stay as they are');
  assertEquals(veloView(Array.from({ length: 10 }, (_, i) => `ema:${i + 2}`).join(',')).split(',').length, 12, 'never past a chart’s twelve');
  assertEquals(MOST_STUDIES, 12);
});

Deno.test('Velo view puts OI between Volume and Funding without reassigning existing script slots', () => {
  const studies = veloView('fx-tradoor.velofunding,fx-reader,fx-tradoor.velovolume,fx-tradoor.velopremium,fx-tradoor.veloliquidations');
  const formulas = studies.split(',').filter((id) => id.startsWith('fx-'));
  assertEquals(
    veloPaneWeights(studies, formulas, 'price:3,fx0:1,fx1:2,fx2:1,fx3:1,fx4:1'),
    'price:3.13,fx2:1.09,oi:1,fx0:0.63,fx3:0.47,fx4:1.16,fx1:2',
  );
});

Deno.test('scripts on price come after the pane scripts, so the panes keep the names the weights and phone folds use', () => {
  const onPrice = ['fx-tradoor.htflevels', 'fx-tradoor.marketstate'];
  for (const b of BOARDS) {
    for (const c of chartsOf(b.id)) {
      const scripts = studies(c).filter((s) => s.startsWith('fx-'));
      const firstOnPrice = scripts.findIndex((s) => onPrice.includes(s.split(':')[0]!));
      if (firstOnPrice >= 0) assert(scripts.slice(firstOnPrice).every((s) => onPrice.includes(s.split(':')[0]!)), `${b.id} ${c.timeframe}: ${scripts.join(',')}`);
    }
  }
});

Deno.test('a board already open is switched to, not opened again; a second copy is the desktop menu’s Duplicate', () => {
  const doc = unpack(defaultWorkspace(), null).doc;
  const day = BOARDS.find((b) => b.id === 'day-btc')!;
  const first = openBoard(doc, day);
  assert(first !== 'full');
  const count = doc.desktops.length;
  const again = openBoard(doc, day);
  assert(again !== 'full');
  assertEquals(again.desktop, first.desktop, 'the same desktop');
  assertEquals(doc.desktops.length, count, 'none added');
  // Another board still opens a desktop of its own.
  const swing = openBoard(doc, BOARDS.find((b) => b.id === 'swing-btc')!);
  assert(swing !== 'full' && swing.desktop !== first.desktop);
  assertEquals(doc.desktops.length, count + 1);
});

Deno.test('Velo view says a chart is full only when one of its panes was left out', () => {
  const six = Array.from({ length: 6 }, (_, i) => `ema:${i + 2}`).join(',');
  assertEquals(veloView(six).split(',').length, MOST_STUDIES, 'six and Velo’s six: exactly twelve');
  assertEquals(veloLeftOut(six), false, 'all of them in: nothing to say');
  assertEquals(veloLeftOut(Array.from({ length: 10 }, (_, i) => `ema:${i + 2}`).join(',')), true);
});

Deno.test('on a phone a board’s main chart leaves CVD and open interest open and folds every other pane', () => {
  for (const b of BOARDS) {
    const main = chartsOf(b.id)[0]!;
    // Pane groups as the chart names them: fx0, fx1… by the scripts' place, those on price counted too.
    const scripts = studies(main).filter((s) => s.startsWith('fx-'));
    const group = new Map(scripts.map((s, i) => [s.split(':')[0]!, `fx${i}`]));
    const folded = new Set(main.phoneFold!.split(','));
    assert(!folded.has(group.get('fx-tradoor.cvdsplit')!) && !folded.has('oi'), `${b.id}: CVD and OI open`);
    const panes = scripts.filter((s) => !['fx-tradoor.htflevels', 'fx-tradoor.marketstate', 'fx-tradoor.cvdsplit'].includes(s.split(':')[0]!));
    for (const s of panes) assert(folded.has(group.get(s.split(':')[0]!)!), `${b.id}: ${s} folded`);
  }
  const day = chartsOf('day-btc')[0]!;
  assert(studies(day).includes('fx-tradoor.cvdsplit:1:1:1:1:1:1:1:1:1:1'), 'the Day board’s CVD from each UTC day');
  assert(studies(chartsOf('swing-btc')[0]!).includes('fx-tradoor.cvdsplit'), 'the Swing board’s from each week');
});

Deno.test('only Swing has DVOL and basis, folded by default on a phone', () => {
  const [daily, four] = chartsOf('swing-btc');
  assert(studies(daily!).includes('fx-tradoor.volbasis'));
  assert(![four!, ...chartsOf('day-btc')].some((chart) => studies(chart).includes('fx-tradoor.volbasis')));
  const at = studies(daily!).filter((s) => s.startsWith('fx-')).indexOf('fx-tradoor.volbasis');
  assert(daily!.phoneFold!.split(',').includes(`fx${at}`));
  assert(daily!.paneWeights!.split(',').includes(`fx${at}:0.8`));
});
