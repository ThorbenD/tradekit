// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * Desktops: up to ten layouts in one workspace, each with its own colours,
 * one on screen at a time. The rest are only their saved layouts, no chart
 * drawn or market streamed, so ten cost what one does; a switch opens the
 * next one's charts from the history cache, as opening a chart does.
 *
 * Which desktop a tab shows is the tab's own, not the workspace's, so two
 * monitors can show two desktops. Two tabs' copies merge desktop by desktop,
 * the newer of each, so one tab's work on desktop 2 never undoes another's on
 * desktop 3.
 *
 * Stored ("packed"), every desktop holds its layout and colours, and the
 * first's are the top-level ones too. In the page ("unpacked"), the one on
 * screen's live in `root`, `panels` and `theme`, and its entry holds none.
 */
import type { Desktop, WorkspaceDoc } from './model';

/** What each desktop has of its own; the rest of the workspace they share. */
export type DesktopLayout = Pick<WorkspaceDoc, 'root' | 'panels' | 'theme'>;
export const layoutOf = (d: DesktopLayout): DesktopLayout => ({ root: d.root, panels: d.panels, theme: d.theme });
export const hasLayout = (d: Desktop): d is Desktop & DesktopLayout => !!(d.root && d.panels && d.theme);
const bare = (d: Desktop): Desktop => ({ id: d.id, name: d.name, savedAt: d.savedAt });

/** The page's document as stored: the desktop on screen back in its entry. */
export function pack(doc: WorkspaceDoc, active: string): WorkspaceDoc {
  const desktops = doc.desktops.map((d) => (d.id === active ? { ...bare(d), ...layoutOf(doc) } : d));
  return { ...doc, desktops, ...layoutOf(desktops[0] as DesktopLayout) };
}

/** A stored document opened on `wanted`, or on its first desktop when that is gone or holds no layout. */
export function unpack(doc: WorkspaceDoc, wanted: string | null): { doc: WorkspaceDoc; active: string } {
  // A desktop without its layout would show the first one's under its own name.
  const on = doc.desktops.find((d, i) => d.id === wanted && (i === 0 || hasLayout(d))) ?? doc.desktops[0]!;
  return { doc: { ...doc, ...layoutOf(hasLayout(on) ? on : doc), desktops: doc.desktops.map((d) => (d === on ? bare(d) : d)) }, active: on.id };
}

/** In an unpacked draft: the layout on screen into its entry, `to`'s out of its own. */
export function moveTo(draft: WorkspaceDoc, from: string, to: string): boolean {
  const next = draft.desktops.find((d) => d.id === to);
  const now = draft.desktops.find((d) => d.id === from);
  if (!next || !hasLayout(next) || !now || from === to) return false;
  Object.assign(now, layoutOf(draft));
  Object.assign(draft, layoutOf(next));
  const emptied: Desktop = next;
  delete emptied.root;
  delete emptied.panels;
  delete emptied.theme;
  return true;
}
