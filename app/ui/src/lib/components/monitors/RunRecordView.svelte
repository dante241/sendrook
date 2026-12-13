<script lang="ts">
  // One recorded run: what ran, where, when, for how long and how it ended, its totals, then either why
  // it could not start, the items of a collection run that did not pass (with the reason of each
  // failed test, translated by its code), or the five figures and latency chart of a load run.
  import type { LoadReport_Serialize, RunItem_Serialize, RunRecord_Serialize } from '../../bindings';
  import { currentLang, t, tCode } from '../../i18n';
  import { formatDuration } from '../../i18n/format';
  import type { LoadFigures } from '../../stores/loadtest';
  import LatencyCard from '../loadtest/LatencyCard.svelte';
  import LoadStats from '../loadtest/LoadStats.svelte';

  let { record }: { record: RunRecord_Serialize } = $props();

  const summary = $derived(record.summary);
  const started = $derived(
    new Intl.DateTimeFormat(currentLang(), { dateStyle: 'medium', timeStyle: 'short', hourCycle: 'h23' }).format(summary.started_unix_ms),
  );
  const facts = $derived(
    summary.environment_name
      ? t('monitor-record-facts', { environment: summary.environment_name, started, duration: formatDuration(summary.duration_us / 1000) })
      : t('monitor-record-facts-noenv', { started, duration: formatDuration(summary.duration_us / 1000) }),
  );
  const report = $derived(record.report);
  const failing = $derived(
    report?.kind === 'collection' ? report.report.iterations.flatMap((i) => i.items).filter((item) => item.outcome !== 'passed') : [],
  );

  /** What went wrong with `item`: its error, else its status and each failed test's reason. */
  function reasons(item: RunItem_Serialize): string[] {
    if (item.error) return [tCode(item.error.code, item.error.args)];
    return item.tests.filter((x) => !x.passed).map((x) => (x.reason ? tCode(x.reason.code, x.reason.args) : (x.error ?? '')));
  }

  const ms = (us: number) => Math.round(us / 1000);

  function figures(r: LoadReport_Serialize): LoadFigures {
    const totals = r.totals;
    return { p50: ms(totals.p50_us), p95: ms(totals.p95_us), p99: ms(totals.p99_us), rps: totals.rps ?? 0, errorRate: totals.error_rate ?? 0 };
  }
</script>

<section class="record" data-testid="run-record-view" aria-label={t('monitor-record')}>
  <div class="box head">
    <div class="facts">
      <b class="target">{summary.target_name}</b>
      <span class="dim">{facts}</span>
      <span class={['st', summary.outcome === 'passed' && 'ok', (summary.outcome === 'failed' || summary.outcome === 'error') && 'err']}>
        {t(`monitor-outcome-${summary.outcome}`)}
      </span>
    </div>
    <div class="totals">{t('monitor-record-totals', { passed: summary.passed, failed: summary.failed, errors: summary.errors })}</div>
  </div>
  {#if record.error}
    <p class="error" data-selectable>{tCode(record.error.code, record.error.args)}</p>
  {:else if report?.kind === 'collection'}
    {#if failing.length === 0}
      <p class="dim">{t('monitor-record-all-passed')}</p>
    {:else}
      <ul class="box items" aria-label={t('monitor-record-not-passed')}>
        {#each failing as item, i (i)}
          <li>
            <span class="mono method">{item.method}</span>
            <span class="name">{item.name}</span>
            {#if item.status !== null}<span class="mono status">{item.status}</span>{/if}
            {#each reasons(item) as reason, j (j)}
              <span class="why" data-selectable>{reason}</span>
            {/each}
          </li>
        {/each}
      </ul>
    {/if}
  {:else if report?.kind === 'load'}
    {@const load = report.report}
    {@const shown = figures(load)}
    <LoadStats figures={shown} />
    {#if load.axis}
      <LatencyCard buckets={load.buckets} axis={load.axis} spanMs={load.config.duration_ms} figures={shown} />
    {/if}
  {/if}
</section>

<style>
  .record {
    display: flex;
    flex-direction: column;
    gap: calc(var(--s1) * 3.5);
  }
  .head {
    padding: calc(var(--s1) * 2.5) calc(var(--s1) * 3.5);
    display: flex;
    flex-direction: column;
    gap: var(--s1);
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s2);
    min-inline-size: 0;
  }
  .target {
    font-size: var(--fs-note);
  }
  .totals {
    color: var(--fg-2);
  }
  .error {
    margin: 0;
    color: var(--err);
  }
  .items {
    list-style: none;
    margin: 0;
    padding: var(--s1) 0;
  }
  .items li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--s2);
    padding: var(--s1) calc(var(--s1) * 3.5);
  }
  .method {
    color: var(--fg-2);
  }
  .status {
    color: var(--err);
  }
  .why {
    flex-basis: 100%;
    color: var(--fg-2);
  }
</style>
