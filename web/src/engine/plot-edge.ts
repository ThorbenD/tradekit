/**
 * The plot's own x, which starts past whatever stands on its left: the price axis (axis left) or the gutter of
 * the lines pinned to a scale of their own. The engine reads a page x, so the plot's left edge is at the
 * legend's `plotX`, not at 0; the heatmap worker draws from it (the
 * view's tenth field) and reads its lens there, in place, to stay within its budget.
 */

/** The bars' times at the plot's two edges, from the engine's `bar_time_at` (a page x; past the right, the last). */
export function edgeTimes<T>(at: (x: number) => T, plotX: number): [T, T] {
  return [at(plotX), at(1e9)];
}

