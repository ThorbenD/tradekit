// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * A phone's own folded panes, for a chart that has them (a board's main chart).
 * The board's default is part of the layout (`phoneFold` on the chart), so it
 * reaches every phone the workspace syncs to; a tap on a phone keeps that
 * phone's choice in its browser, by desktop and chart. Neither touches the
 * layout's `paneShut`, and with it the wide screen. A chart without either
 * folds as the layout says, on the phone too.
 */
import { createSignal } from 'solid-js';
import { readPref, writePref } from '../lib/prefs';

const [changed, setChanged] = createSignal(0);
const key = (desktop: string, panelId: string): string => `phoneFold:${desktop}:${panelId}`;

/** The panes folded on a phone, `oi,fx1`, or null where the phone follows the layout. */
export function phoneFold(desktop: string, panelId: string): string | null {
  void changed();
  return readPref(key(desktop, panelId));
}

/** '' opens all panes; null lets the phone follow the saved layout again. */
export function setPhoneFold(desktop: string, panelId: string, groups: string | null): void {
  writePref(key(desktop, panelId), groups);
  setChanged((n) => n + 1);
}

/** One pane folded or opened in a phone fold. */
export function toggled(fold: string, group: string): string {
  const now = fold.split(',').filter(Boolean);
  return (now.includes(group) ? now.filter((g) => g !== group) : [...now, group]).join(',');
}

/** The panes a chart folds on a phone: this phone's own choice, else the board's, else null (the layout's). */
export function foldedOnPhone(pref: string | null, chart: { phoneFold?: string }): string | null {
  return pref ?? chart.phoneFold ?? null;
}

/** The studies of folded panes, to be sent as hidden: a folded pane fetches and computes nothing, as a hidden one. */
export function idleStudies(studies: readonly { id: string; group: string }[], folded: readonly string[]): string[] {
  return studies.filter((s) => s.group !== 'price' && folded.includes(s.group)).map((s) => s.id);
}
