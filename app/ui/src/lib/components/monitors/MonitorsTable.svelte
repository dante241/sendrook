<script lang="ts">
  // The workspace's monitors: what each runs, its schedule, its last run, the next one and whether it
  // notifies. Choosing a row shows its runs; Edit in the row's context menu and New Monitor… open the
  // monitor sheet.
  import type { MonitorStatus_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { openContextMenu } from '../../native-menu';
  import { loadtest } from '../../stores/loadtest';
  import { timeOfDay } from '../../stores/monitors';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import MonitorSheet from './MonitorSheet.svelte';

  /** The monitor in the sheet: `new` for New Monitor…, else the one edited. */
  let editing = $state<MonitorStatus_Serialize | 'new' | null>(null);

  const chosen = $derived($loadtest.section === 'monitors' ? $loadtest.monitorId : null);

  function runs(m: MonitorStatus_Serialize): string {
    const environment = m.monitor.environment;
    return environment ? t('monitor-runs-target', { target: m.target_label, environment }) : m.target_label;
  }

  function choose(m: MonitorStatus_Serialize) {
    loadtest.setSection('monitors', m.monitor.id);
  }

  function onRowKey(e: KeyboardEvent, m: MonitorStatus_Serialize) {
    if (e.key !== 'Enter' && e.key !== ' ') return;
    e.preventDefault();
    choose(m);
  }

  function rowMenu(e: MouseEvent, m: MonitorStatus_Serialize) {
    void openContextMenu(e, [
      {
        id: 'monitor-edit',
        label: t('monitor-menu-edit'),
        action: () => {
          editing = m;
        },
      },
    ]);
  }
</script>

<section class="monitors" aria-labelledby="monitors-title">
  <div class="head">
    <b id="monitors-title" class="grow">{t('monitor-section-title')}</b>
    <span class="cap">{t('monitor-section-caption')}</span>
    <Button testid="monitor-new" onclick={() => (editing = 'new')}>{t('monitor-new')}</Button>
  </div>
  {#if $loadtest.monitors.length === 0}
    <Empty>{t('monitor-empty')}</Empty>
  {:else}
    <div class="frame">
      <table class="tbl" data-table data-testid="monitor-table">
        <thead>
          <tr>
            <th>{t('monitor-col-monitor')}</th>
            <th>{t('monitor-col-runs')}</th>
            <th>{t('monitor-col-schedule')}</th>
            <th>{t('monitor-col-last')}</th>
            <th>{t('monitor-col-next')}</th>
            <th>{t('monitor-col-notify')}</th>
          </tr>
        </thead>
        <tbody>
          {#each $loadtest.monitors as m (m.monitor.id)}
            {@const on = chosen === m.monitor.id}
            {@const schedule = m.monitor.schedule}
            <tr
              class={[on && 'on']}
              tabindex="0"
              aria-current={on ? 'true' : undefined}
              onclick={() => choose(m)}
              onkeydown={(e) => onRowKey(e, m)}
              oncontextmenu={(e) => rowMenu(e, m)}
            >
              <td>{m.monitor.name}</td>
              <td>{runs(m)}</td>
              {#if schedule.kind === 'cron'}
                <td class="mono">{schedule.expr}</td>
              {:else}
                <td>{t('monitor-schedule-every', { minutes: schedule.minutes })}</td>
              {/if}
              <td>
                {#if !m.last}
                  <span class="dim">{t('monitor-last-never')}</span>
                {:else if m.last.outcome === 'passed'}
                  <span class="st ok verdict">{t('monitor-last-passed')}</span>
                {:else if m.last.outcome === 'cancelled'}
                  <span class="dim">{t('monitor-last-cancelled')}</span>
                {:else}
                  <span class="st err verdict">{t('monitor-last-failed', { time: timeOfDay(m.last.started_unix_ms) })}</span>
                {/if}
              </td>
              <td class="dim">{m.next_unix_ms === null ? '' : timeOfDay(m.next_unix_ms)}</td>
              <td class="dim">{t(m.monitor.notify ? 'monitor-notify-on' : 'monitor-notify-off')}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

{#if editing}
  <MonitorSheet monitor={editing === 'new' ? null : editing.monitor} onclose={() => (editing = null)} />
{/if}

<style>
  .head {
    display: flex;
    align-items: center;
    gap: var(--s2);
    margin-block-end: var(--s15);
  }
  .grow {
    flex: 1;
    min-inline-size: 0;
    font-size: var(--fs-note);
  }
  .head .cap {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .frame {
    border-radius: var(--r-sm);
    overflow: hidden;
    box-shadow: 0 0 0 var(--hairline) var(--sep);
  }
  /* On the selected row's accent fill the last run reads in the row's own text colour. */
  tr.on .verdict {
    color: inherit;
  }
</style>
