<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { Appearance, LoadTestOpen, ThemeCatalog } from './lib/bindings';
  import LatencyCard from './lib/components/loadtest/LatencyCard.svelte';
  import LoadSetupBar from './lib/components/loadtest/LoadSetupBar.svelte';
  import LoadSidebar from './lib/components/loadtest/LoadSidebar.svelte';
  import LoadStats from './lib/components/loadtest/LoadStats.svelte';
  import LoadToolbar from './lib/components/loadtest/LoadToolbar.svelte';
  import SaveLoadTestSheet from './lib/components/loadtest/SaveLoadTestSheet.svelte';
  import MonitorRuns from './lib/components/monitors/MonitorRuns.svelte';
  import MonitorsTable from './lib/components/monitors/MonitorsTable.svelte';
  import RunRecordView from './lib/components/monitors/RunRecordView.svelte';
  import { lang, t } from './lib/i18n';
  import { errorInfo, ipc, listenWindow } from './lib/ipc';
  import { startMonitorAlerts } from './lib/monitor-alerts';
  import { loadFigures, loadResults, loadtest, parseTarget } from './lib/stores/loadtest';
  import { followMonitorRuns, monitorView } from './lib/stores/monitors';
  import { notify } from './lib/stores/notify';
  import { settings } from './lib/stores/settings';
  import { APPEARANCE_CHANGED, applyPlatform, revealWindow } from './lib/styles/appearance';
  import { THEMES_CHANGED, windowLook } from './lib/styles/window-look';
  import Empty from './lib/ui/Empty.svelte';
  import ErrorCard from './lib/ui/ErrorCard.svelte';

  // The load test window (`?view=loadtest&section=load|monitors[&target=…][&monitor=…][&run=…]`), bound
  // to its workspace's engine: saved tests, monitors and reports in the sidebar; the toolbar, the
  // setup bar and the results (stats and latency chart) beside it, then the monitors table; the
  // Monitors section shows the table, the runs of the chosen monitor and the run chosen there.
  // `loadtest://open` (asked for again from the main window, or Show Run of a failed monitor) switches
  // target or section, a run of the Monitors section opening that run; `workspace://changed`,
  // `settings://changed` and `monitor://ran` reload what they affect.
  const look = windowLook(document.documentElement);
  // The save sheet is mounted beside the window, not in the sidebar: the sidebar's backdrop filter
  // would make it the containing block of the sheet's fixed overlay.
  let saving = $state(false);

  /** app_info → settings_get (theme, language) → platform class → system accent → show the hidden window. */
  async function boot(): Promise<void> {
    try {
      const info = await ipc.call('app_info');
      try {
        await settings.load(info.system_locale);
      } catch (e) {
        notify.error(errorInfo(e));
      }
      if (info.settings_error) notify.error(info.settings_error);
      applyPlatform(document.documentElement, info.platform);
      look.appearance(info.appearance ?? null);
      look.theme(info.color_theme);
    } catch (e) {
      notify.error(errorInfo(e));
    }
    await tick();
    void revealWindow();
  }

  function fromUrl(): LoadTestOpen {
    const params = new URLSearchParams(window.location.search);
    return {
      target: params.has('target') ? parseTarget(params.get('target')) : null,
      section: params.get('section') === 'monitors' ? 'monitors' : 'load',
      monitor_id: params.get('monitor'),
      run_id: params.get('run'),
    };
  }

  /** A run asked for in the Monitors section opens in the run view, not as the load results. */
  async function show(open: LoadTestOpen, opening: (open: LoadTestOpen) => Promise<void>): Promise<void> {
    const monitorRun = open.section === 'monitors' && open.monitor_id && open.run_id ? { monitor: open.monitor_id, run: open.run_id } : null;
    await opening(monitorRun ? { ...open, run_id: null } : open);
    if (monitorRun) await monitorView.openRecord(monitorRun.monitor, monitorRun.run);
  }

  onMount(() => {
    let destroyed = false;
    const stops: (() => void)[] = [];
    const keep = (stop: () => void) => (destroyed ? stop() : stops.push(stop));
    void ipc.listen<Appearance>(APPEARANCE_CHANGED, look.appearance).then(keep);
    void ipc.listen<ThemeCatalog>(THEMES_CHANGED, (c) => look.theme(c.active)).then(keep);
    void listenWindow('workspace://changed', () => void loadtest.refresh()).then(keep);
    void listenWindow<LoadTestOpen>('loadtest://open', (open) => void show(open, loadtest.reopen)).then(keep);
    void ipc.listen('settings://changed', () => void loadtest.settingsChanged()).then(keep);
    void followMonitorRuns().then(keep);
    void startMonitorAlerts().then(keep);
    void show(fromUrl(), loadtest.open);
    void boot();
    return () => {
      destroyed = true;
      for (const stop of stops) stop();
    };
  });

  $effect(() => look.settings($settings));

  $effect(() => {
    document.documentElement.lang = $lang;
  });

  const report = $derived($loadResults.report);
  const axis = $derived($loadResults.axis);
  const spanMs = $derived(report?.config.duration_ms ?? axis?.x_ticks.at(-1)?.at_ms ?? 0);
  const ran = $derived($loadtest.running || report !== null || $loadResults.buckets.length > 0);

  const chosenId = $derived($loadtest.section === 'monitors' ? $loadtest.monitorId : null);
  const chosen = $derived($loadtest.monitors.find((m) => m.monitor.id === chosenId) ?? null);
  $effect(() => void monitorView.loadRuns(chosenId));
</script>

<div class="loadtest-window">
  <aside class="side" aria-label={t('loadtest-sidebar')}>
    <div class="side-top" data-tauri-drag-region></div>
    <LoadSidebar onsave={() => (saving = true)} />
  </aside>
  <main class="content" aria-label={t('loadtest-window')}>
    <LoadToolbar {spanMs} />
    <LoadSetupBar />
    <div class="results">
      {#if $loadtest.section === 'monitors'}
        <MonitorsTable />
        {#if chosen}
          <MonitorRuns monitor={chosen} />
        {/if}
        {#if $monitorView.record}
          <RunRecordView record={$monitorView.record} />
        {/if}
      {:else}
        {#if !ran}
          <Empty data-testid="loadtest-empty">{t('loadtest-empty')}</Empty>
        {:else}
          {#if $loadFigures}
            <LoadStats figures={$loadFigures} />
          {/if}
          {#if axis && $loadFigures}
            <LatencyCard buckets={$loadResults.buckets} {axis} {spanMs} figures={$loadFigures} />
          {/if}
        {/if}
        <MonitorsTable />
      {/if}
    </div>
  </main>
</div>

{#if saving}
  <SaveLoadTestSheet onclose={() => (saving = false)} />
{/if}

<ErrorCard />

<style>
  .loadtest-window {
    display: flex;
    block-size: 100vh;
    background: var(--bg-app);
  }
  .side {
    flex: 0 0 calc(var(--s5) * 12);
    min-inline-size: 0;
    display: flex;
    flex-direction: column;
  }
  .content {
    flex: 1;
    min-inline-size: 0;
    display: flex;
    flex-direction: column;
  }
  .results {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
    padding: var(--s4);
    display: flex;
    flex-direction: column;
    gap: calc(var(--s1) * 3.5);
  }
</style>
