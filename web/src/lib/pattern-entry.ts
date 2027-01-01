// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/** Kept apart from `entry-zone`, which loads only once a pattern is shown. */
/** Where a pattern was entered: its own entry, else a limit-only trade's fill or price. */
export function entryOf(p: { entry?: number | null; levels?: unknown; limit?: { price: number; entry?: number | null; levels?: unknown } | null }): number | undefined {
  if (p.entry != null) return p.entry;
  if (!p.levels && p.limit) return p.limit.entry ?? p.limit.price;
  return undefined;
}
