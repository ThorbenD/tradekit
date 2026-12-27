/**
 * A pane's name while the chart's legend is folded: what the pane holds, not how it is set. One
 * study keeps the first two parts of its title (“Velo · Aggregated Funding”), several the first part
 * of the first two each and a count of the rest.
 */
export function paneName(labels: readonly string[]): string {
  const parts = (label: string, n: number) => label.split(' · ').slice(0, n).join(' · ');
  if (labels.length <= 1) return labels.length ? parts(labels[0]!, 2) : '';
  const shown = labels.slice(0, 2).map((l) => parts(l, 1)).join(' · ');
  return labels.length > 2 ? `${shown} +${labels.length - 2}` : shown;
}
