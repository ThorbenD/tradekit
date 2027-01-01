// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * A Signal panel pattern's entry window: from the ideal entry, the better of
 * where it was entered and its limit, to where risk:reward to TP2 falls to
 * 1:1 — the middle of the stop and TP2 — and from the entry bar to the end of
 * the limit's two days, or the close of the first bar after it to reach TP1
 * or the stop. Drawn as bands from green to yellow, the ideal's line, and the
 * price's risk:reward while the window is open.
 */
import type { Style } from './drawing-style';

export type Side = 'bear' | 'bull';
export interface Levels {
  tp: number[];
  sl: number;
}
export interface Bars {
  time: ArrayLike<number>;
  high: ArrayLike<number>;
  low: ArrayLike<number>;
  barMs: number;
}
export interface ZoneInput {
  side: Side;
  entry: number;
  enteredAt: number;
  levels: Levels;
  limit?: { price: number; until: number } | null;
  /** The length of the pattern's bar. */
  barMs: number;
  /** The market's closed bars at that length, where they are in. */
  bars?: Bars | null;
  /** The price now, and when that is: the bar under way is in no closed bar. */
  price?: number | null;
  now?: number;
}
export interface EntryZone {
  side: Side;
  ideal: number;
  worst: number;
  from: number;
  until: number;
  /** Cut short by TP1 or the stop. */
  ended: boolean;
  idealLabel: 'Limit' | 'Entry';
  levels: Levels;
}
export interface Part {
  kind: string;
  points: { time: number; price: number }[];
  label: string | null;
  style: Style;
}

const GREEN = [0x08, 0x99, 0x81];
const YELLOW = [0xff, 0xc2, 0x47];
const GREY = '#787b86';
const BANDS = 6;
/** Bars a window waits without a limit's own end: the limit's two days of four-hour bars. */
const WINDOW_BARS = 12;

const hex = (rgb: number[]) => `#${rgb.map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`;
/** Green at 0, yellow at 1. */
const mix = (t: number) => hex(GREEN.map((g, i) => g + (YELLOW[i]! - g) * t));

/** Risk:reward to TP2 from `price`; null where either side of it is gone. */
export function riskReward(side: Side, price: number, levels: Levels): number | null {
  const dir = side === 'bear' ? -1 : 1;
  const reward = dir * (levels.tp[1]! - price);
  const risk = dir * (price - levels.sl);
  return reward > 0 && risk > 0 ? reward / risk : null;
}

export function entryZone(z: ZoneInput): EntryZone | null {
  const bear = z.side === 'bear';
  // Better for a short is higher, for a long lower.
  const better = (a: number, b: number) => (bear ? a > b : a < b);
  const limit = z.limit ?? null;
  const fromLimit = limit !== null && better(limit.price, z.entry);
  const ideal = fromLimit ? limit.price : z.entry;
  const worst = (z.levels.sl + z.levels.tp[1]!) / 2;
  if (!better(ideal, worst)) return null;
  const from = z.enteredAt;
  let until = limit && limit.until > from ? limit.until : from + WINDOW_BARS * z.barMs;
  let ended = false;
  const tp1 = z.levels.tp[0]!;
  // Whether prices as low and as high as these reach TP1 or the stop.
  const reach = (low: number, high: number) => (bear ? low <= tp1 || high >= z.levels.sl : high >= tp1 || low <= z.levels.sl);
  const b = z.bars;
  if (b) {
    for (let i = 0; i < b.time.length; i++) {
      const t = b.time[i]!;
      if (t <= from) continue;
      if (t >= until) break;
      if (reach(b.low[i]!, b.high[i]!)) {
        until = t + b.barMs;
        ended = true;
        break;
      }
    }
  }
  const { price, now } = z;
  if (!ended && price != null && now !== undefined && now > from && now < until && reach(price, price)) {
    until = Math.floor(now / z.barMs) * z.barMs + z.barMs;
    ended = true;
  }
  return { side: z.side, ideal, worst, from, until, ended, idealLabel: fromLimit ? 'Limit' : 'Entry', levels: z.levels };
}

/** The window as drawings: six faint bands, ideal to worst, and the ideal's line. */
export function zoneParts(z: EntryZone): Part[] {
  const step = (z.worst - z.ideal) / BANDS;
  const bands: Part[] = Array.from({ length: BANDS }, (_, i) => ({
    kind: 'rect',
    points: [
      { time: z.from, price: z.ideal + step * i },
      { time: z.until, price: i === BANDS - 1 ? z.worst : z.ideal + step * (i + 1) },
    ],
    label: null,
    style: { color: '#00000000', width: 1, fillOn: true, fill: `${mix(i / (BANDS - 1))}29` },
  }));
  const color = hex(GREEN);
  const line: Part = {
    kind: 'trendline',
    points: [{ time: z.from, price: z.ideal }, { time: z.until, price: z.ideal }],
    label: z.idealLabel,
    style: { color, width: 1, textColor: color, priceLabels: true },
  };
  return [...bands, line];
}

/** The price's risk:reward to TP2 while the window is open, at its left edge at the price's height: the chart's live edge would cut it off, and its right edge is often out of view ahead. */
export function rrPart(z: EntryZone, price: number | null, now: number): Part | null {
  if (price === null || z.ended || now >= z.until) return null;
  const tp1 = z.levels.tp[0]!;
  if (z.side === 'bear' ? price <= tp1 : price >= tp1) return null;
  const rr = riskReward(z.side, price, z.levels);
  if (rr === null) return null;
  // How far from the ideal toward the worst edge the price is, band by band.
  const t = (price - z.ideal) / (z.worst - z.ideal);
  const textColor = t <= 0 ? hex(GREEN) : t > 1 ? GREY : mix(Math.min(BANDS - 1, Math.floor(t * BANDS)) / (BANDS - 1));
  return { kind: 'text', points: [{ time: z.from, price }], label: `R:R ${rr.toFixed(1)}`, style: { textColor, textSize: 12, textBg: '#000000a0' } };
}

/** Where a pattern was entered: its own entry, else a limit-only trade's fill or price. */
export function entryOf(p: { entry?: number | null; levels?: unknown; limit?: { price: number; entry?: number | null; levels?: unknown } | null }): number | undefined {
  if (p.entry != null) return p.entry;
  if (!p.levels && p.limit) return p.limit.entry ?? p.limit.price;
  return undefined;
}
