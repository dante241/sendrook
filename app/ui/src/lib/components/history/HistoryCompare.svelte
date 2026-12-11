<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { DiffKind, DiffPart, DiffRow_Serialize, HistorySummary_Serialize, ResponseRef } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { historyNow } from '../../stores/history-view';
  import { notify } from '../../stores/notify';
  import Empty from '../../ui/Empty.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import { jsonParts } from '../docs/docs-view';
  import { DiffCore } from '../viewer/diff-core.svelte';
  import { historyLabel } from '../viewer/history-label';
  import VirtualLines from '../viewer/VirtualLines.svelte';

  // Two stored sends of one request compared line by line: A (the selected send) against B (by default
  // the next older send). The engine diffs the body or the headers; Side by Side lays the same rows out
  // as old / new columns, each scrolling sideways on its own while both scroll down together.
  let { entry, perRequest }: { entry: HistorySummary_Serialize; perRequest: number } = $props();

  type Layout = 'unified' | 'split';
  const MARK: Record<DiffKind, string> = { equal: ' ', insert: '+', delete: '−' };

  const core = new DiffCore({ pairs: true });
  /** Completed sends of the request, newest first. */
  let entries = $state<HistorySummary_Serialize[]>([]);
  let loaded = $state(false);
  let a = $state('');
  let b = $state('');
  let part = $state<DiffPart>('body');
  let layout = $state<Layout>('unified');
  /** Shared vertical offset of the side-by-side columns. */
  let top = $state(0);
  /** Changes with every load so a late answer for an earlier entry is dropped. */
  let seq = 0;

  // Today / Yesterday as the list groups them, from the moment the list was loaded.
  const aChoices = $derived(entries.map((e) => ({ value: e.id, label: historyLabel(e, $historyNow) })));
  const bChoices = $derived(
    entries.filter((e) => e.id !== a).map((e) => ({ value: e.id, label: historyLabel(e, $historyNow) })),
  );
  const ref = (id: string): ResponseRef => ({ type: 'history', id });

  $effect(() => {
    const selected = entry;
    untrack(() => void load(selected));
  });

  /** The send after `id` in the list (the next older), else the first other one. */
  function next(id: string): string {
    const i = entries.findIndex((e) => e.id === id);
    return (entries[i + 1] ?? entries.find((e) => e.id !== id))?.id ?? '';
  }

  async function load(selected: HistorySummary_Serialize) {
    const n = ++seq;
    loaded = false;
    core.clear();
    try {
      const page = await ipc.call('history_list', {
        query: { text: null, request_id: selected.request_id, before: null, limit: perRequest },
      });
      if (n !== seq) return;
      entries = page.entries.filter((e) => e.outcome === 'completed');
    } catch (e) {
      if (n !== seq) return;
      entries = [];
      notify.error(errorInfo(e));
    }
    a = selected.id;
    b = next(a);
    loaded = true;
    run();
  }

  function run() {
    if (a && b) void core.run(ref(a), ref(b), part);
  }

  function pickA(id: string) {
    a = id;
    if (b === a) b = next(a);
    run();
  }

  function pickB(id: string) {
    b = id;
    run();
  }

  function pickPart(next: DiffPart) {
    part = next;
    run();
  }

  /** Loads the diff rows behind side-by-side rows `start..end`. */
  function ensurePairs(start: number, end: number) {
    const pairs = core.pairs;
    const diff = core.diff;
    if (!pairs || !diff) return;
    let lo = Infinity;
    let hi = -1;
    for (const [l, r] of pairs.slice(start, end)) {
      for (const i of [l, r]) {
        if (i === null) continue;
        lo = Math.min(lo, i);
        hi = Math.max(hi, i);
      }
    }
    if (hi >= 0) diff.pages.ensure(lo, hi + 1);
  }

  onDestroy(() => {
    seq++;
    core.destroy();
  });
</script>

