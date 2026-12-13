<script lang="ts">
  // The load test window's sidebar: saved load tests (choose one to fill the setup, Delete from the
  // row's context menu, Save… names the current setup), the workspace's monitors with the colour of
  // their last run, and the HTML reports exported into `sendrook-reports/`, opened in the default app.
  import type { MonitorStatus_Serialize } from '../../bindings';
  import { currentLang, t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { openContextMenu } from '../../native-menu';
  import { loadtest } from '../../stores/loadtest';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import SaveLoadTestSheet from './SaveLoadTestSheet.svelte';

  let saving = $state(false);

  const DOT = { passed: 'env-green', failed: 'env-red', error: 'env-red', cancelled: 'env-gray' } as const;

  /** Short schedule beside a monitor: the interval, or the next run time of a cron schedule. */
  function when(m: MonitorStatus_Serialize): string {
    const s = m.monitor.schedule;
    if (s.kind === 'interval') return t('loadtest-monitor-every', { minutes: s.minutes });
    if (m.next_unix_ms === null) return '';
    return new Intl.DateTimeFormat(currentLang(), { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(
      new Date(m.next_unix_ms),
    );
  }

  function testMenu(e: MouseEvent, id: string) {
    void openContextMenu(e, [{ id: 'loadtest-test-delete', label: t('loadtest-tests-delete'), action: () => loadtest.remove(id) }]);
  }

  async function openReport(name: string) {
    try {
      await ipc.call('load_report_open', { name });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }
</script>

<nav class="lists" aria-label={t('loadtest-sidebar')}>
  <section data-testid="loadtest-sidebar-tests">
    <div class="sec">
      <span class="grow">{t('loadtest-sidebar-tests')}</span>
      <span class="save">
        <Button variant="icon" size="sm" title={t('loadtest-save')} onclick={() => (saving = true)}><Icon name="plus" size={12} /></Button>
      </span>
    </div>
    {#each $loadtest.tests as test (test.id)}
      {@const on = $loadtest.section === 'load' && $loadtest.selected === test.id}
      <button
        type="button"
        class={['row', on && 'on']}
        aria-current={$loadtest.selected === test.id ? 'true' : undefined}
        disabled={$loadtest.running}
        onclick={() => loadtest.choose(test.id)}
        oncontextmenu={(e) => testMenu(e, test.id)}
      >
        {#if on}
          <Icon name="chart-line" size={15} />
        {:else}
          <span class="tile" aria-hidden="true"><Icon name="chart-line" size={15} /></span>
        {/if}
        <span class="txt">{test.name}</span>
      </button>
    {/each}
  </section>
  <section data-testid="loadtest-sidebar-monitors">
    <div class="sec">{t('loadtest-sidebar-monitors')}</div>
    {#each $loadtest.monitors as m (m.monitor.id)}
      <button
        type="button"
        class={['row', $loadtest.section === 'monitors' && $loadtest.monitorId === m.monitor.id && 'on']}
        onclick={() => loadtest.setSection('monitors', m.monitor.id)}
      >
        <span class={['dotc', m.last ? DOT[m.last.outcome] : 'env-gray']} aria-hidden="true"></span>
        <span class="txt">{m.monitor.name}</span>
        <span class="dim">{when(m)}</span>
      </button>
    {/each}
  </section>
  <section data-testid="loadtest-sidebar-reports">
    <div class="sec">{t('loadtest-sidebar-reports')}</div>
    {#each $loadtest.reports as report (report.name)}
      <button type="button" class="row" title={report.name} onclick={() => void openReport(report.name)}>
        <span class="tile" aria-hidden="true"><Icon name="file-text" size={15} /></span><span class="txt">{report.name}</span>
      </button>
    {/each}
  </section>
</nav>

{#if saving}
  <SaveLoadTestSheet onclose={() => (saving = false)} />
{/if}

<style>
  .lists {
    flex: 1;
    min-block-size: 0;
    overflow-y: auto;
    padding: 0 calc(var(--s1) * 2.5) var(--s2);
  }
  .grow {
    flex: 1;
    min-inline-size: 0;
  }
  /* The Save… button overhangs its heading line, so the heading stands as tall as the others. */
  .save {
    display: flex;
    margin-block: calc(var(--s1) * -1.25);
  }
  .row {
    border: 0;
    background: transparent;
    font: inherit;
    text-align: start;
  }
  /* The artboard's selection: a solid accent row with on-accent text, its icon without a tile. */
  .row.on {
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  .txt {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
