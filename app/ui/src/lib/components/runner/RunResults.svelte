<script lang="ts">
  // The runner's results side: the toolbar (title and finish line, All / Failed, Export ▾, Run / Stop /
  // Run Again), the progress or summary bar, a banner when the run ended early, the table of iterations
  // with their requests (sending, not run, error states) and the detail card of the picked request.
  import { save } from '@tauri-apps/plugin-dialog';
  import { untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import type { ReportKind, RunItem, RunReport } from '../../bindings';
  import { currentLang, t, tCode } from '../../i18n';
  import { formatDuration } from '../../i18n/format';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import { run, runReady, runResults } from '../../stores/run';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Menu from '../../ui/Menu.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import { kindLook } from '../../ui/method';
  import { requestKindOf, workspace } from '../../stores/workspace';
  import RunDetail from './RunDetail.svelte';

  type Filter = 'all' | 'failed';
  type Row =
    | { kind: 'iteration'; index: number; data: string; ms: number | null; pass: number; total: number }
    | { kind: 'item'; iteration: number; index: number; item: RunItem }
    | { kind: 'sending' | 'not-run'; iteration: number; id: string; name: string; method: string };

  // The tree gives each request its kind (GraphQL, WebSocket, SSE badges); without it rows show methods.
  ipc.call('workspace_tree').then(workspace.adopt, () => undefined);
  const kindOf = (id: string) => requestKindOf($workspace.tree, id);

  let filter = $state<Filter>('all');
  /** Open iterations, by index. */
  const open = new SvelteSet<number>();
  let selected = $state<{ iteration: number; index: number } | null>(null);

  const report = $derived($runResults.report);
  const running = $derived($run.running);
  const iterations = $derived<{ index: number; items: RunItem[]; data?: Record<string, string>; duration_us?: number }[]>(
    report ? report.iterations : $runResults.live,
  );
  /** The warning of a request the run did not send (WebSocket, SSE): neither passed nor failed. */
  const skipWarning = (item: RunItem) => item.warnings.find((w) => w.code === 'run.kind_skipped');
  const notPassed = (item: RunItem) => item.outcome !== 'passed' && !skipWarning(item);
  const failedCount = $derived(iterations.reduce((n, it) => n + it.items.filter(notPassed).length, 0));
  const banner = $derived(!report ? null : report.error ? 'error' : report.cancelled ? 'cancelled' : report.stopped ? 'stopped' : null);
  const hasRows = $derived(running || iterations.length > 0);

  /** A new run or report: open the iteration of the first request that did not pass and pick it, else the last one. */
  function reset(r: RunReport | null) {
    open.clear();
    selected = null;
    if (!r) return;
    for (const it of r.iterations) {
      const index = it.items.findIndex(notPassed);
      if (index >= 0) {
        open.add(it.index);
        selected = { iteration: it.index, index };
        return;
      }
    }
    const last = r.iterations.at(-1);
    if (last) open.add(last.index);
  }

  const seq = $derived($runResults.seq);
  $effect(() => {
    const r = report;
    void seq;
    untrack(() => reset(r));
  });

  // The iteration being sent is open, so its request shows with its spinner.
  $effect(() => {
    const it = $runResults.sending?.iteration;
    if (it !== undefined) untrack(() => open.add(it));
  });

  const planned = (id: string) => $run.items.find((i) => i.id === id);

  const rows = $derived.by(() => {
    const out: Row[] = [];
    const failedOnly = filter === 'failed';
    const sending = $runResults.sending;
    const ended = !!report && (report.cancelled || report.stopped || !!report.error);
    const last = iterations.at(-1);
    for (const it of iterations) {
      const shown = it.items.map((item, index) => ({ item, index })).filter(({ item }) => !failedOnly || notPassed(item));
      if (failedOnly && shown.length === 0) continue;
      const tests = it.items.flatMap((i) => i.tests);
      out.push({
        kind: 'iteration',
        index: it.index,
        data: Object.entries(it.data ?? {})
          .map(([k, v]) => `${k} = ${v}`)
          .join(', '),
        ms: it.duration_us === undefined ? null : it.duration_us / 1000,
        pass: tests.filter((x) => x.passed).length,
        total: tests.length,
      });
      if (!open.has(it.index)) continue;
      for (const { item, index } of shown) out.push({ kind: 'item', iteration: it.index, index, item });
      if (failedOnly) continue;
      if (sending?.iteration === it.index) {
        out.push({ kind: 'sending', iteration: it.index, id: sending.request_id, name: sending.name, method: planned(sending.request_id)?.method ?? '' });
      }
      if (ended && it === last) {
        for (const id of report!.request_ids) {
          if (it.items.some((i) => i.request_id === id)) continue;
          const p = planned(id);
          out.push({ kind: 'not-run', iteration: it.index, id, name: p?.name ?? id, method: p?.method ?? '' });
        }
      }
    }
    return out;
  });

  const picked = $derived.by(() => {
    if (!selected) return null;
    const { iteration, index } = selected;
    const item = iterations.find((i) => i.index === iteration)?.items[index];
    return item ? { item, iteration } : null;
  });

  const summary = $derived.by(() => {
    if (!report) return null;
    const items = report.iterations.flatMap((i) => i.items);
    const avg = items.length ? items.reduce((n, i) => n + i.elapsed_us, 0) / items.length / 1000 : 0;
    const { tests, tests_passed, requests, passed } = report.totals;
    const share = tests > 0 ? tests_passed / tests : requests > 0 ? passed / requests : 1;
    return { avg: formatDuration(Math.round(avg)), percent: Math.round(share * 100) };
  });

  const finished = $derived(
    report
      ? t('runner-results-finished', {
          time: new Intl.DateTimeFormat(currentLang(), { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(
            new Date(report.finished_unix_ms),
          ),
          duration: formatDuration(report.duration_us / 1000),
          count: report.iteration_count,
        })
      : running
        ? t('runner-results-running')
        : '',
  );

  const runLabel = $derived(running ? t('runner-stop') : report ? t('runner-run-again') : t('runner-run'));

  function onRun() {
    if (running) void run.stop();
    else void run.start();
  }

  function toggle(index: number) {
    if (open.has(index)) open.delete(index);
    else open.add(index);
  }

  function onRowKey(e: KeyboardEvent, act: () => void) {
    if (e.key !== 'Enter' && e.key !== ' ') return;
    e.preventDefault();
    act();
  }

  const itemState = (item: RunItem) => (skipWarning(item) ? 'skipped' : item.outcome);
  const testCount = (item: RunItem) => `${item.tests.filter((x) => x.passed).length}/${item.tests.length}`;
  const ms = (us: number) => formatDuration(Math.round(us / 1000));

  // --- Export ▾: the kit menu under the button, one entry per report kind.
  let exportEl = $state<HTMLElement>();
  let exporting = $state(false);
  const exportItems = $derived([
    { id: 'junit' as ReportKind, label: t('runner-export-junit') },
    { id: 'json' as ReportKind, label: t('runner-export-json') },
    { id: 'html' as ReportKind, label: t('runner-export-html') },
  ]);
  const EXTENSION: Record<ReportKind, string> = { junit: 'xml', json: 'json', html: 'html' };

  async function exportAs(kind: ReportKind) {
    exporting = false;
    try {
      const name = await ipc.call('run_report_name', { kind });
      const path = await save({
        title: t('runner-export-save'),
        defaultPath: name,
        filters: [{ name: t(`runner-export-${kind}`), extensions: [EXTENSION[kind]] }],
      });
      if (!path) return;
      await ipc.call('run_export', { kind, path });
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
    <b>{report ? t('runner-results-title', { name: report.target.name }) : t('runner-title')}</b>
    {#if finished}<span>{finished}</span>{/if}
  </span>
  <span class="sp"></span>
  {#if hasRows}
    <Segmented
      bind:value={filter}
      label={t('runner-filter')}
      options={[
        { value: 'all', labelKey: 'runner-filter-all', testid: 'runner-filter-all' },
        { value: 'failed', labelKey: 'runner-filter-failed', testid: 'runner-filter-failed', count: failedCount },
      ]}
    />
    <span class="vsep"></span>
  {/if}
  <span class="export" bind:this={exportEl}>
    <button
      type="button"
      class="pop plain"
      data-testid="runner-export"
      disabled={!report || running}
      aria-haspopup="listbox"
      aria-expanded={exporting}
      onclick={() => (exporting = !exporting)}
    >
      {t('runner-export')}<span class="chev" aria-hidden="true"><Icon name="chevron-down" size={10} /></span>
    </button>
    {#if exporting}
      <div class="export-menu">
        <Menu inline items={exportItems} label={t('runner-export')} onpick={(item) => exportAs(item.id)} />
      </div>
    {/if}
  </span>
  <Button
    variant={running ? 'normal' : 'default'}
    testid="runner-run"
    data-state={running ? 'running' : 'idle'}
    disabled={running ? $run.switching !== null : !$runReady}
    onclick={onRun}
  >
    {#if !running}<Icon name="play" size={11} />{/if}{runLabel}
  </Button>
</header>

{#if running}
  <div class="bar">
    <span class="mono" data-testid="runner-progress">{t('runner-progress', { done: $runResults.done, total: $runResults.total })}</span>
    <span class="sp"></span>
    <progress class="meter" max={$runResults.total || 1} value={$runResults.done} aria-label={t('runner-progress-label')}></progress>
  </div>
{:else if report && summary}
  <div class="bar" data-testid="runner-summary">
    <span class="st ok">{t('runner-summary-passed', { count: report.totals.tests_passed })}</span>
    <span class="st err">{t('runner-summary-failed', { count: report.totals.tests_failed })}</span>
    <span class="cap">{t('runner-summary-avg', { duration: summary.avg })}</span>
    <span class="sp"></span>
    <span class="ratio" role="img" aria-label={t('runner-summary-ratio', { percent: summary.percent })}>
      <span class="ok" style:inline-size="{summary.percent}%"></span>
      <span class="err" style:inline-size="{100 - summary.percent}%"></span>
    </span>
  </div>
{/if}

{#if banner}
  <div class={['banner', banner]} data-testid="runner-banner" data-kind={banner} role="status">
    <Icon name={banner === 'cancelled' ? 'circle-alert' : 'triangle-alert'} size={14} />
    <span>{t(`runner-banner-${banner}`)}</span>
    {#if report?.error}<span class="why">{tCode(report.error.code, report.error.args)}</span>{/if}
  </div>
{/if}

<div class="scroll">
  {#if !hasRows}
    {#if !report}
      <Empty data-testid="runner-empty">{t('runner-empty')}</Empty>
    {/if}
  {:else if rows.length === 0 && filter === 'failed'}
    <Empty data-testid="runner-failed-empty">{t('runner-failed-empty')}</Empty>
  {:else}
    <table class="tbl results" data-table>
      <thead>
        <tr>
          <th class="cc"></th>
          <th>{t('runner-col-request')}</th>
          <th class="status">{t('runner-col-status')}</th>
          <th class="time">{t('runner-col-time')}</th>
          <th class="tests">{t('runner-col-tests')}</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as row (row.kind === 'iteration' ? `i${row.index}` : row.kind === 'item' ? `r${row.iteration}-${row.index}` : `${row.kind}${row.iteration}-${row.id}`)}
          {#if row.kind === 'iteration'}
            <tr
              class="iter"
              data-testid="runner-iteration-row"
              data-index={row.index}
              tabindex="0"
              aria-expanded={open.has(row.index)}
              onclick={() => toggle(row.index)}
              onkeydown={(e) => onRowKey(e, () => toggle(row.index))}
            >
              <td class="cc dim"><Icon name={open.has(row.index) ? 'chevron-down' : 'chevron-right'} size={12} /></td>
              <td><b>{t('runner-iteration', { number: row.index + 1 })}</b> <span class="dim">{row.data}</span></td>
              <td></td>
              <td class="mono">{row.ms === null ? '' : formatDuration(row.ms)}</td>
              <td class={['mono', row.pass < row.total ? 'bad' : 'good']}>{row.total ? `${row.pass}/${row.total}` : ''}</td>
            </tr>
          {:else if row.kind === 'item'}
            {@const item = row.item}
            {@const on = selected?.iteration === row.iteration && selected.index === row.index}
            {@const skip = skipWarning(item)}
            <tr
              class={['req', on && 'on', skip && 'skipped']}
              data-testid="runner-item-row"
              data-state={itemState(item)}
              tabindex="0"
              aria-selected={on}
              onclick={() => (selected = { iteration: row.iteration, index: row.index })}
              onkeydown={(e) => onRowKey(e, () => (selected = { iteration: row.iteration, index: row.index }))}
            >
              {#if skip}
                <td class="cc"><span class="mark" role="img" aria-label={t('runner-item-skipped')}></span></td>
              {:else}
                <td class={['cc', item.outcome === 'passed' ? 'good' : 'bad']}>
                  <span class="mark" role="img" aria-label={t(`runner-item-${item.outcome}`)}
                    ><Icon name={item.outcome === 'passed' ? 'check' : 'x'} size={12} /></span
                  >
                </td>
              {/if}
              <td class="name">{#if on}<span class="verb">{kindLook(kindOf(item.request_id), item.method).short}</span>{:else}<MethodBadge
                  method={item.method}
                  kind={kindOf(item.request_id)}
                />{/if} {item.name}</td>
              {#if skip}
                {@const why = tCode(skip.code, skip.args)}
                <td title={why}>{why}</td>
              {:else if item.error}
                {@const why = tCode(item.error.code, item.error.args)}
                <td class="why" title={why}>{why}</td>
              {:else}
                <td class="mono">{item.status ?? ''}</td>
              {/if}
              <td class="mono">{ms(item.elapsed_us)}</td>
              <td class="mono">{testCount(item)}</td>
            </tr>
          {:else}
            <tr class={['req', row.kind]} data-testid="runner-item-row" data-state={row.kind === 'sending' ? 'running' : 'not-run'}>
              <td class="cc">
                {#if row.kind === 'sending'}<span class="spin" data-testid="runner-spinner" role="img" aria-label={t('runner-item-sending')}></span>{/if}
              </td>
              <td class="name">{#if row.method}<MethodBadge method={row.method} kind={kindOf(row.id)} />{/if} {row.name}</td>
              <td class="dim">{row.kind === 'not-run' ? t('runner-item-not-run') : ''}</td>
              <td></td>
              <td></td>
            </tr>
          {/if}
        {/each}
      </tbody>
    </table>
    {#if picked}
      <RunDetail item={picked.item} iteration={picked.iteration} />
    {/if}
  {/if}
</div>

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
  .bar {
    block-size: calc(var(--s5) * 2);
    gap: var(--s4);
  }
  .meter {
    inline-size: calc(var(--s5) * 13);
    block-size: calc(var(--s1) * 1.5);
    accent-color: var(--accent);
  }
  .ratio {
    display: flex;
    inline-size: calc(var(--s5) * 13);
    max-inline-size: 30%;
    block-size: calc(var(--s1) * 1.5);
    border-radius: var(--r-pill);
    background: var(--fill-2);
    overflow: hidden;
  }
  .ratio .ok {
    background: var(--ok);
  }
  .ratio .err {
    background: var(--err);
  }
  .banner {
    display: flex;
    align-items: center;
    gap: var(--s2);
    padding: var(--s2) var(--s3);
    font-size: var(--fs-small);
    color: var(--fg);
    background: var(--bg-2);
    border-block-end: var(--hairline) solid var(--sep);
  }
  .banner.error,
  .banner.stopped {
    color: var(--err);
  }
  .banner .why {
    color: var(--fg-2);
  }
  .scroll {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
  }
  .results .status,
  .results .tests {
    inline-size: calc(var(--s5) * 3.5);
  }
  .results .time {
    inline-size: calc(var(--s5) * 4);
  }
  .iter b {
    font-weight: var(--fw-semibold);
  }
  tr.iter,
  tr.req:not(.not-run):not(.sending) {
    cursor: default;
  }
  tr:focus-visible td {
    box-shadow: var(--sh-sel-mark);
  }
  .name {
    padding-inline-start: calc(var(--s1) * 6);
  }
  .mark {
    display: inline-flex;
    vertical-align: middle;
  }
  .verb {
    font-family: var(--mono);
    font-size: var(--fs-micro);
    font-weight: var(--fw-semibold);
    letter-spacing: var(--ls-meth);
  }
  .good {
    color: var(--ok);
  }
  .bad {
    color: var(--err);
  }
  tr.on .good,
  tr.on .bad {
    color: var(--fg-on-accent);
  }
  .why {
    color: var(--err);
  }
  tr.on .why {
    color: var(--fg-on-accent);
  }
  tr.not-run td,
  tr.skipped:not(.on) td {
    color: var(--fg-2);
  }
  .spin {
    display: inline-block;
    inline-size: calc(var(--s1) * 2.5);
    block-size: calc(var(--s1) * 2.5);
    border-radius: var(--r-pill);
    border: calc(var(--hairline) * 2) solid var(--fill-2);
    border-block-start-color: var(--accent);
    animation: spin calc(var(--normal) * 4) linear infinite;
    vertical-align: middle;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
