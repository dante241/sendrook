// Chart geometry: values and times map onto the artboard's plot area (`LoadTest.dc.html`: grid from
// x 40 to x 790, y 20 for the axis maximum down to y 220 for zero), coordinates rounded to 0.1.

import { describe, expect, it } from 'vitest';
import type { ChartAxis } from '../bindings';
import { chartX, chartY, toPath, yLabel } from './chart-scale';

const axis: ChartAxis = { y_max: 1000, y_ticks: [1000, 750, 500, 250], x_ticks: [] };

/** `M40 70 L790 20` and `M 40 70 L 790 20` both become `['M', '40', '70', 'L', '790', '20']`. */
const tokens = (d: string) => d.replace(/([ML])/g, ' $1 ').trim().split(/\s+/);

describe('chartY', () => {
  it('ac13_b_maps values onto the plot height', () => {
    expect(chartY(750, axis)).toBe(70);
    expect(chartY(0, axis)).toBe(220);
    expect(chartY(1000, axis)).toBe(20);
    expect(chartY(500, axis)).toBe(120);
    expect(chartY(250, axis)).toBe(170);
  });

  it('ac13_b_scales with the axis maximum and rounds to 0.1', () => {
    expect(chartY(1000, { ...axis, y_max: 2000 })).toBe(120);
    expect(chartY(333.33, axis)).toBe(153.3);
  });
});

describe('chartX', () => {
  it('ac13_b_runs from the left to the right edge of the plot area', () => {
    expect(chartX(0, 120_000)).toBe(40);
    expect(chartX(120_000, 120_000)).toBe(790);
    expect(chartX(60_000, 120_000)).toBe(415);
  });

  it('ac13_b_rounds to 0.1', () => {
    expect(chartX(1, 3)).toBe(290);
    expect(chartX(1_000, 7_000)).toBe(147.1);
  });
});

describe('toPath', () => {
  it('ac13_b_moves to the first point and draws lines to the rest', () => {
    const d = toPath(
      [
        { at_ms: 0, value: 750 },
        { at_ms: 60_000, value: 500 },
        { at_ms: 120_000, value: 1000 },
      ],
      axis,
      120_000,
    );
    expect(tokens(d)).toEqual(['M', '40', '70', 'L', '415', '120', 'L', '790', '20']);
  });

  it('ac13_b_a single point is a lone move', () => {
    expect(tokens(toPath([{ at_ms: 0, value: 0 }], axis, 1_000))).toEqual(['M', '40', '220']);
  });

  it('ac13_d_no points draw nothing', () => {
    expect(toPath([], axis, 120_000)).toBe('');
  });
});

describe('yLabel', () => {
  it('ac13_c_whole seconds go through loadtest-chart-seconds', () => {
    expect(yLabel(1000)).toEqual({ key: 'loadtest-chart-seconds', args: { n: 1 } });
    expect(yLabel(3000)).toEqual({ key: 'loadtest-chart-seconds', args: { n: 3 } });
  });

  it('ac13_c_anything else stays a number of ms', () => {
    expect(yLabel(750)).toBe(750);
    expect(yLabel(250)).toBe(250);
    expect(yLabel(1500)).toBe(1500);
    expect(yLabel(0)).toBe(0);
  });
});
