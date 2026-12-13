<script lang="ts">
  // A latency line chart on the 800 x 220 canvas of the load test artboard: a horizontal grid line
  // and a label per y tick, a label per x tick, one line per series coloured by its token. The
  // accessible name arrives translated in `label`.
  import type { ChartAxis } from '../bindings';
  import { t } from '../i18n';
  import { formatNumber } from '../i18n/format';
  import { chartX, chartY, PLOT_LEFT, PLOT_RIGHT, toPath, yLabel, type ChartPoint } from './chart-scale';

  type Series = { points: ChartPoint[]; color: 'accent' | 'post' | 'err' };
  let { axis, spanMs, series, label }: { axis: ChartAxis; spanMs: number; series: Series[]; label: string } = $props();

  const yTicks = $derived(axis.y_ticks.filter((v): v is number => v !== null));
  const lines = $derived(series.filter((s) => s.points.length).map((s) => ({ d: toPath(s.points, axis, spanMs), color: s.color })));

  function tickText(v: number): string {
    const l = yLabel(v);
    return typeof l === 'number' ? formatNumber(l) : t(l.key, l.args);
  }
</script>

<svg class="chart" data-testid="loadtest-chart" viewBox="0 0 800 220" width="100%" height="220" role="img" aria-label={label}>
  <g data-testid="loadtest-chart-grid" class="grid" style="stroke: var(--sep2)">
    {#each yTicks as v (v)}
      {@const y = chartY(v, axis)}
      <line data-testid="loadtest-chart-gridline" data-y={y} x1={PLOT_LEFT} x2={PLOT_RIGHT} y1={y} y2={y}></line>
    {/each}
  </g>
  <g class="labels" style="fill: var(--fg-3)">
    {#each yTicks as v (v)}
      <text x="4" y={chartY(v, axis) + 4}>{tickText(v)}</text>
    {/each}
    {#each axis.x_ticks as tick (tick.at_ms)}
      {@const x = chartX(tick.at_ms, spanMs)}
      <text {x} y="214" text-anchor={x >= PLOT_RIGHT ? 'end' : 'start'}>{tick.label}</text>
    {/each}
  </g>
  {#each lines as line (line.color)}
    {#if line.color === 'accent'}
      <path data-testid="loadtest-chart-series" class="series" d={line.d} style="stroke: var(--accent)"></path>
    {:else if line.color === 'post'}
      <path data-testid="loadtest-chart-series" class="series" d={line.d} style="stroke: var(--post)"></path>
    {:else}
      <path data-testid="loadtest-chart-series" class="series" d={line.d} style="stroke: var(--err)"></path>
    {/if}
  {/each}
</svg>

<style>
  .chart {
    display: block;
  }
  .grid {
    stroke-width: 1;
  }
  .labels {
    font-family: var(--font);
    font-size: var(--fs-micro);
  }
  .series {
    fill: none;
    stroke-width: 2;
    stroke-linejoin: round;
  }
</style>
