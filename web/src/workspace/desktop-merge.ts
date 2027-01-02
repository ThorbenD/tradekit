// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { MAX_DESKTOPS } from './model';
import type { ChartPanelState, Desktop, LinkColor, Panel, readPanel, WorkspaceDoc } from './model';
import { chartLayout } from './chart-layout';
import { hasLayout, layoutOf, type DesktopLayout } from './desktops';

/** Omit a desktop without a layout in either copy. */
const kept = (desktop: Desktop, index: number) => index === 0 || hasLayout(desktop);

/**
 * Two stored copies as one: the shared settings and the list of desktops from
 * whichever changed them last, and each desktop's layout and colours from
 * whichever changed that desktop last.
 */
export function merge(a: WorkspaceDoc, b: WorkspaceDoc): WorkspaceDoc {
  const newer = a.savedAt >= b.savedAt ? a : b;
  const tie = a.desktopsAt === b.desktopsAt;
  const at = (d: WorkspaceDoc): number => (tie ? Math.max(...d.desktops.map((x) => x.savedAt)) : d.desktopsAt);
  const [list, other] = at(a) >= at(b) ? [a.desktops, b.desktops] : [b.desktops, a.desktops];
  const desktops = list.map((d) => {
    const o = other.find((x) => x.id === d.id);
    // The other copy's where it is newer, or where it alone holds a layout.
    return o && hasLayout(o) && (o.savedAt > d.savedAt || !hasLayout(d)) ? { ...d, savedAt: Math.max(o.savedAt, d.savedAt), ...layoutOf(o) } : d;
  }).filter(kept);
  if (tie) desktops.push(...other.filter((d) => d.savedAt > 0 && hasLayout(d) && !list.some((x) => x.id === d.id)).slice(0, MAX_DESKTOPS - desktops.length));
  return { ...newer, savedAt: Math.max(a.savedAt, b.savedAt), desktopsAt: Math.max(a.desktopsAt, b.desktopsAt), desktops, ...layoutOf(desktops[0] as DesktopLayout) };
}

/** JSON with every object's keys in order: the server hands a copy back with its keys sorted. */
const stable = (v: unknown): string =>
  JSON.stringify(v, (_k, x: unknown) => (x && typeof x === 'object' && !Array.isArray(x) ? Object.fromEntries(Object.entries(x).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) : x));

/** Whether two copies, or two parts of them, hold the same. */
export const sameDoc = (a: unknown, b: unknown): boolean => stable(a) === stable(b);

/** One part of two copies, against the copy both began from: the side that changed it, or the newer when both did. */
function preferOurs(ours: unknown, theirs: unknown, base: unknown, oursNewer: boolean, known = true): boolean {
  if (known) {
    if (sameDoc(ours, base)) return false;
    if (sameDoc(theirs, base)) return true;
  }
  return oursNewer;
}

function pick<T>(ours: T, theirs: T, base: T | undefined, oursNewer: boolean): T {
  if (base === undefined && (ours === undefined || theirs === undefined)) return ours ?? theirs;
  return preferOurs(ours, theirs, base, oursNewer, base !== undefined) ? ours : theirs;
}

type Parts = Record<string, unknown>;
type Choose = (ours: unknown, theirs: unknown, base: unknown, oursNewer: boolean) => unknown;

/** Two copies of a list of presets, each picked by its name: one saved here stands beside one saved there. In the server's order, so that both end with the same. */
const presetLists: Choose = (ours, theirs, base, newer) => {
  if (sameDoc(ours, base)) return theirs;
  if (sameDoc(theirs, base)) return ours;
  const list = (l: unknown): { name: string }[] => (Array.isArray(l) ? l.filter(Boolean) : []);
  const [o, t, b] = [list(ours), list(theirs), list(base)];
  return [...new Set([...t, ...o].map((p) => p.name))]
    .map((n) => {
      const named = (l: { name: string }[]): unknown => l.find((p) => p.name === n);
      return pick(named(o), named(t), named(b), newer);
    })
    .filter(Boolean);
};

/** Two copies of `studyDefaults`, indicator by indicator, and the presets in it (lib/presets) list by list. */
function defaults(ours: unknown, theirs: unknown, base: unknown, newer: boolean, each?: Choose): Parts {
  const [o, t, b] = [ours, theirs, base].map((x) => x ?? {}) as [Parts, Parts, Parts];
  const out: Parts = {};
  for (const k of new Set([...Object.keys(t), ...Object.keys(o)])) {
    const v = (each ?? (k === '~presets' ? (x, y, z, n) => defaults(x, y, z, n, presetLists) : pick))(o[k], t[k], b[k], newer);
    if (v !== undefined) out[k] = v;
  }
  return out;
}

const OWN_KEYS = new Set(['root', 'panels', 'theme', 'desktops', 'savedAt', 'desktopsAt', 'studyDefaults']);

type ReadPanel = typeof readPanel;

