<script lang="ts">
  // The five figures of a load test: p50, p95 and p99 latency, throughput and the error rate, drawn
  // in the error colour when any request failed.
  import { currentLang, t } from '../../i18n';
  import { formatDuration, formatNumber } from '../../i18n/format';
  import type { LoadFigures } from '../../stores/loadtest';

  let { figures }: { figures: LoadFigures } = $props();

  const percent = $derived(
    new Intl.NumberFormat(currentLang(), { style: 'percent', maximumFractionDigits: 1 }).format(figures.errorRate / 100),
  );
  const cells = $derived([
    { key: 'loadtest-stats-p50', value: formatDuration(figures.p50), err: false },
    { key: 'loadtest-stats-p95', value: formatDuration(figures.p95), err: false },
    { key: 'loadtest-stats-p99', value: formatDuration(figures.p99), err: false },
    { key: 'loadtest-stats-throughput', value: t('loadtest-stats-rps', { rps: formatNumber(Math.round(figures.rps)) }), err: false },
    { key: 'loadtest-stats-errors', value: percent, err: figures.errorRate > 0 },
  ]);
</script>

<div class="box stats" data-testid="loadtest-stats" role="group" aria-label={t('loadtest-stats')}>
  {#each cells as cell (cell.key)}
    <div class="cell">
      <div class="cap">{t(cell.key)}</div>
      <div class={['value', cell.err && 'err']}>{cell.value}</div>
    </div>
  {/each}
</div>

<style>
  .stats {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
  }
  .cell {
    padding: calc(var(--s1) * 2.5) calc(var(--s1) * 3.5);
    min-inline-size: 0;
  }
  .cell + .cell {
    border-inline-start: var(--hairline) solid var(--sep2);
  }
  .value {
    font-size: var(--fs-title2);
    font-weight: var(--fw-semibold);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .value.err {
    color: var(--err);
  }
</style>
