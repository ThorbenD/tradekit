/**
 * A phone's own folded panes, for a chart that has them (a board's main chart):
 * kept in this browser by desktop and chart, so folding a pane on the phone
 * leaves the layout's `paneShut`, and with it the wide screen, as it was. A
 * chart without one folds as the layout says, on the phone too.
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

/** The panes this chart folds on a phone from now on; '' folds none, and still leaves the layout alone. */
export function setPhoneFold(desktop: string, panelId: string, groups: string): void {
  writePref(key(desktop, panelId), groups);
  setChanged((n) => n + 1);
}

/** One pane folded or opened in a phone fold. */
export function toggled(fold: string, group: string): string {
  const now = fold.split(',').filter(Boolean);
  return (now.includes(group) ? now.filter((g) => g !== group) : [...now, group]).join(',');
}
