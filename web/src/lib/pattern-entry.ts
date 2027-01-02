// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

export type EntryMode = 'scan' | 'touch' | 'fill' | 'wait';
type Levels = { tp: number[]; sl: number };

export interface PatternEntry {
  entryAt?: number | null;
  entry?: number | null;
  stage?: 'line';
  levels?: Levels | null;
  limit?: { price: number; setAt: number; until: number | null; filledAt: number | null; entry: number | null; levels?: Levels | null; outcome?: string | null; outcomeAt?: number | null } | null;
  outcome?: string | null;
  outcomeAt?: number | null;
}

/** The chart input shared by live rows, ended rows, the record and links. */
export function patternEntry(p: PatternEntry): Pick<ShownPattern, 'entry' | 'enteredAt' | 'levels' | 'mode' | 'limit' | 'settled' | 'outcomeAt'> {
  const l = p.limit;
  const limit = l ? { price: l.price, from: l.setAt, until: l.until } : undefined;
  if (p.entry != null || p.levels || !l) {
    return { entry: p.entry ?? undefined, enteredAt: p.entryAt ?? undefined, levels: p.levels ?? undefined, mode: p.stage === 'line' ? 'touch' : 'scan', limit, settled: !!p.outcome, outcomeAt: p.outcomeAt ?? undefined };
  }
  const filled = l.filledAt != null;
  return { entry: l.entry ?? l.price, enteredAt: l.filledAt ?? l.setAt, levels: l.levels ?? undefined, mode: filled ? 'fill' : 'wait', limit, settled: !!l.outcome, outcomeAt: l.outcomeAt ?? undefined };
}

export interface ShownPattern {
  market: string;
  side: 'bear' | 'bull';
  drives: { at: number; price: number }[];
  score: number;
  divergence: boolean;
  /** At the line: the third drive is price reaching it now, not yet a closed bar. */
  stage?: 'line';
  /** The trade, from the bar it was entered on: take-profits and the stop. */
  levels?: { tp: number[]; sl: number };
  enteredAt?: number;
  /** The price it was entered at: the signal's entry, a limit-only trade's fill, a touch's price. */
  entry?: number;
  /** The length of bar it was found on, which the chart frames it at; four hours where not said. */
  timeframe?: string;
  /** The limit entry, from the bar it was set on to the end of its two days. */
  limit?: { price: number; from: number; until: number | null };
  mode?: EntryMode;
  settled?: boolean;
  outcomeAt?: number;
}
