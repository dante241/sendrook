<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { ConsoleLevel, ConsoleOutcome, ConsoleSummary_Serialize } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { formatDuration, formatSize } from '../../i18n/format';
  import { console as consoleStore } from '../../stores/console';
  import EmptyState from '../common/EmptyState.svelte';

  // The session console: filter bar, the entry list (a listbox driven by arrows), the redacted
  // detail of the selected entry, and a polite announcement when new entries arrive. Mounted while
  // the console is open; Escape asks the owner to close and returns focus to whatever opened it.
  let { onclose }: { onclose: () => void } = $props();

  const OUTCOMES: ConsoleOutcome[] = ['completed', 'failed', 'cancelled', 'running'];
  const LEVELS: ConsoleLevel[] = ['error', 'warn', 'info'];

  let list = $state<HTMLElement>();
  let search = $state<HTMLInputElement>();
  // Captured before the panel takes focus: where Escape returns.
  const opener = document.activeElement instanceof HTMLElement && document.activeElement !== document.body
    ? document.activeElement
    : null;

  const view = $derived($consoleStore);
  const detail = $derived(view.detail && view.detail.id === view.selected ? view.detail : null);

  let announcement = $state('');
  let seenArrivals = -1;
  $effect(() => {
    const arrivals = view.arrivals;
    const total = view.total;
    if (seenArrivals >= 0 && arrivals > seenArrivals) announcement = t('console-live-new', { count: total });
    seenArrivals = arrivals;
  });

  onMount(() => search?.focus());

  function outcomeText(e: ConsoleSummary_Serialize): string {
    return t(`console-outcome-${e.outcome}`);
  }

  function setQuery(query: string) {
    consoleStore.setFilter({ ...view.filter, query });
  }

  function setOutcome(value: string) {
    consoleStore.setFilter({ ...view.filter, outcome: value === '' ? null : (value as ConsoleOutcome) });
  }

  function setLevel(value: string) {
    consoleStore.setFilter({ ...view.filter, level: value === '' ? null : (value as ConsoleLevel) });
  }

  async function focusRow(id: string) {
    await tick();
    list?.querySelector<HTMLElement>(`[data-execution-id="${CSS.escape(id)}"]`)?.focus();
  }

  function onRowKey(e: KeyboardEvent, index: number) {
    const entries = view.entries;
    let next = -1;
    if (e.key === 'ArrowDown') next = Math.min(index + 1, entries.length - 1);
    else if (e.key === 'ArrowUp') next = Math.max(index - 1, 0);
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = entries.length - 1;
    else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      void consoleStore.select(entries[index].id);
      return;
    } else return;
    e.preventDefault();
    if (next < 0) return;
    void consoleStore.select(entries[next].id);
    void focusRow(entries[next].id);
  }

  function onKey(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    const back = opener?.isConnected ? opener : document.querySelector<HTMLElement>('[aria-controls="console-panel"]');
    onclose();
    back?.focus();
  }

  // The row that takes Tab focus: the selected one, else the first.
  const tabRow = $derived(view.entries.some((e) => e.id === view.selected) ? view.selected : (view.entries[0]?.id ?? null));
</script>

<!-- The explicit role keeps the landmark even where a labelled section is not exposed as one. -->
<!-- svelte-ignore a11y_no_redundant_roles, a11y_no_noninteractive_element_interactions -->
<section
  id="console-panel"
  class="console"
  role="region"
  aria-label={t('console-panel-label')}
  data-testid="console-panel"
  onkeydown={onKey}
