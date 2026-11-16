<script lang="ts">
  import { onDestroy } from 'svelte';
  import type { FilterLanguage, ResponseRef, TransformView } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { Pages } from './pages.svelte';
  import { createTransformRunner } from './response-tools';
  import VirtualLines from './VirtualLines.svelte';

  // Filter of the response body by JSONPath or jq, computed by the engine. Typing sends nothing; Enter or
  // Apply runs the expression. The result is shown in pages above the body, which stays as it was.
  let { source }: { source: ResponseRef } = $props();
  const uid = $props.id();
  const errorId = `${uid}-error`;

  const LANGUAGES: FilterLanguage[] = ['json_path', 'jq'];
  const PAGE_LINES = 200;

  const runner = createTransformRunner();
  let language = $state<FilterLanguage>('json_path');
  let expression = $state('');
  let running = $state(false);
  let error = $state<string | null>(null);
  let result = $state<{ view: TransformView; pages: Pages<string> } | null>(null);
  /** Number of the latest apply; an older apply's outcome is ignored. */
  let seq = 0;

  function show(view: TransformView) {
    result?.pages.close();
    const document = view.id;
    const pages = new Pages<string>(
      PAGE_LINES,
      async (start, count) => {
        const page = await ipc.call('response_filter_text', { document, start, count });
        return { items: page.lines, total: page.total_lines };
      },
      view.total_lines,
    );
    result = { view, pages };
  }

  async function apply() {
    if (!expression.trim()) return;
    const n = ++seq;
    running = true;
    try {
      const view = await runner.run('filter', { source, spec: { language, expression } });
      if (n !== seq) return;
      error = null;
      if (view) show(view);
    } catch (e) {
      if (n !== seq) return;
      const info = errorInfo(e);
      error = tCode(info.code, info.detail);
    } finally {
      if (n === seq) running = false;
    }
  }

  function clear() {
    seq++;
    running = false;
    error = null;
    result?.pages.close();
    result = null;
    void runner.close();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    void apply();
  }

  onDestroy(() => {
    result?.pages.close();
    void runner.close();
  });
</script>

{#snippet line(i: number)}
  {@const text = result?.pages.get(i)}
  {#if text === undefined}<span class="pending">…</span>{:else}{text}{/if}
{/snippet}

<div class="filter" class:open={result !== null} data-testid="resp-filter">
  <div class="bar" role="search" aria-label={t('viewer-filter')}>
    <select
      data-testid="resp-filter-lang"
      aria-label={t('viewer-filter-language')}
      value={language}
      onchange={(e) => (language = e.currentTarget.value as FilterLanguage)}
    >
      {#each LANGUAGES as l (l)}
        <option value={l}>{t(`viewer-filter-lang-${l}`)}</option>
      {/each}
    </select>
    <input
      class="expression"
      data-testid="resp-filter-input"
      type="text"
      spellcheck="false"
      autocomplete="off"
      placeholder={t('viewer-filter-placeholder')}
      aria-label={t('viewer-filter-placeholder')}
      aria-invalid={error !== null}
      aria-describedby={error !== null ? errorId : undefined}
      value={expression}
      oninput={(e) => (expression = e.currentTarget.value)}
      onkeydown={onKey}
    />
    {#if running}
      <span class="status" aria-live="polite">{t('viewer-transform-running')}</span>
      <button data-testid="resp-transform-cancel" onclick={() => runner.cancel()}>{t('viewer-transform-cancel')}</button>
    {:else}
      <button data-testid="resp-filter-apply" disabled={!expression.trim()} onclick={apply}>{t('viewer-filter-apply')}</button>
    {/if}
    {#if result || error}
      <button data-testid="resp-filter-clear" onclick={clear}>{t('viewer-filter-clear')}</button>
    {/if}
  </div>
  {#if error !== null}
    <p id={errorId} class="error" data-testid="resp-filter-error" role="alert">{error}</p>
  {/if}
  {#if result}
    <section class="result" data-testid="resp-filter-result" data-selectable aria-label={t('viewer-filter-result')}>
      {#key result}
        <VirtualLines total={result.view.total_lines} row={line} onrange={(s, e) => result?.pages.ensure(s, e)} />
      {/key}
    </section>
  {/if}
</div>

<style>
  .filter {
    display: flex;
    flex-direction: column;
    border-block-end: var(--border-width) solid var(--color-border);
  }
  .filter.open {
    flex: 1 1 0;
    min-block-size: 0;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-5);
  }
  .expression {
    flex: 1;
    min-inline-size: 0;
    font-family: var(--editor-font);
  }
  .expression[aria-invalid='true'] {
    border-color: var(--color-danger);
  }
  .status {
    color: var(--color-text-muted);
    font-size: var(--font-size-chrome);
  }
  .error {
    margin: 0;
    padding: 0 var(--space-5) var(--space-3);
    color: var(--color-danger);
    font-size: var(--font-size-chrome);
    overflow-wrap: anywhere;
  }
  .result {
    flex: 1;
    min-block-size: 0;
    border-block-start: var(--border-width) solid var(--color-border);
  }
  .pending {
    color: var(--color-text-muted);
  }
</style>
