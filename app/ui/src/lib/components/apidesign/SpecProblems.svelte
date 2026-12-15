<script lang="ts">
  // The Problems panel: the open spec's live lint (`lint` of the shared store), errors first, then
  // warnings, then hints, each kind by line. All / Errors filters it. The row of `selectedProblem`
  // (set here or by a gutter marker) is selected, else the first row; a click or Enter puts the
  // editor's cursor on the problem, the arrows move the selection. With `fit` (the mock traffic under
  // it) the panel is as tall as its rows, up to half the column, then its list scrolls.
  import { tick } from 'svelte';
  import type { SpecProblem, SpecSeverity } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { lint, reveal, selectedProblem } from '../../stores/apidesign';
  import Empty from '../../ui/Empty.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import Table from '../../ui/Table.svelte';

  type Filter = 'all' | 'errors';

  const RANK: Record<SpecSeverity, number> = { error: 0, warning: 1, hint: 2 };
  const GLYPH: Record<SpecSeverity, string> = { error: '●', warning: '▲', hint: '○' };

  let { fit = false }: { fit?: boolean } = $props();

  let filter = $state<Filter>('all');
  let list = $state<HTMLDivElement>();

  const problems = $derived(
    [...($lint?.problems ?? [])].sort((a, b) => RANK[a.severity] - RANK[b.severity] || a.line - b.line || a.column - b.column),
  );
  const errorCount = $derived(problems.filter((p) => p.severity === 'error').length);
  const rows = $derived(filter === 'errors' ? problems.filter((p) => p.severity === 'error') : problems);
  const options = $derived([
    { value: 'all' as const, labelKey: 'apidesign-problems-all', count: problems.length },
    { value: 'errors' as const, labelKey: 'apidesign-problems-errors', count: errorCount },
  ]);

  /** The gutter hands over its own copy of a problem, so rows match by place and code, not identity. */
  const same = (a: SpecProblem, b: SpecProblem) => a.line === b.line && a.column === b.column && a.code === b.code;
  const selected = $derived(rows.find((p) => $selectedProblem && same(p, $selectedProblem)) ?? rows[0] ?? null);

  function open(p: SpecProblem) {
    selectedProblem.set(p);
    reveal(p.line, p.column);
  }

  async function keydown(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    if (e.key === 'Enter') {
      if (selected) open(selected);
      e.preventDefault();
      return;
    }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const at = selected ? rows.indexOf(selected) : -1;
    const next = rows[Math.min(rows.length - 1, Math.max(0, at + (e.key === 'ArrowDown' ? 1 : -1)))];
    if (!next) return;
    selectedProblem.set(next);
    await tick();
    list?.querySelector('tr.on')?.scrollIntoView({ block: 'nearest' });
  }
</script>

<section class={['spec-problems', fit && 'fit']} data-testid="spec-problems" aria-label={t('apidesign-problems')}>
  <div class="bar">
    <b class="title">{t('apidesign-problems')}</b>
    <span class="sp"></span>
    <Segmented {options} bind:value={filter} plainCount label={t('apidesign-problems')} testid="spec-problems-filter" />
  </div>
  {#if $lint && rows.length === 0}
    <Empty data-testid="spec-problems-none">{t('apidesign-problems-none')}</Empty>
  {:else if rows.length > 0}
    <div class="list" bind:this={list}>
      <Table aria-label={t('apidesign-problems')} tabindex={0} onkeydown={keydown}>
        <tbody>
          {#each rows as p (`${p.severity}:${p.line}:${p.column}:${p.code}`)}
            {@const on = p === selected}
            {@const message = tCode(p.code, p.args)}
            {@const location = t('apidesign-problem-location', { path: p.path.join('.'), line: String(p.line) })}
            <tr
              data-testid="spec-problem"
              data-severity={p.severity}
              data-code={p.code}
              data-line={p.line}
              class:on
              aria-selected={on}
              onclick={() => open(p)}
            >
              <td>
                <span class="msg" title={message}>
                  <span class={['glyph', p.severity]} aria-hidden="true">{GLYPH[p.severity]}</span>
                  <span class="visually-hidden">{t(`apidesign-problem-${p.severity}`)}</span>
                  <span class="text">{message}</span>
                </span>
                <!-- The mono location sits in a line of the cell's font, as the artboard's second line does. -->
                <span class="loc" title={location}><span class="mono dim" data-testid="spec-problem-path">{location}</span></span>
              </td>
            </tr>
          {/each}
        </tbody>
      </Table>
    </div>
  {/if}
</section>

<style>
  .spec-problems {
    flex: 1;
    min-block-size: 0;
    display: flex;
    flex-direction: column;
  }
  .spec-problems.fit {
    flex: 0 1 auto;
    max-block-size: 50%;
  }
  .title {
    font-size: var(--fs-note);
    font-weight: var(--fw-semibold);
  }
  .list {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
  }
  /* A row is the message over its location, each one line cut with an ellipsis (the full text in `title`). */
  .list td {
    block-size: auto;
    padding: var(--s15) var(--s2);
    cursor: default;
  }
  .msg,
  .loc {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .glyph.error {
    color: var(--err);
  }
  .glyph.warning {
    color: var(--warn);
  }
  .glyph.hint {
    color: var(--fg-2);
  }
  tr.on .glyph {
    color: inherit;
  }
</style>
