// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * How a chart's studies and layers draw, where the reader changed it. By
 * `owner/plot` — a study's id or a layer's, and one of its plots — either
 * `colour,width,off,pattern` or a number the owner takes. A value back at its default
 * is forgotten, so a chart left alone stores nothing. The engine reads the same
 * spelling (`Styles::parse` in tradoor-render).
 */
export type StudyStyles = Record<string, string>;

export interface PlotStyle {
  /** `#rrggbb` or `#rrggbbaa`; empty is the study's own. */
  color: string;
  /** Empty is the study's own. */
  width: string;
  off: boolean;
  /** `0` solid, `1` dashed, `2` dotted, `3` steps, `5` with the ground under it shaded; empty is the study's own. */
  pattern: string;
  /** Its value left out of the legend, the line drawn all the same. The engine does not read it. */
  unlisted?: boolean;
  /** The scale it is on: `0` the pane's own side, `1` the other side, `2` none; empty is the study's own. */
  scale?: string;
}

export const splitList = (s: string): string[] =>
  s
    .split(',')
    .map((x) => x.trim())
    .filter(Boolean);

const at = (owner: string, plot: string): string => `${owner}/${plot}`;
const ownerOf = (key: string): string => key.slice(0, key.indexOf('/'));

export function plotStyle(styles: StudyStyles | undefined, owner: string, plot: string): PlotStyle {
  const [color = '', width = '', off = '', pattern = '', unlisted = '', scale = ''] = (styles?.[at(owner, plot)] ?? '').split(',');
  return { color, width, off: off === '1', pattern, ...(unlisted === '1' && { unlisted: true }), ...(scale && { scale }) };
}

export function withPlot(styles: StudyStyles | undefined, owner: string, plot: string, patch: Partial<PlotStyle>): StudyStyles {
  const p = { ...plotStyle(styles, owner, plot), ...patch };
  const next = { ...styles };
  // Three fields at least, as the engine tells a style from a number; the rest only up to the last one set.
  const fields = [p.color, p.width, p.off ? '1' : '', p.pattern, p.unlisted ? '1' : '', p.scale ?? ''];
  while (fields.length > 3 && !fields[fields.length - 1]) fields.pop();
  if (fields.some(Boolean)) next[at(owner, plot)] = fields.join(',');
  else delete next[at(owner, plot)];
  return next;
}

export function numberOf(styles: StudyStyles | undefined, owner: string, key: string, fallback: number): number {
  const raw = styles?.[at(owner, key)];
  return raw !== undefined && Number.isFinite(Number(raw)) ? Number(raw) : fallback;
}

export function withNumber(styles: StudyStyles | undefined, owner: string, key: string, value: number, fallback: number): StudyStyles {
  const next = { ...styles };
  if (value === fallback || Number.isNaN(value)) delete next[at(owner, key)];
  else next[at(owner, key)] = String(value);
  return next;
}

/** What it was changed to, carried to the same study with other parameters. */
export function renameOwner(styles: StudyStyles | undefined, from: string, to: string): StudyStyles {
  return Object.fromEntries(Object.entries(styles ?? {}).map(([key, value]) => [ownerOf(key) === from ? `${to}${key.slice(from.length)}` : key, value]));
}

/** Everything of one owner's forgotten: it was removed, or put back to its defaults. */
export function dropOwner(styles: StudyStyles | undefined, owner: string): StudyStyles {
  return Object.fromEntries(Object.entries(styles ?? {}).filter(([key]) => ownerOf(key) !== owner));
}

/** What the engine is sent. */
export const serializeStyles = (styles: StudyStyles | undefined): string =>
  Object.entries(styles ?? {})
    .map(([key, value]) => `${key}=${value}`)
    .join(';');

// A Frost Script's owner is `fx-<id>:<inputs…>`: a dash, and room for every input it may have, a hundred of
// them a colour or a date each.
const KEY = /^[a-z0-9.:-]{1,2400}\/[A-Za-z0-9]{1,20}$/;
// A number may be below zero, or as small as 1e-9.
const VALUE = /^[#0-9a-fA-F.,-]{0,32}$/;

/** A stored chart's styles, with what cannot be one left out. */
export function readStyles(raw: unknown): StudyStyles {
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) return {};
  return Object.fromEntries(Object.entries(raw).filter(([key, value]) => KEY.test(key) && typeof value === 'string' && VALUE.test(value)).slice(0, 300)) as StudyStyles;
}

/** A study swapped for the same one with other parameters: shown or hidden as it was, styled, and in its pane. */
export function replaceStudy(panel: { studies: string; hidden: string; studyStyles?: StudyStyles; studyPanes?: string }, from: string, to: string): { studies: string; hidden: string; studyStyles: StudyStyles; studyPanes?: string } {
  const swap = (list: string) => list.split(',').map((s) => (s === from ? to : s)).join(',');
  const panes = panel.studyPanes && panesOf(panel.studyPanes).map(([a, b]) => `${a === from ? to : a}=${b === from ? to : b}`).join(';');
  return { studies: swap(panel.studies), hidden: swap(panel.hidden), studyStyles: renameOwner(panel.studyStyles, from, to), ...(panes && { studyPanes: panes }) };
}

