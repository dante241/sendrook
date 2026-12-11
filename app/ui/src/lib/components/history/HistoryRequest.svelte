<script lang="ts">
  import type { HistoryBody, HistoryEntry, HistorySummary } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import Empty from '../../ui/Empty.svelte';

  // The request of a stored send as it went out: method and URL, the headers on the wire and the body,
  // secrets already masked by the engine. Read only; a note says when masking happened.
  let { entry }: { entry: HistorySummary } = $props();

  let stored = $state<HistoryEntry | null>(null);

  $effect(() => {
    const id = entry.id;
    let live = true;
    stored = null;
    ipc
      .call('history_get', { id })
      .then((e) => live && (stored = e))
      .catch((e) => live && notify.error(errorInfo(e)));
    return () => (live = false);
  });

  /** Header lines on the wire, else the request's enabled headers. */
  const headers = $derived.by((): [string, string][] => {
    if (!stored) return [];
    if (stored.sent) return stored.sent.headers.map((h) => [h.name, h.value]);
    return (stored.request.headers ?? []).filter((h) => h.enabled !== false).map((h) => [h.key, h.value]);
  });

  const lines = $derived(stored ? bodyLines(stored.request_body) : []);

  /** The body as lines of text: `name=value` for form fields and multipart parts. */
  function bodyLines(body: HistoryBody): string[] {
    switch (body.type) {
      case 'none':
        return [];
      case 'text':
        return [body.text];
      case 'form':
        return body.fields.map(([k, v]) => `${k}=${v}`);
      case 'multipart':
        return body.parts.map((p) => `${p.name}=${p.file ? `@${p.file}` : (p.text ?? '')}`);
      case 'file':
        return [t('history-request-file', { path: body.path })];
    }
  }
</script>

<div class="req selectable" data-testid="history-request">
  <p class="line mono"><b>{entry.method}</b> <span>{stored?.sent?.url ?? entry.url}</span></p>
  {#if entry.redacted}
    <p class="cap" role="note" data-testid="history-redacted-note">{t('history-redacted-note')}</p>
  {/if}
  {#if stored}
    {#if headers.length > 0}
      <h3 class="cap">{t('history-request-headers')}</h3>
      <ul class="mono">
        {#each headers as [name, value], i (i)}
          <li>{name}: {value}</li>
        {/each}
      </ul>
    {/if}
    <h3 class="cap">{t('history-request-body')}</h3>
    {#if lines.length === 0}
      <Empty>{t('history-request-no-body')}</Empty>
    {:else}
      <pre class="mono">{lines.join('\n')}</pre>
      {#if stored.request_body.type === 'text' && stored.request_body.truncated}
        <p class="cap">{t('history-request-cut')}</p>
      {/if}
    {/if}
  {/if}
</div>

<style>
  .req {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    padding: var(--s3);
    overflow: auto;
    min-height: 0;
    flex: 1;
  }
  p,
  h3,
  ul,
  pre {
    margin: 0;
  }
  .line {
    overflow-wrap: anywhere;
  }
  h3 {
    color: var(--fg-2);
    font-weight: var(--fw-semibold);
  }
  ul {
    list-style: none;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--s05);
  }
  li,
  pre {
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
</style>
