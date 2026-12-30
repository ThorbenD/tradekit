// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * A pane's name while the chart's legend is folded: what the pane holds, not how it is set. One
 * study keeps the first two parts of its title (“Velo · Aggregated Funding”), several the first each.
 */
export const paneName = (labels: readonly string[]): string =>
  labels.length > 1 ? labels.map((l) => l.split(' · ')[0]).join(' · ') : (labels[0] ?? '').split(' · ').slice(0, 2).join(' · ');
