<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { ConsoleScriptLog, ConsoleSummary_Serialize } from '../../bindings';
  import { currentLang, t, tCode } from '../../i18n';
  import { formatDuration, formatSize } from '../../i18n/format';
  import { console as consoleStore, isEmpty } from '../../stores/console';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import Icon from '../../ui/Icon.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import Segmented from '../../ui/Segmented.svelte';

  // The session console, a fixed-height strip under the panes: kind switch, filter field, Clear and
  // copy actions, the entry log (a listbox driven by arrows), the redacted detail of the selected
  // entry, and a polite announcement when new entries arrive. Closing it while it holds the focus
  // (Escape, the status bar toggle, the menu command) hands the focus back to the console toggle.
  let { onclose }: { onclose: () => void } = $props();

  type Kind = 'all' | 'requests' | 'scripts' | 'errors';
  // All reads each request with its script log lines right below it, Requests the requests alone,
  // Scripts the script lines alone; Errors are the entries at the engine's `error` level (failed, or
  // a script logged a warning or an error), counted on the switch.
  const kinds = $derived([
    { value: 'all', labelKey: 'console-kind-all', testid: 'console-kind-all' },
    { value: 'requests', labelKey: 'console-kind-requests', testid: 'console-kind-requests' },
    { value: 'scripts', labelKey: 'console-kind-scripts', testid: 'console-kind-scripts' },
    {
      value: 'errors',
      labelKey: 'console-kind-errors',
      testid: 'console-kind-errors',
      count: $consoleStore.errors > 0 ? $consoleStore.errors : undefined,
    },
  ] as const);

  let root = $state<HTMLElement>();
  let list = $state<HTMLElement>();

  const view = $derived($consoleStore);
  const detail = $derived(view.detail && view.detail.id === view.selected ? view.detail : null);

  let kind = $state<Kind>($consoleStore.filter.level === 'error' ? 'errors' : 'all');
  let query = $state($consoleStore.filter.query);

  let announcement = $state('');
  let seenArrivals = -1;
  $effect(() => {
    const arrivals = view.arrivals;
    const total = view.total;
    if (seenArrivals >= 0 && arrivals > seenArrivals) announcement = t('console-live-new', { count: total });
    seenArrivals = arrivals;
  });

  const toggle = () => document.querySelector<HTMLElement>('[aria-controls="console-panel"]');

  onMount(() => {
    root?.querySelector<HTMLInputElement>('[data-testid="console-search"]')?.focus();
    // By now the panel may be gone from the page, taking the focus with it.
    return () => {
      const active = document.activeElement;
      if (!active || active === document.body || root?.contains(active)) toggle()?.focus();
    };
  });

  const timeFormat = $derived(new Intl.DateTimeFormat(currentLang(), { hour: '2-digit', minute: '2-digit', hour12: false }));

  const METHOD_CLASS: Record<string, string> = { GET: 'm-get', POST: 'm-post', PUT: 'm-put', PATCH: 'm-patch', DELETE: 'm-del' };

  /** The time a script logged a line: the send's start plus the line's offset into it. */
  const logTime = (e: ConsoleSummary_Serialize, l: ConsoleScriptLog) =>
    timeFormat.format(new Date(e.started_unix_ms + l.elapsed_us / 1000));

  const scriptLines = $derived(kind === 'all' || kind === 'scripts');
  const hasLines = $derived(view.entries.some((e) => e.script_logs.length > 0));

  function setKind(next: Kind) {
    consoleStore.setFilter({ ...view.filter, outcome: null, level: next === 'errors' ? 'error' : null });
  }

  function setQuery(next: string) {
    consoleStore.setFilter({ ...view.filter, query: next });
  }

  function outcomeText(e: ConsoleSummary_Serialize): string {
    return t(`console-outcome-${e.outcome}`);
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
    if (e.key !== 'Escape' || e.defaultPrevented) return;
    e.preventDefault();
    e.stopPropagation();
    onclose();
    toggle()?.focus();
  }

  // The row in the Tab order: the selected one, else the first.
  const tabRow = $derived(
    view.entries.some((e) => e.id === view.selected) ? view.selected : (view.entries[0]?.id ?? null),
  );
</script>

<!-- The explicit role keeps the landmark even where a labelled section is not exposed as one. -->
<!-- svelte-ignore a11y_no_redundant_roles, a11y_no_noninteractive_element_interactions -->
<section
  bind:this={root}
  id="console-panel"
  class="console"
  role="region"
  aria-label={t('console-panel-label')}
  data-testid="console-panel"
  onkeydown={onKey}
