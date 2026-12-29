/**
 * Boards: a fixed set of charts and indicators for reading the state of a
 * market, each opened as a desktop of its own from the Layouts menu, so the
 * desktop in use stays as it is. Swing BTC reads the day and four hours;
 * Day BTC fifteen minutes beside a five-minute footprint and the hour.
 *
 * Every chart of a board follows one link (`BOARD_LINK`): a ticker picked on
 * one is the board's, while each keeps its timeframe. Links and the sync
 * switches belong to the whole workspace, so a board only takes its link to
 * BTC while nothing else follows it, and never changes the sync.
 *
 */
import { DEFAULT_MARKET } from '../lib/markets';
import { addDesktop } from './desktop-edits';
import { bareChart, uid, type ChartPanelState, type LayoutNode, type LinkColor, type Panel, type WorkspaceDoc } from './model';

export interface Board {
  id: string;
  name: string;
  /** What it is, for the menu. */
  note: string;
  build(): { root: LayoutNode; panels: Record<string, Panel> };
  /** On a phone, its main chart (the first) folds these panes; the wide screen keeps them open (phone-fold.ts). */
  phone: { fold: string };
}

/** The link a board's charts follow: the one the layouts leave free. */
export const BOARD_LINK: LinkColor = 'yellow';
/** Velo's eight derivative venues, chosen explicitly (bit 15) so no saved default widens them. */
export const VELO8_OI = (1 << 15) | 255;

const OI = `oi:${VELO8_OI}`;
/** Velo funding: its eight venues, then Scaled Per and View (8 hours and Average); left out, 1 hour and Close. */
const FUNDING_8H_AVG = 'fx-tradoor.velofunding:1:1:1:1:1:1:1:1:1:1';
const FUNDING = 'fx-tradoor.velofunding';
const PREMIUM = 'fx-tradoor.velopremium';
const LIQUIDATIONS = 'fx-tradoor.veloliquidations';
/** Spot and perpetual CVD: the Swing board's from each Monday, the Day board's from each UTC day (its tenth setting, Session). */
const CVD_SWING = 'fx-tradoor.cvdsplit';
const CVD_DAY = 'fx-tradoor.cvdsplit:1:1:1:1:1:1:1:1:1:1';
const WAVETREND = 'fx-tradoor.wavetrendmtf';
const SUPERTREND = 'supertrend:10:3';
const MACD = 'macd:12:26:9';
/** The day's profile, unshaded, with yesterday's levels and naked POCs; where price stands is Market State's Zone. */
const SVP_DAY = 'svp:0:10:800:70:30:0:0:1:0:1:0:1:1';
/** HTF Levels, ticked in order: previous day H/L, previous week H/L, daily, weekly and monthly open. The Day board keeps the day's; the week's are the Swing board's. */
const HTF_SWING = 'fx-tradoor.htflevels:0:1:0:1:1';
const HTF_DAY = 'fx-tradoor.htflevels:1:0:1:0:0';
/** Market State, two lines of two words (fits a phone); the Day board's defaults; the Swing board's daily chart with its own trend, a 3 day window and 30 days of funding. */
const STATE_DAY = 'fx-tradoor.marketstate:0:1';
const STATE_SWING = 'fx-tradoor.marketstate:1:1:0:200:10:3:20:2:1.5:20:120:1:10:0.05:3:30';
/** The trend filter: the 200 EMA of the chart's own timeframe. */
const EMA200 = 'ema:200';
/** Week and month (bits 2 and 4) with last of each: the day, quarter and year crowd a daily chart's scale. */
const VWAP_LEVELS = 'vwaplevels:6';

/** Folded on a phone (pane groups: scripts are fx0, fx1… in the order they stand, those on price counted too, so these come last). Open: CVD (fx0) and open interest; the rest folded. */
const SWING_PHONE = 'fx1,fx2,fx3';
const DAY_PHONE = 'fx1,fx2,fx3,fx4';