/**
 * Studies moved out of their own pane, `id=price` onto the candles or `id=hostId` into the pane
 * the host is in, by `;`: the spelling the engine reads (`Chart::set_study_panes`).
 */
const ID = /^[a-z0-9.:-]{1,2400}$/;
const panesOf = (raw: string | undefined): [string, string][] => (raw ?? '').split(';').map((e) => e.split('=') as [string, string]).filter(([a, b]) => valid(a, b));
const valid = (a: string | undefined, b: string | undefined): boolean => !!a && !!b && a !== b && ID.test(a) && ID.test(b);
const joined = (list: [string, string][]): string | undefined => list.map(([a, b]) => `${a}=${b}`).join(';') || undefined;

export const paneOf = (raw: string | undefined, id: string): string | undefined => panesOf(raw).find(([a]) => a === id)?.[1];

/** `id` into the pane `to` names, or back in its own with none. */
export const withStudyPane = (raw: string | undefined, id: string, to: string | undefined): string | undefined => joined([...panesOf(raw).filter(([a]) => a !== id), ...(to ? [[id, to] as [string, string]] : [])]);

/** A study removed: neither moved nor a host any longer. */
export const dropStudyPane = (raw: string | undefined, id: string): string | undefined => joined(panesOf(raw).filter(([a, b]) => a !== id && b !== id));

/** A stored chart's moves, with what cannot be one left out. */
export const readStudyPanes = (raw: unknown): string | undefined => (typeof raw === 'string' && raw.length <= 20_000 ? joined(panesOf(raw).slice(0, 64)) : undefined);

const listed = (list: string, item: string): string => [...splitList(list).filter((x) => x !== item), item].join(',');
const unlisted = (list: string, item: string): string => splitList(list).filter((x) => x !== item).join(',');

/** A built-in layer taken off a chart: hidden, so nothing draws it, with no legend row, and its settings forgotten as a removed study's are. */
export function withoutLayer(panel: { hidden: string; removed: string; studyStyles?: StudyStyles }, layer: string): { hidden: string; removed: string; studyStyles: StudyStyles } {
  return { hidden: listed(panel.hidden, layer), removed: listed(panel.removed, layer), studyStyles: dropOwner(panel.studyStyles, layer) };
}

/** What a chart keeps about its indicators: all an undo of taking them off needs. */
export interface Indicators {
  studies: string;
  hidden: string;
  removed: string;
  studyStyles: StudyStyles;
  studyPanes?: string;
}

export const indicatorsOf = (panel: Omit<Indicators, 'studyStyles'> & { studyStyles?: StudyStyles }): Indicators => ({ studies: panel.studies, hidden: panel.hidden, removed: panel.removed, studyStyles: { ...panel.studyStyles }, studyPanes: panel.studyPanes });

/**
 * The change `from` → `to` made on a chart as it is now: what it added comes in, what it
 * took goes out, and an indicator added or restyled since is left as it is.
 */
export function changeIndicators(now: Indicators, from: Indicators, to: Indicators): Indicators {
  const list = (key: 'studies' | 'hidden' | 'removed'): string => {
    const [n, f, t] = [splitList(now[key]), splitList(from[key]), splitList(to[key])];
    return [...t.filter((x) => n.includes(x) || !f.includes(x)), ...n.filter((x) => !t.includes(x) && !f.includes(x))].join(',');
  };
  const styles = { ...now.studyStyles };
  for (const key of Object.keys(from.studyStyles)) if (!(key in to.studyStyles)) delete styles[key];
  for (const [key, value] of Object.entries(to.studyStyles)) if (!(key in from.studyStyles)) styles[key] ??= value;
  const studies = list('studies');
  const result: Indicators = { studies, hidden: list('hidden'), removed: list('removed'), studyStyles: styles };
  if (now.studyPanes || from.studyPanes || to.studyPanes) {
    // Restore moved indicators and their guests, keeping later moves and removals.
    const live = new Set(splitList(studies));
    const moves = new Map(panesOf(now.studyPanes));
    for (const [id, host] of panesOf(to.studyPanes)) {
      if (!moves.has(id) && !paneOf(from.studyPanes, id)) moves.set(id, host);
    }
    result.studyPanes = joined([...moves].filter(([id, host]) => live.has(id) && (host === 'price' || live.has(host))));
  }
  return result;
}

/** A built-in layer back on a chart, and drawn. */
export function withLayer(panel: { hidden: string; removed: string }, layer: string): { hidden: string; removed: string } {
  return { hidden: unlisted(panel.hidden, layer), removed: unlisted(panel.removed, layer) };
}