>
  <div class="bar">
    <b class="head">{t('console-panel-label')}</b>
    <Segmented options={kinds} bind:value={kind} size="sm" label={t('console-kind-label')} testid="console-filter-kind" onchange={setKind} />
    <!-- The count says how much a filter hides, so it shows only while one is set. -->
    {#if !isEmpty(view.filter)}
      <span class="cap" data-testid="console-count">
        {t('console-count', { shown: view.entries.length, total: view.total })}
      </span>
    {/if}
    <Button
      size="sm"
      variant="icon"
      title={t('console-copy-filtered')}
      testid="console-copy-filtered"
      disabled={view.entries.length === 0}
      onclick={() => consoleStore.copyFiltered()}
    >
      <Icon name="copy" size={12} />
    </Button>
    <span class="sp"></span>
    <span class="find">
      <SearchField
        bind:value={query}
        size="sm"
        icon={false}
        placeholderKey="console-filter-placeholder"
        aria-label={t('console-filter-label')}
        testid="console-search"
        oninput={(e) => setQuery(e.currentTarget.value)}
        onclear={() => setQuery('')}
      />
    </span>
    <span class="clear">
      <Button size="sm" testid="console-clear" aria-label={t('console-clear')} disabled={view.total === 0} onclick={() => consoleStore.clear()}>
        {t('console-clear-short')}
      </Button>
    </span>
  </div>

  {#if view.evicted > 0}
    <p class="cap notice" data-testid="console-evicted">{t('console-evicted', { count: view.evicted })}</p>
  {/if}

  <div class="body">
    {#if view.entries.length === 0}
      <Empty data-testid="console-empty">{t(view.total === 0 ? 'console-empty' : 'console-empty-filtered')}</Empty>
    {:else if kind === 'scripts' && !hasLines}
      <Empty data-testid="console-empty">{t('console-empty-scripts')}</Empty>
    {:else}
      <div class="code log" role="listbox" aria-label={t('console-list-label')} bind:this={list}>
        {#each view.entries as e, i (e.id)}
          {#if kind !== 'scripts'}<div
            class={['cl', view.selected === e.id && 'cur', e.outcome === 'failed' && 'failed']}
            role="option"
            aria-selected={view.selected === e.id}
            tabindex={tabRow === e.id ? 0 : -1}
            data-testid="console-row"
            data-execution-id={e.id}
            title={e.request_name}
            data-outcome={e.outcome}
            onclick={() => consoleStore.select(e.id)}
            onkeydown={(ev) => onRowKey(ev, i)}
          >
            <span class="no">{timeFormat.format(new Date(e.started_unix_ms))}</span>
            <span class="line">
              <span class={e.outcome === 'failed' ? null : METHOD_CLASS[e.method.toUpperCase()]}>{e.method}</span>
              <!-- The line shows the URL; the request name (its tooltip) and a failure's outcome are read out too. -->
              <span class="sr">{e.request_name}</span>
              <span class="url">{e.url}</span>
              <span aria-hidden="true">→</span>
              {#if e.status !== null}<span class="s">{e.status}</span>{/if}
              <!-- A failure reads as its error code, another outcome without one (cancelled) as its name; a failure's time says nothing. -->
              {#if e.outcome === 'failed' && e.error_code}<span class="sr">{outcomeText(e)}</span>{/if}
              {#if e.error_code}<span>{e.error_code}</span>{:else if e.outcome !== 'completed'}<span>{outcomeText(e)}</span>{/if}
              {#if e.elapsed_us !== null && e.outcome !== 'failed'}<span>{formatDuration(e.elapsed_us / 1000)}</span>{/if}
            </span>
          </div>{/if}
          {#if scriptLines}
            <!-- A log line is read in the list but is not an entry of its own: it cannot be picked. -->
            {#each e.script_logs as l, j (j)}
              <div
                class={['cl', 'script', (l.level === 'warn' || l.level === 'error') && l.level]}
                role="option"
                aria-selected="false"
                aria-disabled="true"
                data-testid="console-script-line"
                data-level={l.level}
              >
                <span class="no">{logTime(e, l)}</span>{' '}<span class="line"
                  ><span class="script-mark">{t('console-script-tag')}</span>{' '}<span class="text">{l.text}</span></span
                >
              </div>
            {/each}
          {/if}
        {/each}
      </div>

      {#if view.selected !== null && kind !== 'scripts'}
        <div class="detail" data-testid="console-detail" aria-label={t('console-detail-label')} role="group">
          <span class="copy">
            <Button
              size="sm"
              variant="icon"
              testid="console-copy"
              title={t('console-copy')}
              onclick={() => consoleStore.copySelected()}
            >
              <Icon name="copy" size={12} />
            </Button>
          </span>
          {#if detail}
            {#if detail.truncated || detail.response?.body.truncated}
              <p class="cap" data-testid="console-truncated">{t('console-truncated')}</p>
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
              <p class="row mono" data-selectable>
                <span class="method">{detail.sent.method}</span>
                <span>{detail.sent.url}</span>
                <span class="cap">{detail.sent.version}</span>
              </p>
              <div class="data-table-scroll"><table class="data-table" data-selectable>
                <tbody>
                  {#each detail.sent.headers as { name, value }, i (i)}
                    <tr><th scope="row">{name}</th><td>{value}</td></tr>
                  {/each}
                </tbody>
              </table></div>
            {:else}
              <p class="row mono" data-selectable><span class="method">{detail.method}</span> <span>{detail.url}</span></p>
              <p class="cap">{t('console-not-sent')}</p>
            {/if}
            {#if detail.response}
              <h3>{t('console-response')}</h3>
              <p class="row mono" data-selectable>
                <span class="method">{detail.response.status}</span>
                <span>{detail.response.reason}</span>
                <span class="cap">{formatSize(detail.response.size.body)}</span>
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
                <p class="cap" data-testid="console-response-preview">
                  {t('console-preview-omitted', { size: formatSize(detail.response.body.original_bytes) })}
                </p>
              {/if}
            {/if}
          {/if}
        </div>
      {/if}
    {/if}
  </div>

  <p class="live" aria-live="polite" data-testid="console-live">{announcement}</p>
</section>

<style>
  .console {
    position: relative;
    display: flex;
    flex: none;
    flex-direction: column;
    block-size: var(--h-console);
    border-block-start: var(--hairline) solid var(--sep);
    background: var(--bg-2);
    color: var(--fg);
    font-size: var(--fs-chrome);
  }
  .bar {
    block-size: calc(var(--s1) * 7.5);
  }
  .head {
    font-size: var(--fs-mono);
    font-weight: var(--fw-bold);
  }
  .find {
    display: flex;
    inline-size: calc(var(--s1) * 40);
  }
  .find > :global(*) {
    flex: 1;
  }
  /* Clear is a regular toolbar button in the compact height. */
  .bar .clear > :global(*) {
    padding-inline: var(--s4);
    font-size: var(--fs-chrome);
  }
  .notice {
    margin: 0;
    padding: var(--s1) var(--s3);
    border-block-end: var(--hairline) solid var(--sep);
  }
  .body {
    display: flex;
    flex: 1 1 auto;
    min-block-size: 0;
  }
  .log {
    flex: 1 1 50%;
    min-inline-size: 0;
    overflow: auto;
    padding-block: var(--s15);
    font-size: var(--fs-detail);
    cursor: default;
  }
  .cl:focus-visible {
    outline: var(--hairline) solid var(--accent);
    outline-offset: calc(var(--hairline) * -1);
  }
  .cl.cur {
    background: var(--accent-soft);
  }
  /* Spaced text like the mockup's log line, cut at the end. */
  .line {
    min-inline-size: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .failed .line,
  .script.error .text,
  .error {
    color: var(--err);
  }
  .script.warn .text {
    color: var(--warn);
  }
  /* The [script] tag in the comment colour of the design. */
  .script-mark {
    color: var(--c-comment);
  }
  .warnings {
    margin: 0;
    padding-inline-start: var(--s4);
    color: var(--warn);
  }
  .detail {
    flex: 1 1 50%;
    min-inline-size: 0;
    overflow: auto;
    padding-block: var(--s2);
    border-inline-start: var(--hairline) solid var(--sep);
  }
  .copy {
    float: inline-end;
  }
  .detail > :not(.data-table-scroll) {
    margin-inline: var(--s3);
  }
  h3 {
    margin: var(--s2) 0 var(--s1);
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s15);
    margin: 0;
  }
  .method {
    font-weight: var(--fw-semibold);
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
