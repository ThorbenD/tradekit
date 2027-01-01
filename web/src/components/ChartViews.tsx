// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { For } from 'solid-js';
import { setStudyEditing, studyEditing } from '../app/ui';
import { tl, tlf } from '../lib/i18n';
import { applyChartView } from '../workspace/view-actions';
import { CHART_VIEWS } from '../workspace/views';
import { Dialog } from './Dialog';

export default function ChartViews(props: { panelId: string; onClose(): void }) {
  const apply = (view: (typeof CHART_VIEWS)[number]) => {
    const id = props.panelId;
    if (view.confirm && !confirm(tl('Applying a view replaces this chart’s indicators and pane settings.'))) return;
    if (studyEditing()?.panelId === id) setStudyEditing(null);
    applyChartView(id, view, tlf('{0} applied', tl(view.label)));
    props.onClose();
  };
  return (
    <Dialog class="narrow chart-views" title={tl('Views')} onClose={props.onClose}>
      <div class="list">
        <For each={CHART_VIEWS}>
          {(view) => (
            <div class="chart-view-row">
              <div>
                <strong>{tl(view.label)}</strong>
                <p>{tl(view.description)}</p>
              </div>
              <button class="dbtn" aria-label={tlf('Apply {0}', tl(view.label))} onClick={() => apply(view)}>
                {tl('Apply')}
              </button>
            </div>
          )}
        </For>
      </div>
      <footer>{tl('Applying a view replaces this chart’s indicators and pane settings.')}</footer>
    </Dialog>
  );
}
