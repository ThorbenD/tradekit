// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * Bars as columns: the names and an empty run. Kept apart from history.ts with
 * no imports of its own, so the seconds worker and the ratio chunk take these
 * without taking the history code (and its wasm) with them.
 */
export interface Cols {
  time: Float64Array;
  open: Float64Array;
  high: Float64Array;
  low: Float64Array;
  close: Float64Array;
  volume: Float64Array;
  /** What market buyers took, in coins; -1 where the exchange does not say. */
  buy: Float64Array;
}

export const KEYS = ['time', 'open', 'high', 'low', 'close', 'volume', 'buy'] as const;

export function emptyCols(): Cols {
  const e = () => new Float64Array(0);
  return { time: e(), open: e(), high: e(), low: e(), close: e(), volume: e(), buy: e() };
}