const split = (dir: 'row' | 'column', sizes: number[], children: LayoutNode[]): LayoutNode => ({ kind: 'split', id: uid('split'), dir, sizes, children });
const cell = (p: Panel): LayoutNode => ({ kind: 'tabs', id: uid('tabs'), panels: [p.id], active: p.id });
const byId = (...panels: Panel[]): Record<string, Panel> => Object.fromEntries(panels.map((p) => [p.id, p]));

/** A chart of a board: on its link, at its timeframe, the ribbon and liquidation bubbles off. */
function chart(timeframe: string, studies: string[], more: Partial<ChartPanelState> = {}): ChartPanelState {
  return { ...bareChart({ link: BOARD_LINK, market: DEFAULT_MARKET, timeframe }), studies: studies.join(','), hidden: 'ribbon,liquidations', legendShut: true, ...more };
}

export const BOARDS: readonly Board[] = [
  {
    id: 'swing-btc',
    name: 'Swing BTC',
    note: 'The day over open interest, funding and WaveTrend, with its levels and liquidation zones; four hours beside it with premium, liquidations and RSI',
    build: () => {
      const daily = chart('1d', [EMA200, VWAP_LEVELS, 'vpvr:800:70:24', 'liqmap:5', OI, CVD_SWING, FUNDING_8H_AVG, 'fx-tradoor.volbasis', WAVETREND, HTF_SWING, STATE_SWING], { legendShut: false, phoneFold: SWING_PHONE, paneWeights: 'price:4,oi:1,fx0:1.1,fx1:0.8,fx2:0.8,fx3:1' });
      const four = chart('4h', [EMA200, SUPERTREND, PREMIUM, LIQUIDATIONS, WAVETREND, 'rsi:14', MACD], { hidden: `ribbon,liquidations,${MACD}`, paneWeights: 'price:3,fx0:0.8,fx1:0.8,fx2:1,pct:0.7,macd:0.7' });
      return { root: split('row', [0.62, 0.38], [cell(daily), cell(four)]), panels: byId(daily, four) };
    },
    // Open: CVD and open interest; funding, DVOL and basis, and WaveTrend folded.
    phone: { fold: SWING_PHONE },
  },
  {
    id: 'day-btc',
    name: 'Day BTC',
    note: 'Fifteen minutes on the order book heatmap, sessions and their profiles, over open interest, funding, premium, liquidations and WaveTrend; a five-minute footprint and the hour beside it',
    build: () => {
      const main = chart('15m', [SVP_DAY, 'vwap:0:0', 'liqmap:1', OI, CVD_DAY, FUNDING, PREMIUM, LIQUIDATIONS, WAVETREND, HTF_DAY, STATE_DAY], { phoneFold: DAY_PHONE, paneWeights: 'price:5,oi:1,fx0:1.1,fx1:0.7,fx2:0.7,fx3:0.8,fx4:1' });
      const footprint = chart('5m', [], { footprint: true, footprintProfile: true, footprintValueArea: true });
      const hour = chart('1h', [EMA200, SUPERTREND, WAVETREND], { paneWeights: 'price:3,fx0:1' });
      return { root: split('row', [0.58, 0.42], [cell(main), split('column', [0.6, 0.4], [cell(footprint), cell(hour)])]), panels: byId(main, footprint, hour) };
    },
    // Open: CVD and open interest; funding, premium, liquidations and WaveTrend folded.
    phone: { fold: DAY_PHONE },
  },
];

/** Whether any panel on any desktop follows `link`. */
function followed(doc: WorkspaceDoc, link: LinkColor): boolean {
  const panels = [doc.panels, ...doc.desktops.map((d) => d.panels ?? {})];
  return panels.some((ps) => Object.values(ps).some((p) => p.link === link));
}

const placed = (node: LayoutNode): string[] => (node.kind === 'tabs' ? node.panels : node.children.flatMap(placed));

