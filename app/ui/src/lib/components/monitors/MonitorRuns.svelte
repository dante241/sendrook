<script lang="ts">
  // The recorded runs of the chosen monitor, newest first: when each started, how it ended, how long
  // it took and its passed and failed tests. Choosing a run shows it below.
  import type { MonitorStatus_Serialize, RunRecordSummary_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { formatDuration, formatNumber } from '../../i18n/format';
  import { monitorView, timeOfDay } from '../../stores/monitors';
  import Empty from '../../ui/Empty.svelte';

  let { monitor }: { monitor: MonitorStatus_Serialize } = $props();

  const shown = $derived($monitorView.record?.summary.id ?? null);

  function open(run: RunRecordSummary_Serialize) {
    void monitorView.openRecord(monitor.monitor.id, run.id);
  }

  function onRowKey(e: KeyboardEvent, run: RunRecordSummary_Serialize) {
    if (e.key !== 'Enter' && e.key !== ' ') return;
    e.preventDefault();
    open(run);
  }
</script>

<section class="runs" aria-labelledby="monitor-runs-title">
  <b id="monitor-runs-title" class="title">{t('monitor-runs-title', { name: monitor.monitor.name })}</b>
  {#if $monitorView.runs.length === 0}
    <Empty>{t('monitor-runs-empty')}</Empty>
  {:else}
    <div class="frame">
      <table class="tbl" data-table data-testid="monitor-runs">
        <thead>
          <tr>
            <th>{t('monitor-runs-col-started')}</th>
            <th>{t('monitor-runs-col-outcome')}</th>
            <th>{t('monitor-runs-col-duration')}</th>
            <th>{t('monitor-runs-col-passed')}</th>
            <th>{t('monitor-runs-col-failed')}</th>
          </tr>
        </thead>
        <tbody>
          {#each $monitorView.runs as run (run.id)}
            {@const on = shown === run.id}
            <tr
              class={[on && 'on']}
              tabindex="0"
              aria-current={on ? 'true' : undefined}
              onclick={() => open(run)}
              onkeydown={(e) => onRowKey(e, run)}
            >
              <td>{timeOfDay(run.started_unix_ms)}</td>
              <td>
                <span class={['st', 'verdict', run.outcome === 'passed' && 'ok', (run.outcome === 'failed' || run.outcome === 'error') && 'err']}>
                  {t(`monitor-outcome-${run.outcome}`)}
                </span>
              </td>
              <td class="mono">{formatDuration(run.duration_us / 1000)}</td>
              <td class="mono">{formatNumber(run.passed)}</td>
              <td class="mono">{formatNumber(run.failed)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

<style>
  .title {
    display: block;
    font-size: var(--fs-note);
    margin-block-end: var(--s15);
  }
  .frame {
    border-radius: var(--r-sm);
    overflow: hidden;
    box-shadow: 0 0 0 var(--hairline) var(--sep);
  }
  /* On the selected row's accent fill the outcome reads in the row's own text colour. */
  tr.on .verdict {
    color: inherit;
  }
</style>
