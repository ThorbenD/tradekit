// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * What may stand on a shared picture, and what does: one figure large, any of the
 * others small under it, and the parts beside them. Money is left off until it is picked.
 */
import { readJson, writePref } from '../lib/prefs';
import { hasStop, isClosed, marginOf, pnl, rMultiple, type Stats, type Trade } from './model';

/** The figures one of which is the large one: a trade's return on its margin or a stretch's share won, what it is in R, and in money. */
export type Figure = 'pct' | 'won' | 'r' | 'money';
/** What else may be on it. */
export type Part = 'chart' | 'prices' | 'setup' | 'counts';
export interface Choice {
  big: Figure;
  show: (Figure | Part)[];
}
export type Kind = 'trade' | 'run';
/** As it stands before anything is picked. */
export const FIRST: Record<Kind, Choice> = {
  trade: { big: 'pct', show: ['r', 'chart', 'prices', 'setup'] },
  run: { big: 'won', show: ['r', 'chart', 'counts'] },
};
export const FIGURES: Record<Kind, readonly Figure[]> = { trade: ['pct', 'r', 'money'], run: ['won', 'r', 'money'] };
export const PARTS: Record<Kind, readonly Part[]> = { trade: ['chart', 'prices', 'setup'], run: ['chart', 'counts'] };

const KEY = 'journal-share';
/** The choice last left in this browser, whatever is not one of its words left out. */
export function keptChoice(kind: Kind): Choice {
  const kept = (readJson(KEY) as Partial<Record<Kind, Partial<Choice>>> | null)?.[kind];
  const [figures, parts]: [readonly string[], readonly string[]] = [FIGURES[kind], PARTS[kind]];
  if (!kept || !figures.includes(String(kept.big)) || !Array.isArray(kept.show)) return FIRST[kind];
  return { big: kept.big!, show: kept.show.filter((s) => figures.includes(s) || parts.includes(s)) };
}
export function keepChoice(kind: Kind, c: Choice): void {
  writePref(KEY, JSON.stringify({ ...(readJson(KEY) as object | null), [kind]: c }));
}

/** The figures there are of a trade: its R only where it had a stop. */
export function figuresOfTrade(t: Trade): Partial<Record<Figure, number>> {
  const [made, margin, r] = [pnl(t), marginOf(t), rMultiple(t)];
  if (!isClosed(t) || made === null) return {};
  return { ...(margin > 0 ? { pct: (made / margin) * 100 } : {}), ...(r !== null && hasStop(t) ? { r } : {}), money: made };
}
export const figuresOfRun = (s: Stats): Partial<Record<Figure, number>> => (s.closed === 0 ? {} : { won: s.winRate, ...(s.withR > 0 ? { r: s.totalR } : {}), money: s.totalPnl });

/** The large one and the small ones as they can be: one picked that this has none of gives way to the first it has. */
export function standing(kind: Kind, c: Choice, has: Partial<Record<Figure, number>>): { big: Figure | null; small: Figure[] } {
  const there = FIGURES[kind].filter((f) => has[f] !== undefined);
  // Not money in its stead: that is only ever on it by the reader's own pick.
  const big = there.includes(c.big) ? c.big : (there.find((f) => f !== 'money') ?? null);
  return { big, small: there.filter((f) => f !== big && c.show.includes(f)) };
}
