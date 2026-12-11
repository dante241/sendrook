<script lang="ts">
  import { onDestroy, onMount, type Snippet } from 'svelte';
  import type { DiffKind, ExampleSummary_Serialize, HistorySummary_Serialize, ResponseRef, ResponseView_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import { settings } from '../../stores/settings';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import { DiffCore } from './diff-core.svelte';
  import { historyLabel } from './history-label';
  import VirtualLines from './VirtualLines.svelte';

  // Line diff of this response against the tab's previous response, a saved example or a stored send of
  // the request, computed by the engine (see `DiffCore`). The control sits in the body toolbar and the
  // diff opens above the body, so `children` receives both parts. Showing the control the first time
  // picks a baseline: the previous response, else the newest stored send (never the send shown, which
  // `history_id` names), else none.
  let {
    view,
    requestId,
    children,
  }: {
    view: ResponseView_Serialize;
    requestId: string;
    /** Renders the body with the compare control (in its toolbar) and the diff panel (above it). */
    children: Snippet<[control: Snippet, panel: Snippet]>;
  } = $props();

  /** Stored sends listed when settings are not loaded yet. */
  const PER_REQUEST = 10;
  const MARK: Record<DiffKind, string> = { equal: ' ', insert: '+', delete: '-' };
  /** History errors that only mean history is off; the comparison then offers no stored sends. */
  const HISTORY_OFF = new Set(['history.unavailable', 'history.too_new']);

  const core = new DiffCore();
  let examples = $state<ExampleSummary_Serialize[]>([]);
  let history = $state<HistorySummary_Serialize[]>([]);
  /** Stored sends being read, started when the control is first shown. */
  let historyLoad: Promise<void> | null = null;
  /** `''` (no comparison), `previous`, `example:<id>` or `history:<id>`. */
  let choice = $state('');
  /** Set once a baseline was chosen, by default or by the user. */
  let chosen = false;

  const current = $derived<ResponseRef>({ type: 'snapshot', id: view.snapshot_id });
  const choices = $derived([
    { value: '', label: t('viewer-compare-none') },
    { value: 'previous', label: t('viewer-compare-previous'), disabled: !view.previous_snapshot_id },
    ...examples.map((e) => ({ value: `example:${e.id}`, label: t('viewer-compare-example', { name: e.name }) })),
    ...history.map((h) => ({ value: `history:${h.id}`, label: historyLabel(h) })),
  ]);

  onMount(async () => {
    if (!requestId) return;
    try {
      const self = view.source.type === 'example' ? view.source.example_id : null;
      examples = (await ipc.call('example_list', { requestId })).filter((e) => e.id !== self);
    } catch (e) {
      notify.error(errorInfo(e));
    }
  });

  async function loadHistory() {
    if (!requestId) return;
    const self = view.history_id ?? (view.source.type === 'history' ? view.source.history_id : null);
    const limit = $settings?.history?.per_request ?? PER_REQUEST;
    try {
      const page = await ipc.call('history_list', { query: { text: null, request_id: requestId, before: null, limit } });
      history = page.entries.filter((h) => h.id !== self && h.outcome === 'completed');
    } catch (e) {
      const info = errorInfo(e);
      if (!HISTORY_OFF.has(info.code)) notify.error(info);
    }
  }

  /** The control is shown: read the stored sends once, then pick the default baseline unless one was chosen. */
  function shown(_: HTMLElement) {
    historyLoad ??= loadHistory();
    void historyLoad.then(() => {
      if (chosen) return;
      const fallback = view.previous_snapshot_id ? 'previous' : history[0] ? `history:${history[0].id}` : '';
      if (fallback) void compare(fallback);
    });
  }

  function baselineOf(value: string): ResponseRef | null {
    if (value === 'previous') return view.previous_snapshot_id ? { type: 'snapshot', id: view.previous_snapshot_id } : null;
    if (value.startsWith('example:')) return { type: 'example', id: value.slice('example:'.length) };
    if (value.startsWith('history:')) return { type: 'history', id: value.slice('history:'.length) };
    return null;
  }

  async function compare(value: string) {
    chosen = true;
    choice = value;
    const baseline = baselineOf(value);
    if (!baseline) {
      core.clear();
      return;
    }
    const done = await core.run(current, baseline);
    // Cancelled: the comparison shown before (if any) stays.
    if (!done && !core.diff) choice = '';
  }

  onDestroy(() => core.destroy());
</script>

{#snippet diffRow(i: number)}
  {@const row = core.diff?.pages.get(i)}
  {#if row === undefined}<span class="pending">…</span>{:else}<span
      class="dl"
      data-testid="diff-row"
      data-kind={row.kind}
      data-old-line={row.old_line ?? undefined}
      data-new-line={row.new_line ?? undefined}
      ><span class="num">{row.old_line ?? ''}</span><span class="num">{row.new_line ?? ''}</span
      ><span class="mark">{MARK[row.kind]}</span><span class="text">{row.text}</span></span
    >{/if}
{/snippet}

{#snippet control()}
  <!-- Without a previous response its choice stays listed but disabled; the tooltip says why. -->
  <span class="ctl" use:shown>
    <PopUp
      size="sm"
      testid="resp-compare-with"
      aria-label={t('viewer-compare')}
      title={view.previous_snapshot_id ? undefined : t('viewer-compare-previous-none')}
      value={choice}
      options={choices}
      onchange={compare}
    />
    {#if core.running}
      <span class="status" aria-live="polite">{t('viewer-transform-running')}</span>
      <Button variant="plain" size="sm" testid="resp-transform-cancel" onclick={() => core.cancel()}>{t('viewer-transform-cancel')}</Button>
    {:else if core.diff && !core.empty}
      {#if core.counts}
        <span
          class="status"
          data-testid="diff-summary"
          title={t('viewer-diff-summary', { added: core.counts.added, removed: core.counts.removed })}
        >
          <span class="ins">{t('viewer-diff-added', { count: core.counts.added })}</span>
          <span class="del">{t('viewer-diff-removed', { count: core.counts.removed })}</span>
        </span>
      {:else}
        <span class="status" aria-live="polite">{t('viewer-diff-counting')}</span>
      {/if}
    {/if}
  </span>
{/snippet}

{#snippet panel()}
  {#if core.error !== null}
    <p class="error" role="alert">{core.error}</p>
  {:else if core.diff}
    {@const diff = core.diff}
    <section class="diff" data-testid="diff-view" data-selectable aria-label={t('viewer-diff')}>
      {#if core.empty}
        <Empty data-testid="diff-empty">{t('viewer-diff-empty')}</Empty>
      {:else}
        {#key diff}
          <VirtualLines total={diff.total} numbers={false} row={diffRow} onrange={(s, e) => diff.pages.ensure(s, e)} />
        {/key}
      {/if}
    </section>
  {/if}
{/snippet}

{@render children(control, panel)}

<style>
  /* The control's parts sit in the toolbar as if it were not wrapped. */
  .ctl {
    display: contents;
  }
  .status {
    flex: none;
    color: var(--fg-2);
    font-size: var(--fs-chrome);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  /* The counts wear the same tint as the rows they count. */
  .status .ins,
  .status .del {
    padding-inline: var(--s1);
    border-radius: var(--r-xs);
    color: var(--fg);
  }
  .status .ins {
    background: var(--diff-ins);
  }
  .status .del {
    background: var(--diff-del);
  }
  .error {
    margin: 0;
    padding: var(--s15) var(--s3);
    border-block-end: var(--hairline) solid var(--sep);
    color: var(--err);
    font-size: var(--fs-chrome);
    overflow-wrap: anywhere;
  }
  .diff {
    flex: 1 1 0;
    min-block-size: 0;
    border-block-end: var(--hairline) solid var(--sep);
  }
  /* `dl`, not `row`: the global sidebar `.row` would size a diff line as a 30 px list row; the line keeps the
     code view's `--row-line` (VirtualLines' ROW). */
  .dl {
    display: flex;
  }
  .dl[data-kind='insert'] {
    background: var(--diff-ins);
  }
  .dl[data-kind='delete'] {
    background: var(--diff-del);
  }
  .num {
    flex-shrink: 0;
    min-inline-size: calc(var(--s8) * 2);
    padding-inline: var(--s2) var(--s1);
    color: var(--fg-2);
    text-align: end;
    user-select: none;
    -webkit-user-select: none;
    font-variant-numeric: tabular-nums;
  }
  .mark {
    flex-shrink: 0;
    inline-size: var(--s4);
    text-align: center;
    font-weight: var(--fw-semibold);
  }
  .text {
    flex: 1;
    padding-inline-end: var(--s4);
  }
  .pending {
    color: var(--fg-2);
  }
</style>