function mergePanel(ours: Panel, theirs: Panel, base: Panel | undefined, newer: boolean, read: ReadPanel): Panel {
  if (base?.type !== 'chart' || ours.type !== 'chart' || theirs.type !== 'chart') return pick(ours, theirs, base, newer);
  // Read every input the same way so defaults added on load do not count as edits.
  const o = read(ours.id, ours) as ChartPanelState;
  const t = read(theirs.id, theirs) as ChartPanelState;
  const b = read(base.id, base) as ChartPanelState;
  const layout = chartLayout(preferOurs(chartLayout(o), chartLayout(t), chartLayout(b), newer) ? ours : theirs);
  const keys = new Set([...Object.keys(ours), ...Object.keys(theirs)] as (keyof ChartPanelState)[]);
  for (const key of keys) {
    if (!(key in layout)) Object.assign(layout, { [key]: preferOurs(o[key], t[key], b[key], newer) ? ours[key] : theirs[key] });
  }
  return layout as Panel;
}

/**
 * Two copies as one, against `base`, the last copy this page and the server
 * agreed on: of each shared setting, the list of desktops, and each desktop's
 * layout, colours and every panel, the side that changed it, or the newer
 * copy when both did. So a symbol one PC adds to a watchlist survives another
 * PC switching a chart's market on the same desktop. With no base, `merge`.
 */
export function merge3(ours: WorkspaceDoc, theirs: WorkspaceDoc, base: WorkspaceDoc | null, read: ReadPanel, agreed = false, fresh = false): WorkspaceDoc {
  const newer = ours.savedAt >= theirs.savedAt;
  const studyDefaults = defaults(ours.studyDefaults, theirs.studyDefaults, (base ?? (agreed ? ours : null))?.studyDefaults, newer);
  if (!base) return { ...(fresh ? theirs : merge(ours, theirs)), studyDefaults };
  const out: Record<string, unknown> = { ...(newer ? ours : theirs) };
  const [o, t, b] = [ours, theirs, base] as unknown as Record<string, unknown>[];
  for (const key of new Set([...Object.keys(o!), ...Object.keys(t!)])) {
    if (!OWN_KEYS.has(key)) out[key] = pick(o![key], t![key], b![key], newer);
  }
  const listOf = (d: WorkspaceDoc) => d.desktops.map((x) => ({ id: x.id, name: x.name }));
  const lo = listOf(ours);
  const useOurs = pick(lo, listOf(theirs), listOf(base), ours.desktopsAt >= theirs.desktopsAt) === lo;
  const desktops = (useOurs ? ours : theirs).desktops.map((d) => {
    const od = ours.desktops.find((x) => x.id === d.id);
    const td = theirs.desktops.find((x) => x.id === d.id);
    if (!od || !hasLayout(od)) return td && hasLayout(td) ? { ...td, name: d.name } : d;
    if (!td || !hasLayout(td)) return { ...od, name: d.name };
    const bd = base.desktops.find((x) => x.id === d.id);
    const bb = bd && hasLayout(bd) ? bd : undefined;
    const dNewer = od.savedAt >= td.savedAt;
    const root = pick(od.root, td.root, bb?.root, dNewer);
    // The panels the chosen layout holds, each from the side that changed it.
    const from = root === od.root ? od : td;
    const panels = Object.fromEntries(
      Object.keys(from.panels).map((id) => [id, mergePanel(od.panels[id] ?? td.panels[id]!, td.panels[id] ?? od.panels[id]!, bb?.panels[id], dNewer, read)]),
    );
    return { id: d.id, name: d.name, savedAt: Math.max(od.savedAt, td.savedAt), root, panels, theme: pick(od.theme, td.theme, bb?.theme, dNewer) };
  }).filter(kept);
  return { ...(out as unknown as WorkspaceDoc), studyDefaults, savedAt: Math.max(ours.savedAt, theirs.savedAt), desktopsAt: Math.max(ours.desktopsAt, theirs.desktopsAt), desktops, ...layoutOf(desktops[0] as DesktopLayout) };
}

/**
 * Another tab's copy opened here with this tab's markets and timeframes kept,
 * so two tabs can watch two markets while the layout and settings still follow.
 */
export function keepMarkets(next: WorkspaceDoc, ours: WorkspaceDoc): WorkspaceDoc {
  const panels = { ...next.panels };
  for (const [id, p] of Object.entries(panels)) {
    const mine = ours.panels[id];
    if (mine) panels[id] = { ...p, market: mine.market, timeframe: mine.timeframe };
  }
  const links = { ...next.links };
  for (const c of Object.keys(links) as LinkColor[]) if (ours.links[c]) links[c] = { ...links[c], market: ours.links[c].market, timeframe: ours.links[c].timeframe };
  return { ...next, panels, links };
}

/** Whether `a` holds anything `b` has not: so a merged copy still needs saving. */
export function aheadOf(a: WorkspaceDoc, b: WorkspaceDoc): boolean {
  if (a.savedAt > b.savedAt || a.desktopsAt > b.desktopsAt) return true;
  return a.desktops.some((d) => d.savedAt > (b.desktops.find((x) => x.id === d.id)?.savedAt ?? -1));
}