>
  <div class="toolbar bar">
    <input
      bind:this={search}
      class="search"
      type="search"
      data-testid="console-filter"
      aria-label={t('console-filter-label')}
      placeholder={t('console-filter-placeholder')}
      value={view.filter.query}
      oninput={(e) => setQuery(e.currentTarget.value)}
    />
    <select
      data-testid="console-outcome"
      aria-label={t('console-outcome-label')}
      value={view.filter.outcome ?? ''}
      onchange={(e) => setOutcome(e.currentTarget.value)}
    >
      <option value="">{t('console-outcome-any')}</option>
      {#each OUTCOMES as o (o)}
        <option value={o}>{t(`console-outcome-${o}`)}</option>
      {/each}
    </select>
    <select
      data-testid="console-level"
      aria-label={t('console-level-label')}
      value={view.filter.level ?? ''}
      onchange={(e) => setLevel(e.currentTarget.value)}
    >
      <option value="">{t('console-level-any')}</option>
      {#each LEVELS as l (l)}
        <option value={l}>{t(`console-level-${l}`)}</option>
      {/each}
    </select>
    <span class="count" data-testid="console-count">
      {t('console-count', { shown: view.entries.length, total: view.total })}
    </span>
    <span class="spacer"></span>
    <span class="actions">
      <button type="button" class="subtle" data-testid="console-copy" disabled={view.selected === null} onclick={() => consoleStore.copySelected()}>
        {t('console-copy')}
      </button>
      <button
        type="button"
        class="subtle"
        data-testid="console-copy-filtered"
        disabled={view.entries.length === 0}
        onclick={() => consoleStore.copyFiltered()}
      >
        {t('console-copy-filtered')}
      </button>
      <button type="button" class="subtle" data-testid="console-clear" disabled={view.total === 0} onclick={() => consoleStore.clear()}>
        {t('console-clear')}
      </button>
      <button type="button" class="icon" aria-label={t('console-close')} title={t('console-close')} onclick={onclose}>✕</button>
    </span>
  </div>

  {#if view.evicted > 0}
    <p class="toolbar muted notice" data-testid="console-evicted">{t('console-evicted', { count: view.evicted })}</p>
  {/if}

  <div class="body">
    {#if view.entries.length === 0}
      <EmptyState data-testid="console-empty" message={t(view.total === 0 ? 'console-empty' : 'console-empty-filtered')} />
    {:else}
      <div class="list" role="listbox" aria-label={t('console-list-label')} bind:this={list}>
        {#each view.entries as e, i (e.id)}
          <div
            class="row"
            role="option"
            aria-selected={view.selected === e.id}
            tabindex={tabRow === e.id ? 0 : -1}
            data-testid="console-row"
            data-execution-id={e.id}
            data-outcome={e.outcome}
            onclick={() => consoleStore.select(e.id)}
            onkeydown={(ev) => onRowKey(ev, i)}
          >
            <span class="method">{e.method}</span>
            <span class="name">{e.request_name}</span>
            <span class="url">{e.url}</span>
            <span class="outcome">
              {#if e.status !== null}<span class="status">{e.status}</span>{/if}
              {outcomeText(e)}
              {#if e.error_code}<span class="code">{e.error_code}</span>{/if}
            </span>
            <span class="time">{e.elapsed_us !== null ? formatDuration(e.elapsed_us / 1000) : ''}</span>
          </div>
        {/each}
      </div>

      <div class="detail" data-testid="console-detail" aria-label={t('console-detail-label')} role="group">
        {#if detail}
          {#if detail.truncated || detail.response?.body.truncated}
            <p class="muted" data-testid="console-truncated">{t('console-truncated')}</p>
          {/if}
          {#if detail.error}
            <p class="error">{tCode(detail.error.code, detail.error.detail)}</p>
          {/if}
          {#if detail.warnings.length > 0}
            <ul class="warnings">
              {#each detail.warnings as w, i (i)}
                <li data-testid="console-warning">{tCode(w.code, w.args)}</li>
              {/each}
            </ul>
          {/if}
          <h3>{t('console-request')}</h3>
          {#if detail.sent}
            <p class="line mono" data-selectable>
              <span class="method">{detail.sent.method}</span>
              <span>{detail.sent.url}</span>
              <span class="muted">{detail.sent.version}</span>
            </p>
            <div class="data-table-scroll"><table class="data-table" data-selectable>
              <tbody>
                {#each detail.sent.headers as { name, value }, i (i)}
                  <tr><th scope="row">{name}</th><td>{value}</td></tr>
                {/each}
              </tbody>
            </table></div>
          {:else}
            <p class="line mono" data-selectable><span class="method">{detail.method}</span> <span>{detail.url}</span></p>
            <p class="muted">{t('console-not-sent')}</p>
          {/if}
          {#if detail.response}
            <h3>{t('console-response')}</h3>
            <p class="line mono" data-selectable>
              <span class="status">{detail.response.status}</span>
              <span>{detail.response.reason}</span>
              <span class="muted">{formatSize(detail.response.size.body)}</span>
            </p>
            <div class="data-table-scroll"><table class="data-table" data-selectable>
              <tbody>
                {#each detail.response.headers as [name, value], i (i)}
                  <tr><th scope="row">{name}</th><td>{value}</td></tr>
                {/each}
              </tbody>
            </table></div>
            {#if detail.response.body.text !== null}
              <pre class="preview mono" data-testid="console-response-preview" data-selectable>{detail.response.body.text}</pre>
            {:else}
              <p class="muted" data-testid="console-response-preview">
                {t('console-preview-omitted', { size: formatSize(detail.response.body.original_bytes) })}
              </p>
            {/if}
          {/if}
        {:else}
          <EmptyState message={t('console-select-hint')} />
        {/if}
      </div>
    {/if}
  </div>

  <p class="live" aria-live="polite" data-testid="console-live">{announcement}</p>
</section>

<style>
  .console {
    display: flex;
    flex-direction: column;
    min-block-size: 0;
    block-size: 100%;
    border-block-start: 1px solid var(--sep);
    background: var(--bg-2);
    color: var(--fg);
    font-size: var(--fs-chrome);
  }
  .bar {
    flex-wrap: wrap;
    border-block-end: var(--hairline) solid var(--sep);
  }
  .search {
    flex: 1 1 auto;
    min-inline-size: 0;
    block-size: var(--h-lg);
    padding: 0 var(--s2);
    border: 1px solid var(--sep-strong);
    border-radius: var(--r-xs);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
  }
  select {
    block-size: var(--h-lg);
    font: inherit;
  }
  .count,
  .muted,
  .time {
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  .actions {
    display: flex;
    gap: var(--s1);
  }
  .notice {
    margin: 0;
  }
  .body {
    display: flex;
    flex: 1 1 auto;
    min-block-size: 0;
  }
  .list {
    flex: 1 1 50%;
    min-inline-size: 0;
    overflow: auto;
  }
  .row {
    display: flex;
    align-items: baseline;
    gap: var(--s2);
    padding: var(--s1) var(--s3);
    border-block-end: var(--hairline) solid var(--sep);
    cursor: default;
  }
  .row[aria-selected='true'] {
    background: var(--accent-soft);
  }
  .method {
    flex: none;
    font-family: var(--mono);
    font-weight: var(--fw-semibold);
  }
  .name {
    flex: none;
    max-inline-size: 30%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .url {
    flex: 1 1 auto;
    min-inline-size: 0;
    overflow: hidden;
    color: var(--fg-2);
    font-family: var(--mono);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .outcome {
    flex: none;
    display: flex;
    gap: var(--s1);
  }
  .row[data-outcome='failed'] .outcome,
  .error {
    color: var(--err);
  }
  .warnings {
    margin: 0;
    padding-inline-start: var(--s4);
    color: var(--warn);
  }
  .code {
    font-family: var(--mono);
  }
  .detail {
    flex: 1 1 50%;
    min-inline-size: 0;
    overflow: auto;
    padding-block: var(--s2);
    border-inline-start: var(--hairline) solid var(--sep);
  }
  .detail > :not(.data-table-scroll) {
    margin-inline: var(--s3);
  }
  h3 {
    margin: var(--s2) 0 var(--s1);
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s15);
    margin: 0;
  }
  .mono {
    font-family: var(--mono);
  }
  .data-table-scroll {
    margin-block-end: var(--s15);
  }
  .preview {
    margin: var(--s15) 0 0;
    padding: var(--s2);
    border-radius: var(--r-xs);
    background: var(--bg-3);
    font-size: var(--fs-small);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .live {
    position: absolute;
    inline-size: var(--hairline);
    block-size: var(--hairline);
    margin: 0;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
