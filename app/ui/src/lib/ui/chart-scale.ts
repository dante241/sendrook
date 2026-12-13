// Chart geometry on the 800 x 220 canvas of the load test artboard: the plot area runs from x 40 to
// x 790; a value of `axis.y_max` sits at y 20 and zero at y 220. Coordinates are rounded to 0.1.

import type { ChartAxis } from '../bindings';

/** Left and right edges of the plot area (the grid lines of `LoadTest.dc.html`). */
export const PLOT_LEFT = 40;
export const PLOT_RIGHT = 790;
/** Y of the axis maximum and of zero. */
export const PLOT_TOP = 20;
export const PLOT_BOTTOM = 220;

export type ChartPoint = { at_ms: number; value: number };
/** A y-axis label: whole seconds go through a translated message, anything else is a number of ms. */
export type YLabel = { key: 'loadtest-chart-seconds'; args: { n: number } } | number;

const round = (n: number) => Math.round(n * 10) / 10;

/** Y of value `v` (ms); an axis without a maximum puts everything on the baseline. */
export function chartY(v: number, axis: ChartAxis): number {
  if (!axis.y_max) return PLOT_BOTTOM;
  return round(PLOT_TOP + (PLOT_BOTTOM - PLOT_TOP) * (1 - v / axis.y_max));
}

/** X of the time `atMs` on a run of `spanMs`. */
export function chartX(atMs: number, spanMs: number): number {
  if (spanMs <= 0) return PLOT_LEFT;
  return round(PLOT_LEFT + ((PLOT_RIGHT - PLOT_LEFT) * atMs) / spanMs);
}

/** Svg path data through `points` (`M x y L x y …`); empty when there is no point. */
export function toPath(points: ChartPoint[], axis: ChartAxis, spanMs: number): string {
  return points.map((p, i) => `${i ? 'L' : 'M'}${chartX(p.at_ms, spanMs)} ${chartY(p.value, axis)}`).join(' ');
}

export function yLabel(v: number): YLabel {
  return v >= 1000 && v % 1000 === 0 ? { key: 'loadtest-chart-seconds', args: { n: v / 1000 } } : v;
}
