// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * The stretch of time the figures are of: a week, a month, a year, or all of it,
 * stepped through one at a time; and the smaller stretches each is made of, a
 * week's days, a month's weeks, a year's months. All by this browser's own days.
 */
import { isClosed, isLive, when, type Trade } from './model';

export type Reach = 'week' | 'month' | 'year' | 'all';
export interface Period {
  reach: Reach;
  from: number;
  /** Where the next one begins. */
  to: number;
}
export const ALL: Period = { reach: 'all', from: -Infinity, to: Infinity };
export const REACHES: readonly (readonly [Reach, string])[] = [
  ['week', 'Week'],
  ['month', 'Month'],
  ['year', 'Year'],
  ['all', 'All time'],
];

const day = (y: number, m: number, d: number): number => new Date(y, m, d).getTime();
/** The week, month or year a moment is in. */
export function periodAt(reach: Reach, ms: number): Period {
  if (reach === 'all') return ALL;
  const at = new Date(ms);
  const [y, m] = [at.getFullYear(), at.getMonth()];
  if (reach === 'year') return { reach, from: day(y, 0, 1), to: day(y + 1, 0, 1) };
  if (reach === 'month') return { reach, from: day(y, m, 1), to: day(y, m + 1, 1) };
  const monday = at.getDate() - ((at.getDay() + 6) % 7);
  return { reach, from: day(y, m, monday), to: day(y, m, monday + 7) };
}
export const stepped = (p: Period, way: 1 | -1): Period => (p.reach === 'all' ? p : periodAt(p.reach, way < 0 ? p.from - 1 : p.to));

const within = (ms: number, p: { from: number; to: number }): boolean => ms >= p.from && ms < p.to;
/** Its trades: those closed in it, and those still open where it is the one now running. */
export const inPeriod = (trades: Trade[], p: Period, now = Date.now()): Trade[] => (p.reach === 'all' ? trades : trades.filter((t) => within(isLive(t) ? now : when(t), p)));

/** Another reach picked: it opens on the last one anything closed in, of what was shown before, not on an empty one. */
export function turnTo(reach: Reach, was: Period, trades: readonly Trade[], now = Date.now()): Period {
  const closes = trades.filter(isClosed).map(when);
  const shown = closes.filter((ms) => within(ms, was));
  const last = (list: number[]) => list.reduce((a, b) => Math.max(a, b), -Infinity);
  return periodAt(reach, shown.length > 0 ? last(shown) : was.reach !== 'all' ? Math.min(was.to - 1, now) : closes.length > 0 ? last(closes) : now);
}
/** Whether there is one before it with a trade closed, and one after it that has begun. */
export const turns = (p: Period, trades: readonly Trade[], now = Date.now()): { back: boolean; on: boolean } => ({ back: trades.some((t) => isClosed(t) && when(t) < p.from), on: p.to <= now });

/** One of the stretches a period is made of. */
export interface Stretch {
  reach: 'day' | 'week' | 'month' | 'year';
  from: number;
  to: number;
  trades: Trade[];
}
/** What a period is made of, each with its closed trades, those with none too. All of it goes by weeks while it is short, by months, or by years once there are too many of those to stand side by side. */
export function stretchesOf(p: Period, trades: readonly Trade[]): Stretch[] {
  const closed = trades.filter((t) => isClosed(t) && within(when(t), p));
  let [reach, from, to]: [Stretch['reach'], number, number] = [p.reach === 'week' ? 'day' : p.reach === 'month' ? 'week' : 'month', p.from, p.to];
  if (p.reach === 'all') {
    if (closed.length === 0) return [];
    const times = closed.map(when);
    const [a, b] = [new Date(times.reduce((x, y) => Math.min(x, y))), new Date(times.reduce((x, y) => Math.max(x, y)))];
    const months = (b.getFullYear() - a.getFullYear()) * 12 + b.getMonth() - a.getMonth() + 1;
    reach = months <= 2 ? 'week' : months <= 16 ? 'month' : 'year';
    [from, to] = [periodAt(reach, a.getTime()).from, periodAt(reach, b.getTime()).to];
  }
  const out: Stretch[] = [];
  for (let at = from; at < to; ) {
    const d = new Date(at);
    // A month's first and last week are as much of them as is in it.
    const end = Math.min(to, reach === 'day' ? day(d.getFullYear(), d.getMonth(), d.getDate() + 1) : periodAt(reach, at).to);
    out.push({ reach, from: at, to: end, trades: closed.filter((t) => within(when(t), { from: at, to: end })) });
    at = end;
  }
  return out;
}
