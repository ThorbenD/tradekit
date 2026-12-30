import type { ChartPanelState } from './model';

/** Study IDs, pane slots and chart modes describe one layout. */
export const CHART_LAYOUT_KEYS = [
  'studies', 'studyPanes', 'paneWeights', 'studyStyles', 'hidden', 'removed',
  'paneShut', 'paneMax', 'phoneFold', 'legendShut', 'pctApart', 'footprint', 'heat', 'line', 'tpo',
] as const satisfies readonly (keyof ChartPanelState)[];

export function chartLayout(chart: ChartPanelState) {
  return Object.fromEntries(CHART_LAYOUT_KEYS.map((key) => [key, chart[key]])) as Pick<ChartPanelState, typeof CHART_LAYOUT_KEYS[number]>;
}
