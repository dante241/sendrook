<script lang="ts">
  import { onDestroy, onMount, type Snippet } from 'svelte';
  import type { DiffKind, DiffRow_Serialize, ExampleSummary_Serialize, ResponseRef, ResponseView_Serialize } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { toasts } from '../../stores/toasts';
  import EmptyState from '../common/EmptyState.svelte';
  import { Pages } from './pages.svelte';
  import { createTransformRunner } from './response-tools';
  import VirtualLines from './VirtualLines.svelte';

  // Line diff of this response against the tab's previous response or a saved example of the request,
  // computed by the engine and read in pages. The added/removed counts are read in the background,
  // page by page, and shown once complete; rows render as soon as their page arrives. The control sits in
  // the body toolbar and the diff opens above the body, so `children` receives both parts.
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

  const PAGE_ROWS = 200;
  /** Largest page `response_diff_page` returns. */
  const COUNT_ROWS = 1000;
  const MARK: Record<DiffKind, string> = { equal: ' ', insert: '+', delete: '-' };

  const runner = createTransformRunner();
  let examples = $state<ExampleSummary_Serialize[]>([]);
  /** `''` (no comparison), `previous` or `example:<id>`. */
  let choice = $state('');
  let running = $state(false);
  let error = $state<string | null>(null);
  let diff = $state<{ document: string; total: number; pages: Pages<DiffRow_Serialize> } | null>(null);
  let counts = $state<{ added: number; removed: number } | null>(null);
  /** Number of the latest compare; an older compare's outcome and counting are dropped. */
  let seq = 0;

  const current = $derived<ResponseRef>({ type: 'snapshot', id: view.snapshot_id });
  const empty = $derived(diff !== null && (diff.total === 0 || (counts !== null && counts.added + counts.removed === 0)));

  onMount(async () => {
    if (!requestId) return;
    try {
      const self = view.source.type === 'example' ? view.source.example_id : null;
      examples = (await ipc.call('example_list', { requestId })).filter((e) => e.id !== self);
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  });

  function baselineOf(value: string): ResponseRef | null {
    if (value === 'previous') return view.previous_snapshot_id ? { type: 'snapshot', id: view.previous_snapshot_id } : null;
    if (value.startsWith('example:')) return { type: 'example', id: value.slice('example:'.length) };
    return null;
  }

  function drop() {
    diff?.pages.close();
    diff = null;
    counts = null;
  }

  /** Counts inserted and deleted rows of `document`, one page at a time, while compare `n` is shown. */
  async function count(n: number, document: string, total: number) {
    let added = 0;
    let removed = 0;
    try {
      for (let start = 0; start < total; start += COUNT_ROWS) {
        const page = await ipc.call('response_diff_page', { document, start, count: COUNT_ROWS });
        if (n !== seq) return;
        for (const row of page.rows) {
          if (row.kind === 'insert') added++;
          else if (row.kind === 'delete') removed++;
        }
      }
    } catch (e) {
      if (n === seq) toasts.error(errorInfo(e));
      return;
    }
    if (n === seq) counts = { added, removed };
  }

  async function compare(value: string) {
    choice = value;
    const baseline = baselineOf(value);
    const n = ++seq;
    error = null;
    if (!baseline) {
      running = false;
      drop();
      void runner.close();
      return;
    }
    running = true;
    try {
      const result = await runner.run('diff', { current, baseline });
      if (n !== seq) return;
      if (!result) {
        // Cancelled: the comparison shown before (if any) stays.
        if (!diff) choice = '';
        return;
      }
      drop();
      const document = result.id;
      const pages = new Pages<DiffRow_Serialize>(
        PAGE_ROWS,
        async (start, rows) => {
          const page = await ipc.call('response_diff_page', { document, start, count: rows });
          return { items: page.rows, total: page.total_rows };
        },
        result.total_lines,
      );
      diff = { document, total: result.total_lines, pages };
      void count(n, document, result.total_lines);
    } catch (e) {
      if (n !== seq) return;
      drop();
      const info = errorInfo(e);
      error = tCode(info.code, info.detail);
    } finally {
      if (n === seq) running = false;
    }
  }

  onDestroy(() => {
    seq++;
    diff?.pages.close();
    void runner.close();
  });
</script>

{#snippet diffRow(i: number)}
  {@const row = diff?.pages.get(i)}
  {#if row === undefined}<span class="pending">…</span>{:else}<span
      class="row"
      data-testid="diff-row"
      data-kind={row.kind}
      data-old-line={row.old_line ?? undefined}
      data-new-line={row.new_line ?? undefined}
      ><span class="num">{row.old_line ?? ''}</span><span class="num">{row.new_line ?? ''}</span
      ><span class="mark">{MARK[row.kind]}</span><span class="text">{row.text}</span></span
    >{/if}
{/snippet}

{#snippet control()}
  <select
    class="compare"
    data-testid="resp-compare"
    aria-label={t('viewer-compare')}
    value={choice}
    onchange={(e) => compare(e.currentTarget.value)}
  >
    <option value="">{t('viewer-compare-none')}</option>
    <option
      value="previous"
      disabled={!view.previous_snapshot_id}
      title={view.previous_snapshot_id ? undefined : t('viewer-compare-previous-none')}
      >{t('viewer-compare-previous')}</option
    >
    {#each examples as example (example.id)}
      <option value="example:{example.id}">{t('viewer-compare-example', { name: example.name })}</option>
    {/each}
  </select>
  {#if running}
    <span class="status" aria-live="polite">{t('viewer-transform-running')}</span>
    <button class="subtle" data-testid="resp-transform-cancel" onclick={() => runner.cancel()}>{t('viewer-transform-cancel')}</button>
  {:else if diff && !empty}
    {#if counts}
      <span class="status" data-testid="diff-summary">
        {t('viewer-diff-summary', { added: counts.added, removed: counts.removed })}
      </span>
    {:else}
      <span class="status" aria-live="polite">{t('viewer-diff-counting')}</span>
    {/if}
  {/if}
{/snippet}

{#snippet panel()}
  {#if error !== null}
    <p class="error" role="alert">{error}</p>
  {:else if diff}
    <section class="diff" data-testid="diff-view" data-selectable aria-label={t('viewer-diff')}>
      {#if empty}
        <EmptyState data-testid="diff-empty" message={t('viewer-diff-empty')} />
      {:else}
        {#key diff}
          <VirtualLines total={diff.total} numbers={false} row={diffRow} onrange={(s, e) => diff?.pages.ensure(s, e)} />
        {/key}
      {/if}
    </section>
  {/if}
{/snippet}

{@render children(control, panel)}

<style>
  .compare {
    flex: 0 1 auto;
    min-inline-size: 0;
    font-size: var(--font-size-chrome);
  }
  .status {
    flex: none;
    color: var(--color-text-muted);
    font-size: var(--font-size-chrome);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .error {
    margin: 0;
    padding: var(--space-3) var(--space-5);
    border-block-end: var(--border-width) solid var(--color-border);
    color: var(--color-danger);
    font-size: var(--font-size-chrome);
    overflow-wrap: anywhere;
  }
  .diff {
    flex: 1 1 0;
    min-block-size: 0;
    border-block-end: var(--border-width) solid var(--color-border);
  }
  .row {
    display: flex;
  }
  .row[data-kind='insert'] {
    background: var(--color-diff-insert-bg);
  }
  .row[data-kind='delete'] {
    background: var(--color-diff-delete-bg);
  }
  .num {
    flex-shrink: 0;
    min-inline-size: calc(var(--space-8) * 2);
    padding-inline: var(--space-4) var(--space-2);
    color: var(--color-text-muted);
    text-align: end;
    user-select: none;
    -webkit-user-select: none;
    font-variant-numeric: tabular-nums;
  }
  .mark {
    flex-shrink: 0;
    inline-size: var(--space-6);
    text-align: center;
    font-weight: var(--font-weight-semibold);
  }
  .text {
    flex: 1;
    padding-inline-end: var(--space-6);
  }
  .pending {
    color: var(--color-text-muted);
  }
</style>