/**
 * `board` as a new desktop at the end of the list, named after it: the
 * desktop's id to switch to and its main chart's, or 'full' at ten desktops
 * with nothing changed. The desktop on screen and the shared sync stay as
 * they are.
 */
export function openBoard(doc: WorkspaceDoc, board: Board, now = Date.now()): { desktop: string; main: string } | 'full' {
  // Open already: its desktop is switched to, so one board is one desktop; a second copy is Duplicate's.
  // Known by its name, so one renamed is the reader's own and the board opens anew.
  const open = doc.desktops.find((d) => d.name === board.name);
  // Its main chart is the new board's alone to name: one open already is only switched to.
  if (open) return { desktop: open.id, main: '' };
  const layout = board.build();
  const main = placed(layout.root).find((p) => layout.panels[p]?.type === 'chart')!;
  const free = !followed(doc, BOARD_LINK);
  const id = addDesktop(doc, layout, now);
  if (id === null) return 'full';
  doc.desktops.find((d) => d.id === id)!.name = board.name;
  if (free) doc.links[BOARD_LINK] = { market: DEFAULT_MARKET, timeframe: layout.panels[main]!.timeframe };
  return { desktop: id, main };
}

/** Velo's panes under the candles, and the visible-range profile beside them: the order velo.xyz shows them in. */
const VELO_VOLUME = 'fx-tradoor.velovolume';
const VELO_VIEW = [`${VELO_VOLUME}:1:1:1:1:1:1:1:1:1:1:1:1:0:1`, `${OI}:0:0`, FUNDING, PREMIUM, LIQUIDATIONS, 'vpvr:800:70:20:0:0:0:0'];
const kindOf = (id: string) => id.split(':')[0]!;
/** The most studies a chart holds: the indicator picker's limit too. */
export const MOST_STUDIES = 12;

/** A chart's studies with Velo's view added: keep the study slots and venue selections, and show signed delta. */
export function veloView(studies: string): string {
  const out = studies.split(',').filter(Boolean).map((id) => {
    if (kindOf(id) !== VELO_VOLUME) return id;
    const saved = id.split(':');
    // The final input is View; the preceding inputs are venue switches and the gross-volume unit.
    return VELO_VIEW[0]!.split(':').map((value, i, parts) => i === parts.length - 1 ? value : saved[i] ?? value).join(':');
  });
  const kinds = new Set(out.map(kindOf));
  for (const t of VELO_VIEW) {
    if (out.length >= MOST_STUDIES) break;
    if (!kinds.has(kindOf(t))) out.push(t);
  }
  return out.join(',');
}

/** Whether Velo's view had no room for one of its panes on a chart of `studies`. */
export const veloLeftOut = (studies: string): boolean => {
  const kinds = new Set(veloView(studies).split(',').map(kindOf));
  return VELO_VIEW.some((t) => !kinds.has(kindOf(t)));
};

/** Match the reference pane proportions. Formula groups are keyed by their worker slot, even when moved. */
export function veloPaneWeights(studies: string, formulas: readonly string[], saved: string): string {
  const groups = new Map<string, number>([['price', 3.13]]);
  const wanted = [1.09, 1, 0.63, 0.47, 1.16];
  for (const [i, id] of VELO_VIEW.slice(0, -1).entries()) {
    const kind = kindOf(id);
    const slot = formulas.findIndex((f) => kindOf(f) === kind);
    if (slot >= 0) groups.set(`fx${slot % 8}`, wanted[i]!);
    else if (kind === 'oi' && studies.split(',').some((s) => kindOf(s) === kind)) groups.set(kind, wanted[i]!);
  }
  const other = saved.split(',').filter((p) => p && !groups.has(kindOf(p)));
  return [...Array.from(groups, ([group, weight]) => `${group}:${weight}`), ...other].join(',');
}

