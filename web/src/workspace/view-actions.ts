// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { unwrap } from 'solid-js/store';
import { toast } from '../lib/toasts';
import { chartLayout } from './chart-layout';
import { sameDoc } from './desktop-merge';
import { phoneFold, setPhoneFold } from './phone-fold';
import { activeDesktop, doc, patchPanel, update } from './store';
import { type CHART_VIEWS, viewPatch } from './views';

export function applyChartView(id: string, view: (typeof CHART_VIEWS)[number], title: string): void {
  const panel = doc.panels[id];
  if (panel?.type !== 'chart') return;
  const desktop = activeDesktop();
  const before = structuredClone(unwrap(chartLayout(panel)));
  const fold = phoneFold(desktop, id);
  const applied = viewPatch(view);
  const snapshot = structuredClone(applied);
  setPhoneFold(desktop, id, null);
  patchPanel(id, applied);
  toast({
    tone: 'info',
    title,
    body: 'Undo',
    action: () => {
      const active = activeDesktop() === desktop;
      const current = active ? doc.panels[id] : doc.desktops.find((d) => d.id === desktop)?.panels?.[id];
      // A newer layout edit takes precedence over this short-lived action.
      if (current?.type !== 'chart' || !sameDoc(chartLayout(current), snapshot)) return;
      if (active) patchPanel(id, before);
      else update((draft) => Object.assign(draft.desktops.find((d) => d.id === desktop)!.panels![id]!, before), desktop);
      setPhoneFold(desktop, id, fold);
    },
  });
}
