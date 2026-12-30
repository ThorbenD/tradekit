// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/** Whether a study's row stands under the symbol: the price pane's, one whose pane is not drawn, and a strip
 *  under the candles that also draws on them. Any other keeps its row at its own pane's top. */
export const listedAtTop = (s: { group: string; onCandles?: boolean }, drawn: { has(group: string): boolean }, strips: readonly string[]) =>
  s.group === 'price' || !drawn.has(s.group) || (s.onCandles === true && strips.includes(s.group));
