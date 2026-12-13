// `LineChart`: the latency chart of the load test window, an svg on the artboard's 800 x 220 canvas
// with one line per series coloured by token, four horizontal grid lines and axis labels from
// `ChartAxis`. Labels arrive translated; the `1 s` tick goes through `loadtest-chart-seconds`.

import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ChartAxis } from '../bindings';
import { chartY, toPath } from './chart-scale';
import LineChart from './LineChart.svelte';

vi.mock('../i18n', async (importOriginal) => {
  const real = await importOriginal<typeof import('../i18n')>();
  return {
    ...real,
    t: (id: string, args?: Record<string, string | number>) => (id === 'loadtest-chart-seconds' ? `${args?.n} s` : `[${id}]`),
  };
});

afterEach(cleanup);

const axis: ChartAxis = {
  y_max: 1000,
  y_ticks: [1000, 750, 500, 250],
  x_ticks: [
    { at_ms: 0, label: '0:00' },
    { at_ms: 30_000, label: '0:30' },
    { at_ms: 60_000, label: '1:00' },
    { at_ms: 90_000, label: '1:30' },
    { at_ms: 120_000, label: '2:00' },
  ],
};
const spanMs = 120_000;
const line = (values: number[]) => values.map((value, i) => ({ at_ms: i * 30_000, value }));
const p50 = line([196, 186, 184, 183, 184]);
const p95 = line([300, 410, 380, 390, 400]);
const p99 = line([500, 700, 880, 860, 850]);
const label = 'Latency: p50 120 ms, p95 410 ms, p99 880 ms';

function chart(series: { points: { at_ms: number; value: number }[]; color: 'accent' | 'post' | 'err' }[]) {
  const { container } = render(LineChart, { axis, spanMs, series, label });
  const svg = container.querySelector('svg')!;
  expect(svg).not.toBeNull();
  return svg;
}

/** The mark or one of its ancestors takes its colour from `--sep2` (`style` or `stroke`). */
function usesSep2(el: Element): boolean {
  for (let e: Element | null = el; e; e = e.parentElement)
    if (['style', 'stroke'].some((a) => e!.getAttribute(a)?.includes('var(--sep2)'))) return true;
  return false;
}

const full = () =>
  chart([
    { points: p50, color: 'accent' },
    { points: p95, color: 'post' },
    { points: p99, color: 'err' },
  ]);

describe('LineChart', () => {
  it('ac13_c_draws one path per series coloured by its token', () => {
    const paths = [...full().querySelectorAll('[data-testid="loadtest-chart-series"]')];
    expect(paths).toHaveLength(3);
    for (const p of paths) expect(p.tagName.toLowerCase()).toBe('path');
    const expected: [string, typeof p50][] = [
      ['var(--accent)', p50],
      ['var(--post)', p95],
      ['var(--err)', p99],
    ];
    for (const [token, points] of expected) {
      const path = paths.find((p) => p.getAttribute('style')?.includes(token));
      expect(path, token).toBeDefined();
      expect(path!.getAttribute('d')).toBe(toPath(points, axis, spanMs));
    }
  });

  it('ac13_c_uses the artboard canvas', () => {
    expect(full().getAttribute('viewBox')).toBe('0 0 800 220');
  });

  it('ac13_c_draws four horizontal grid lines in --sep2 at the y ticks', () => {
    const svg = full();
    const group = screen.getByTestId('loadtest-chart-grid');
    expect(svg.contains(group)).toBe(true);
    const marks = [...group.querySelectorAll('[data-testid="loadtest-chart-gridline"]')];
    expect(marks).toHaveLength(4);
    expect(marks.map((m) => Number(m.getAttribute('data-y')))).toEqual([1000, 750, 500, 250].map((v) => chartY(v, axis)));
    for (const m of marks) expect(usesSep2(m), 'stroke from --sep2').toBe(true);
  });

  it('ac13_c_labels the y axis from the axis ticks, whole seconds translated', () => {
    const texts = [...full().querySelectorAll('text')].map((t) => t.textContent?.trim());
    for (const tick of ['1 s', '750', '500', '250']) expect(texts, tick).toContain(tick);
  });

  it('ac13_c_labels the x axis from axis.x_ticks', () => {
    const texts = [...full().querySelectorAll('text')].map((t) => t.textContent?.trim());
    for (const tick of axis.x_ticks) expect(texts, tick.label).toContain(tick.label);
  });

  it('ac13_d_is an image named by the translated label', () => {
    full();
    const img = screen.getByRole('img', { name: label });
    expect(img.getAttribute('aria-label')).toBe(label);
    expect(screen.getByTestId('loadtest-chart')).toBeDefined();
  });

  it('ac13_d_without buckets only the grid is drawn', () => {
    const svg = chart([
      { points: [], color: 'accent' },
      { points: [], color: 'post' },
      { points: [], color: 'err' },
    ]);
    expect(svg.querySelectorAll('[data-testid="loadtest-chart-series"]')).toHaveLength(0);
    expect(svg.querySelectorAll('[data-testid="loadtest-chart-gridline"]')).toHaveLength(4);
  });
});