{#snippet line(row: DiffRow_Serialize | undefined, number: number | null)}
  {#if row === undefined}<span class="pending">…</span>{:else}<span
      class="dl"
      data-testid="diff-row"
      data-kind={row.kind}
      data-old-line={row.old_line ?? undefined}
      data-new-line={row.new_line ?? undefined}
      ><span class="num">{number ?? ''}</span><span class="mark">{MARK[row.kind]}</span><span class="text"
        >{#if part === 'body'}{#each jsonParts(row.text) as p, i (i)}{#if p.cls}<span class={p.cls}>{p.text}</span
              >{:else}{p.text}{/if}{/each}{:else}{row.text}{/if}</span
      ></span
    >{/if}
{/snippet}

{#snippet unified(i: number)}
  {@const row = core.diff?.pages.get(i)}
  {@render line(row, row ? (row.new_line ?? row.old_line) : null)}
{/snippet}

{#snippet side(index: number | null | undefined, old: boolean)}
  {#if index === null || index === undefined}<span class="dl blank"></span>{:else}
    {@const row = core.diff?.pages.get(index)}
    {@render line(row, row ? (old ? row.old_line : row.new_line) : null)}
  {/if}
{/snippet}

{#snippet left(i: number)}{@render side(core.pairs?.[i]?.[0], true)}{/snippet}
{#snippet right(i: number)}{@render side(core.pairs?.[i]?.[1], false)}{/snippet}

<section class="compare" data-testid="history-compare" aria-label={t('viewer-history-compare')}>
  {#if loaded && !b}
    <Empty data-testid="compare-empty">{t('viewer-history-compare-empty')}</Empty>
  {:else}
    <div class="bar cbar">
      <span class="cap">{t('viewer-history-compare')}</span>
      <span class="pick">
        <PopUp
          testid="compare-a"
          aria-label={t('viewer-history-compare-a')}
          tag={{ label: t('viewer-history-tag-a'), tone: 'accent' }}
          value={a}
          options={aChoices}
          onchange={pickA}
        />
      </span>
      <span class="cap">{t('viewer-history-compare-with')}</span>
      <span class="pick">
        <PopUp
          testid="compare-b"
          aria-label={t('viewer-history-compare-b')}
          tag={{ label: t('viewer-history-tag-b'), tone: 'post' }}
          value={b}
          options={bChoices}
          onchange={pickB}
        />
      </span>
      <span class="sp"></span>
      <Segmented
        testid="compare-part"
        label={t('viewer-history-part')}
        value={part}
        options={[
          { value: 'body', labelKey: 'viewer-history-part-body' },
          {
            value: 'headers',
            labelKey: 'viewer-history-part-headers',
            count: core.changedHeaders ?? undefined,
            countTestid: 'compare-headers-count',
          },
        ]}
        onchange={pickPart}
      />
      <Segmented
        testid="compare-layout"
        label={t('viewer-history-layout')}
        bind:value={layout}
        options={[
          { value: 'unified', labelKey: 'viewer-history-layout-unified' },
          { value: 'split', labelKey: 'viewer-history-layout-split' },
        ]}
      />
    </div>

    <div class="rows" data-testid="compare-rows" data-selectable aria-label={t('viewer-diff')}>
      {#if core.error !== null}
        <p class="error" role="alert">{core.error}</p>
      {:else if core.diff}
        {@const diff = core.diff}
        {#if core.empty}
          <Empty data-testid="diff-empty">{t('viewer-diff-empty')}</Empty>
        {:else if layout === 'unified'}
          {#key diff}
            <VirtualLines total={diff.total} numbers={false} row={unified} onrange={(s, e) => diff.pages.ensure(s, e)} />
          {/key}
        {:else if core.pairs}
          {@const pairs = core.pairs}
          <div class="split">
            <div class="col" aria-label={t('viewer-history-side-old')}>
              <VirtualLines total={pairs.length} numbers={false} hscroll bind:scrollTop={top} row={left} onrange={ensurePairs} />
            </div>
            <div class="col" aria-label={t('viewer-history-side-new')}>
              <VirtualLines total={pairs.length} numbers={false} hscroll bind:scrollTop={top} row={right} onrange={ensurePairs} />
            </div>
          </div>
        {:else}
          <Empty aria-live="polite">{t('viewer-diff-counting')}</Empty>
        {/if}
      {/if}
    </div>

    <div class="bar bot" data-testid="compare-summary">
      {#if core.counts}
        <span class="ins">{t('viewer-diff-added', { count: core.counts.added })}</span>
        <span class="del">{t('viewer-diff-removed', { count: core.counts.removed })}</span>
      {/if}
      <span class="sp"></span>
      <span class="hint">{t('viewer-history-compare-hint')}</span>
    </div>
  {/if}
</section>

<style>
  .compare {
    flex: 1 1 0;
    min-block-size: 0;
    display: flex;
    flex-direction: column;
  }
  .cbar {
    block-size: calc(var(--s1) * 10);
    gap: calc(var(--s1) * 2.5);
  }
  /* The choices keep the mockup's 210 px (more for a longer label) while the bar has room and shrink, their
     labels ellipsised, when it has not (a narrow window): the zero-height strut sets the preferred width only. */
  .pick {
    display: flex;
    flex-direction: column;
    flex: 0 1 auto;
    min-inline-size: 0;
  }
  .pick::after {
    content: '';
    inline-size: calc(var(--s1) * 52.5);
    max-inline-size: 100%;
  }
  .sp {
    flex: 1;
  }
  .rows {
    flex: 1 1 0;
    min-block-size: 0;
    padding-block: calc(var(--s1) * 1.5);
  }
  .split {
    block-size: 100%;
    display: grid;
    grid-template-columns: 1fr 1fr;
  }
  .col {
    min-inline-size: 0;
    min-block-size: 0;
  }
  .col + .col {
    border-inline-start: var(--hairline) solid var(--sep);
  }
  /* `dl`, not `row`: the sidebar's global `.row` would size a diff line as a list row. */
  .dl {
    display: flex;
  }
  .dl.blank {
    min-block-size: var(--row-line);
    background: var(--fill-1);
  }
  .dl[data-kind='insert'] {
    background: var(--diff-ins);
  }
  .dl[data-kind='delete'] {
    background: var(--diff-del);
  }
  /* The line number gutter and the mark column of the code view: number, then `−` / `+` and a space. */
  .num {
    flex-shrink: 0;
    box-sizing: border-box;
    inline-size: calc(var(--s1) * 10);
    padding-inline-end: calc(var(--s1) * 3.5);
    color: var(--fg-3);
    text-align: end;
    user-select: none;
    -webkit-user-select: none;
    font-variant-numeric: tabular-nums;
  }
  .mark {
    flex-shrink: 0;
    inline-size: calc(var(--s1) * 3.6);
  }
  .dl[data-kind='insert'] .mark,
  .ins {
    color: var(--ok);
  }
  .dl[data-kind='delete'] .mark,
  .del {
    color: var(--err);
  }
  .text {
    flex: 1;
    padding-inline-end: var(--s4);
  }
  .pending {
    color: var(--fg-2);
  }
  .error {
    margin: 0;
    padding: var(--s15) var(--s3);
    font-size: var(--fs-chrome);
  }
  .error {
    color: var(--err);
    overflow-wrap: anywhere;
  }
  .ins,
  .del {
    font-variant-numeric: tabular-nums;
    font-weight: var(--fw-semibold);
  }
  .hint {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
