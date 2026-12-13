<script lang="ts">
  // The load test toolbar: the saved test's (or target's) name, a line under it with the target,
  // environment and run state (`running m:ss / m:ss`, `finished HH:MM`, `stopped HH:MM`), Export ▾
  // (HTML report, JSON results) and Start, which turns into Stop while the test runs.
  import { save } from '@tauri-apps/plugin-dialog';
  import type { ReportKind, RunTargetInfo } from '../../bindings';
  import { currentLang, t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { chosenTest, clock, loadResults, loadtest, NO_ENV, startLoad, stopLoad } from '../../stores/loadtest';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Menu from '../../ui/Menu.svelte';

  let { spanMs }: { spanMs: number } = $props();

  const report = $derived($loadResults.report);
  const running = $derived($loadtest.running);

  const targetLabel = (target: RunTargetInfo) => t(`loadtest-target-${target.kind}`, { name: target.name });
  const time = (unixMs: number) =>
    new Intl.DateTimeFormat(currentLang(), { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(new Date(unixMs));

  const title = $derived($chosenTest?.name ?? report?.target.name ?? $loadtest.targetInfo?.name ?? t('loadtest-title'));
  const envName = $derived($loadtest.environments.find((e) => e.id === $loadtest.environment)?.name ?? null);

  const subtitle = $derived.by(() => {
    if (running) return t('loadtest-running', { elapsed: clock($loadResults.elapsedMs), duration: clock(spanMs) });
    if (report) {
      const state = report.cancelled ? 'stopped' : 'finished';
      const args = { target: targetLabel(report.target), time: time(report.finished_unix_ms) };
      return report.environment
        ? t(`loadtest-subtitle-${state}`, { ...args, environment: report.environment })
        : t(`loadtest-subtitle-${state}-noenv`, args);
    }
    const target = $loadtest.targetInfo;
    if (!target) return '';
    return envName && $loadtest.environment !== NO_ENV
      ? t('loadtest-subtitle', { target: targetLabel(target), environment: envName })
      : targetLabel(target);
  });

  // --- Export ▾: the kit menu under the button, one entry per report kind.
  let exportEl = $state<HTMLElement>();
  let exporting = $state(false);
  const exportItems = $derived([
    { id: 'html' as ReportKind, label: t('loadtest-export-html'), testid: 'loadtest-export-html' },
    { id: 'json' as ReportKind, label: t('loadtest-export-json'), testid: 'loadtest-export-json' },
  ]);

  async function exportAs(kind: ReportKind) {
    exporting = false;
    try {
      const name = await ipc.call('load_report_name', { kind });
      const path = await save({
        title: t('loadtest-export-save'),
        defaultPath: name,
        filters: [{ name: t(`loadtest-export-${kind}`), extensions: [kind] }],
      });
      if (!path) return;
      await ipc.call('load_export', { kind, path });
      if (kind === 'html') void loadtest.reloadReports();
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  function onWindowPointer(e: PointerEvent) {
    if (exporting && !exportEl?.contains(e.target as Node)) exporting = false;
  }

  function onWindowKey(e: KeyboardEvent) {
    if (exporting && e.key === 'Escape') exporting = false;
  }
</script>

<svelte:window onpointerdown={onWindowPointer} onkeydown={onWindowKey} />

<header class="tbar" data-tauri-drag-region>
  <span class="title">
    <b>{title}</b>
    {#if subtitle}<span>{subtitle}</span>{/if}
  </span>
  <span class="sp"></span>
  <span class="export" bind:this={exportEl}>
    <button
      type="button"
      class="pop plain"
      data-testid="loadtest-export"
      disabled={!report || running}
      aria-haspopup="listbox"
      aria-expanded={exporting}
      onclick={() => (exporting = !exporting)}
    >
      {t('loadtest-export')}<span class="chev" aria-hidden="true"><Icon name="chevron-down" size={10} /></span>
    </button>
    {#if exporting}
      <div class="export-menu">
        <Menu inline items={exportItems} label={t('loadtest-export')} onpick={(item) => exportAs(item.id)} />
      </div>
    {/if}
  </span>
  {#if running}
    <Button variant="danger" testid="loadtest-stop" onclick={() => void stopLoad()}>{t('loadtest-stop')}</Button>
  {:else}
    <Button variant="default" testid="loadtest-start" onclick={() => void startLoad()}>
      <Icon name="play" size={11} />{t('loadtest-start')}
    </Button>
  {/if}
</header>

<style>
  .export {
    position: relative;
    display: flex;
  }
  .export-menu {
    position: absolute;
    inset-block-start: 100%;
    inset-inline-end: 0;
    z-index: var(--z-menu);
    margin-block-start: var(--s05);
  }
</style>
