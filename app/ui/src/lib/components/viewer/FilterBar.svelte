<script lang="ts">
  import { onDestroy, type Snippet } from 'svelte';
  import type { FilterLanguage, ResponseRef, TransformView } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import Button from '../../ui/Button.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import { Pages } from './pages.svelte';
  import { createTransformRunner } from './response-tools';
  import VirtualLines from './VirtualLines.svelte';

  // Filter of the response body by JSONPath or jq, computed by the engine. Typing sends nothing; Enter
  // runs the expression and clearing the field drops the result. The field sits in the body's sub-bar
  // and the result opens in pages above the body, so `children` receives both parts and places them in
  // the body view.
  let {
    source,
    children,
  }: {
    source: ResponseRef;
    /** Renders the body with the result panel (above it) and the filter field (in its sub-bar). */
    children: Snippet<[panel: Snippet, bar: Snippet]>;
  } = $props();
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

{#snippet panel()}
  {#if result}
    <section class="result" data-testid="resp-filter-result" data-selectable aria-label={t('viewer-filter-result')}>
      {#key result}
        <VirtualLines total={result.view.total_lines} row={line} onrange={(s, e) => result?.pages.ensure(s, e)} />
      {/key}
    </section>
  {/if}
{/snippet}

{#snippet bar()}
  <span class="filter" role="search" aria-label={t('viewer-filter')} data-testid="resp-filter">
    <PopUp
      plain
      size="sm"
      testid="resp-filter-lang"
      aria-label={t('viewer-filter-language')}
      options={LANGUAGES.map((l) => ({ value: l, label: t(`viewer-filter-lang-${l}`) }))}
      bind:value={language}
    />
    <span class="field">
      <SearchField
        mono
        size="sm"
        icon={false}
        testid="resp-filter-input"
        aria-label={t('viewer-filter')}
        placeholderKey="viewer-filter-placeholder"
        spellcheck="false"
        autocomplete="off"
        aria-invalid={error !== null}
        aria-describedby={error !== null ? errorId : undefined}
        bind:value={expression}
        onkeydown={onKey}
        onclear={clear}
      />
    </span>
    {#if running}
      <span class="cap info" aria-live="polite">{t('viewer-transform-running')}</span>
      <Button size="sm" testid="resp-transform-cancel" onclick={() => runner.cancel()}>{t('viewer-transform-cancel')}</Button>
    {:else if error !== null}
      <span id={errorId} class="cap info error" data-testid="resp-filter-error" role="alert" title={error}>{error}</span>
    {:else if result}
      <span class="cap info" data-testid="resp-filter-count">{t('viewer-filter-count', { count: result.view.total_lines })}</span>
    {/if}
  </span>
{/snippet}

{@render children(panel, bar)}

<style>
  .result {
    flex: 1 1 0;
    min-block-size: 0;
    border-block-end: var(--hairline) solid var(--sep);
  }
  .filter {
    display: flex;
    align-items: center;
    gap: var(--s1);
    flex: 0 1 auto;
    min-inline-size: 0;
  }
  /* The field's share of the sub-bar; the field fills it. */
  .field {
    display: grid;
    flex: 0 1 calc(var(--s1) * 42.5);
    min-inline-size: calc(var(--s1) * 22.5);
    font-size: var(--fs-detail);
  }
  .info {
    flex: 0 1 auto;
    min-inline-size: 0;
    max-inline-size: calc(var(--s8) * 5);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .info.error {
    color: var(--err);
  }
  .pending {
    color: var(--fg-2);
  }
</style>
