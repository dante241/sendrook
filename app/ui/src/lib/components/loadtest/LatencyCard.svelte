<script lang="ts">
  // The Latency card: heading, the p50 / p95 / p99 legend and the line chart of the buckets, named
  // for screen readers by the three latencies of the stats.
  import type { ChartAxis, LoadBucket } from '../../bindings';
  import { t } from '../../i18n';
  import type { LoadFigures } from '../../stores/loadtest';
  import LineChart from '../../ui/LineChart.svelte';

  let { buckets, axis, spanMs, figures }: { buckets: LoadBucket[]; axis: ChartAxis; spanMs: number; figures: LoadFigures } =
    $props();

  const line = (pick: (b: LoadBucket) => number) => buckets.map((b) => ({ at_ms: b.at_ms, value: pick(b) / 1000 }));
  const series = $derived([
    { points: line((b) => b.p50_us), color: 'accent' as const },
    { points: line((b) => b.p95_us), color: 'post' as const },
    { points: line((b) => b.p99_us), color: 'err' as const },
  ]);
  const legend = [
    { key: 'loadtest-stats-p50', color: 'accent' },
    { key: 'loadtest-stats-p95', color: 'post' },
    { key: 'loadtest-stats-p99', color: 'err' },
  ];
</script>

<section class="box latency" aria-labelledby="loadtest-latency-title">
  <div class="head">
    <b id="loadtest-latency-title" class="grow">{t('loadtest-latency')}</b>
    {#each legend as l (l.key)}
      <span class="cap swatch-label"><span class={['swatch', l.color]} aria-hidden="true"></span>{t(l.key)}</span>
    {/each}
  </div>
  <LineChart {axis} {spanMs} {series} label={t('loadtest-chart-label', { p50: figures.p50, p95: figures.p95, p99: figures.p99 })} />
</section>

<style>
  .latency {
    padding: var(--s3) calc(var(--s1) * 3.5);
  }
  .head {
    display: flex;
    align-items: center;
    gap: calc(var(--s1) * 3.5);
    margin-block-end: var(--s15);
  }
  .grow {
    flex: 1;
    font-size: var(--fs-note);
  }
  .swatch-label {
    display: flex;
    align-items: center;
    gap: calc(var(--s1) * 1.25);
  }
  .swatch {
    inline-size: calc(var(--s1) * 3.5);
    block-size: var(--s05);
  }
  .swatch.accent {
    background: var(--accent);
  }
  .swatch.post {
    background: var(--post);
  }
  .swatch.err {
    background: var(--err);
  }
</style>
