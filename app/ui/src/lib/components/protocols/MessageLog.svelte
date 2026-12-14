<script lang="ts">
  // The message log of a session: a virtual list of rows that follows its tail while scrolled to the
  // bottom, and the selected message in full beside it. The `realtime` variant (WebSocket, SSE) reads
  // direction, time, message and size, with a text filter, a direction switch and Clear (the view and
  // the engine's log); the `grpc` variant reads `#`, message and `+ms` (the time since the row before,
  // the first row's since `origin`), its end row the call's final status; the `jsonrpc` variant (MCP)
  // reads direction, method or a summary of the answer, id and ms. The owner may add a foot
  // under the rows (the composer) and a side part under the message (Connection); the aside shows as
  // soon as it has either.
  import { untrack, type Snippet } from 'svelte';
  import type { MessageBody, SessionMessage } from '../../bindings';
  import { currentLang, t } from '../../i18n';
  import { NO_VALUE, formatSize } from '../../i18n/format';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import VirtualList from '../../ui/VirtualList.svelte';
  import { jsonParts } from '../docs/docs-view';
  import { MESSAGE_ROW_HEIGHT, formatTime, prettyBody } from './message-log';

  interface Props {
    tabId: string;
    rows: SessionMessage[];
    /** How the session ended, read by its close row; none while it runs. */
    closed?: { code: number | null; reason: string | null } | null;
    /** Clears the engine's log and the owner's rows; without it the log clears the engine's itself. */
    clear?: () => Promise<void>;
    /** The log was cleared: the owner drops its rows (not needed with `clear`). */
    onClear?: () => void;
    /** Under the rows, in the log's column. */
    foot?: Snippet;
    /** In the aside, under the selected message. */
    side?: Snippet;
    /** The columns and bar of the log (see above). */
    variant?: 'realtime' | 'grpc' | 'jsonrpc';
    /** `grpc`: when the call opened (µs since the epoch), the first row's `+ms` counts from it. */
    origin?: number | null;
  }

  let { tabId, rows, closed = null, clear: clearAll, onClear, foot, side, variant = 'realtime', origin = null }: Props = $props();
  const grpc = $derived(variant === 'grpc');
  const jsonrpc = $derived(variant === 'jsonrpc');

  type Dir = 'all' | 'sent' | 'received';
  const DIRS = [
    { value: 'all', labelKey: 'realtime-log-all' },
    { value: 'sent', labelKey: 'realtime-log-sent' },
    { value: 'received', labelKey: 'realtime-log-received' },
  ] as const;
  const MARK: Record<SessionMessage['dir'], string> = { sent: '↑', received: '↓', info: '●' };

  let query = $state('');
  let dir = $state<Dir>('all');
  let selectedSeq = $state<number | null>(null);
  let detail = $state<{ message: SessionMessage; body: MessageBody } | null>(null);
  let following = true;
  let list: VirtualList<SessionMessage> | undefined = $state();
  let rowsEl: HTMLDivElement;

  // State is read once per derivation, not per row: each read is a reactive lookup.
  const shown = $derived.by(() => {
    const q = query.toLocaleLowerCase();
    const only = dir;
    return rows.filter((m) => (only === 'all' || m.dir === only) && (!q || m.preview.toLocaleLowerCase().includes(q)));
  });
  /** `grpc`: whole ms since the message row before (the first one since `origin`), by `seq`. */
  const deltas = $derived.by(() => {
    const out = new Map<number, number>();
    if (!grpc) return out;
    let before = origin;
    for (const m of rows) {
      if (m.dir === 'info') continue;
      if (before !== null) out.set(m.seq, Math.round((m.at_unix_us - before) / 1000));
      before = m.at_unix_us;
    }
    return out;
  });
  const selectedIndex = $derived.by(() => {
    const seq = selectedSeq;
    return seq === null ? -1 : shown.findIndex((m) => m.seq === seq);
  });

  // New rows while at the bottom bring the newest into view.
  const newest = () => rows.at(-1)?.seq ?? -1;
  let seen = untrack(newest);
  $effect(() => {
    const grew = newest() > seen;
    seen = newest();
    const last = shown.length - 1;
    if (grew && following && last >= 0) untrack(() => list?.scrollToIndex(last));
  });

  /** The selected message's lines: a JSON body pretty-printed and coloured as on the artboard, anything else as is. */
  const detailView = $derived.by(() => {
    if (!detail) return null;
    const { format, data } = detail.body;
    if (format === 'binary') return { lines: data.split('\n'), json: false };
    let json = true;
    try {
      JSON.parse(data);
    } catch {
      json = false;
    }
    return { lines: prettyBody(data).split('\n'), json };
  });

  /** `jsonrpc`: the method (with the called name) of a request, `result · <first key>` / `error · <code>` of an answer. */
  function summary(m: SessionMessage): string {
    if (m.kind !== 'rpc') return text(m);
    let body: { params?: { name?: unknown }; result?: unknown } | null = null;
    try {
      body = JSON.parse(m.preview);
    } catch {
      // A preview cut short: the method and id still read.
    }
    const method = m.rpc?.method;
    if (method) return typeof body?.params?.name === 'string' ? `${method} ${body.params.name}` : method;
    if (m.rpc?.error_code != null) return t('mcp-log-error', { code: String(m.rpc.error_code) });
    const result = body?.result;
    const first = result && typeof result === 'object' ? Object.keys(result)[0] : undefined;
    return t('mcp-log-result', { key: first ?? '…' });
  }

  function text(m: SessionMessage): string {
    if (m.dir !== 'info') return m.preview;
    if (m.kind === 'open') return t('realtime-log-open', { agreed: m.preview ? 'yes' : 'no', protocol: m.preview });
    if (m.kind === 'close' && closed && grpc) return t('grpc-log-end', { code: closed.code ?? '' });
    if (m.kind === 'close' && closed) return t('realtime-log-closed', { code: closed.code ?? '', reason: closed.reason ?? '' }).trim();
    return m.preview;
  }

  async function select(m: SessionMessage) {
    selectedSeq = m.seq;
    // `jsonrpc` keeps the narrow log column of the MCP editor: the row's title holds the whole line.
    if (jsonrpc) return;
    try {
      const body = await ipc.call('session_message', { tabId, seq: m.seq });
      if (selectedSeq === m.seq) detail = { message: m, body };
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  function onkeydown(e: KeyboardEvent) {
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!step || shown.length === 0) return;
    e.preventDefault();
    const to = selectedIndex < 0 ? (step > 0 ? 0 : shown.length - 1) : Math.min(shown.length - 1, Math.max(0, selectedIndex + step));
    list?.scrollToIndex(to);
    void select(shown[to]);
  }

  async function clear() {
    try {
      await (clearAll ? clearAll() : ipc.call('session_clear', { tabId }));
      selectedSeq = null;
      detail = null;
      onClear?.();
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }
</script>

<div class={['log', grpc && 'grpc', jsonrpc && 'jsonrpc']} data-testid="message-log" data-variant={variant}>
  <div class="main">
    {#if variant === 'realtime'}
      <div class="bar">
        <span class="filter"
          ><SearchField bind:value={query} placeholderKey="realtime-log-filter" icon={false} testid="message-log-filter" /></span
        >
        <Segmented options={DIRS} bind:value={dir} label={t('realtime-log-label')} testid="message-log-dir" />
        <span class="grow"></span>
        <Button testid="message-log-clear" onclick={clear}>{t('realtime-log-clear')}</Button>
      </div>
    {/if}
    <div class="head" aria-hidden="true">
      {#if grpc}
        <span>#</span>
        <span>{t('grpc-tab-message')}</span>
        <span class="size">{t('grpc-log-col-delta')}</span>
      {:else if jsonrpc}
        <span></span>
        <span>{t('mcp-log-col-method')}</span>
        <span>{t('mcp-log-col-id')}</span>
        <span class="size">{t('mcp-log-col-ms')}</span>
      {:else}
        <span></span>
        <span>{t('realtime-log-col-time')}</span>
        <span>{t('realtime-log-col-message')}</span>
        <span class="size">{t('realtime-log-col-size')}</span>
      {/if}
    </div>
    <div class="rows" role="listbox" tabindex="0" aria-label={t('realtime-log-label')} bind:this={rowsEl} {onkeydown}>
      <VirtualList
        bind:this={list}
        items={shown}
        rowHeight={MESSAGE_ROW_HEIGHT}
        keep={selectedIndex}
        onscroll={(atEnd) => (following = atEnd)}
      >
        {#snippet row(m: SessionMessage, index: number)}
          <!-- svelte-ignore a11y_click_events_have_key_events (↑/↓ are handled by the listbox) -->
          <div
            class={['row', m.dir, index % 2 === 1 && 'alt']}
            role="option"
            tabindex="-1"
            aria-selected={m.seq === selectedSeq}
            data-testid="message-log-row"
            data-seq={m.seq}
            data-dir={m.dir}
            onclick={() => {
              // ↑/↓ go on from the clicked row.
              rowsEl.focus({ preventScroll: true });
              void select(m);
            }}
          >
            {#if grpc}
              <span class="seq mono">{m.dir === 'info' ? '' : m.seq}</span>
              <span class={['text', m.dir !== 'info' && 'mono']} title={text(m)}>{text(m)}</span>
              <span class="size mono">{deltas.get(m.seq) ?? ''}</span>
            {:else if jsonrpc}
              {@const rpc = m.kind === 'rpc' ? m.rpc : null}
              <span class="mark" aria-hidden="true">{MARK[m.dir]}</span>
              <span class={['text', m.dir !== 'info' && 'mono']} title={m.preview || summary(m)}>{summary(m)}</span>
              <span class="id mono">{rpc ? (rpc.id ?? NO_VALUE) : ''}</span>
              <span class="size mono">{rpc ? (rpc.elapsed_ms ?? NO_VALUE) : ''}</span>
            {:else}
              <span class="mark" aria-hidden="true">{MARK[m.dir]}</span>
              <span class="time mono">{formatTime(m.at_unix_us, currentLang())}</span>
              <span class={['text', m.dir !== 'info' && 'mono']} title={text(m)}>{text(m)}</span>
              <span class="size mono">{m.dir === 'info' ? '' : formatSize(m.size)}</span>
            {/if}
          </div>
        {/snippet}
      </VirtualList>
    </div>
    {#if foot}<div class="foot">{@render foot()}</div>{/if}
  </div>
  {#if detail || side}
    <aside class="aside">
      {#if detail && detailView}
        <section class="detail" data-testid="message-detail">
          <header class="bar">
            <h3>{t('realtime-detail-title')}</h3>
            <span class="caption">{formatTime(detail.message.at_unix_us, currentLang())}</span>
          </header>
          <!-- One span per line: the line numbers are drawn by CSS and add no text. -->
          <pre class="code">{#each detailView.lines as line, i (i)}{#if i > 0}{'\n'}{/if}<span class="ln"
                >{#if detailView.json}{#each jsonParts(line) as part, j (j)}{#if part.cls}<span class={part.cls}>{part.text}</span
                    >{:else}{part.text}{/if}{/each}{:else}{line}{/if}</span
              >{/each}</pre>
        </section>
      {/if}
      {#if side}<div class="side">{@render side()}</div>{/if}
    </aside>
  {/if}
</div>

<style>
  .log {
    display: flex;
    block-size: 100%;
    min-block-size: 0;
  }
  .main {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-inline-size: 0;
  }
  /* The kit bar: the filter as wide as the artboard's, the direction switch after it, Clear at the end. */
  .filter {
    display: grid;
    flex: 0 1 calc(var(--s5) * 11);
    min-inline-size: 0;
  }
  .grow {
    flex: 1;
  }
  /* The columns of the artboard's table: direction, time, message, size, each cell padded alike. */
  .head,
  .row {
    display: grid;
    grid-template-columns: calc(var(--s1) * 8.5) calc(var(--s1) * 27) minmax(0, 1fr) calc(var(--s5) * 3);
    gap: 0;
    align-items: center;
    padding-inline: 0;
  }
  .head > *,
  .row > * {
    padding-inline: var(--s2);
  }
  /* `grpc`: `#`, message, `+ms`. */
  .grpc .head,
  .grpc .row {
    grid-template-columns: calc(var(--s1) * 17.5) minmax(0, 1fr) calc(var(--s1) * 17.5);
  }
  /* `jsonrpc`: direction, method or summary, id, ms. */
  .jsonrpc .head,
  .jsonrpc .row {
    grid-template-columns: calc(var(--s1) * 8.5) minmax(0, 1fr) calc(var(--s5) * 3) calc(var(--s5) * 3);
  }
  .id {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .grpc .row > .seq,
  .grpc .head > :first-child {
    padding-inline: var(--s2);
    text-align: start;
  }
  /* As tall as the artboard's table head (24 px and its hairline). */
  .head {
    block-size: calc(var(--s1) * 6.25);
    color: var(--fg-2);
    font-size: var(--fs-small);
    font-weight: var(--fw-medium);
    border-block-end: var(--hairline) solid var(--sep);
  }
  .rows {
    flex: 1;
    min-block-size: 0;
  }
  .row {
    block-size: var(--row-h-log);
    border-radius: 0;
    font-size: var(--fs-mono);
    color: var(--fg);
    cursor: default;
  }
  /* The artboard's table sets its monospace cells a half point smaller than its text (`.tbl .mono`). */
  .row .mono {
    font-size: var(--fs-detail);
  }
  .row.alt {
    background: var(--bg-toolbar);
  }
  .row[aria-selected='true'] {
    background: var(--sel-bg);
    box-shadow: var(--sh-sel-mark);
  }
  .head > :first-child,
  .row > .mark {
    padding-inline: calc(var(--s1) * 1.5);
    text-align: center;
  }
  .sent .mark {
    color: var(--log-sent);
  }
  .received .mark,
  .info .mark {
    color: var(--ok);
  }
  .info .time,
  .info .text,
  .size {
    color: var(--fg-2);
  }
  /* The selected row's text and marks are the selected text, like a selected sidebar row: the direction
     tones and the secondary grey fall under 4.5:1 on the tint. */
  .row[aria-selected='true'],
  .row[aria-selected='true'] > * {
    color: var(--sel-fg);
  }
  .text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .foot {
    flex: none;
    padding: calc(var(--s1) * 2.5) var(--s3);
    border-block-start: var(--hairline) solid var(--sep);
    background: var(--bg-2);
  }
  /* The message, then the owner's side part; scrolls as one column. */
  .aside {
    display: flex;
    flex: 0 1 calc(var(--s5) * 15);
    flex-direction: column;
    min-inline-size: 0;
    overflow-y: auto;
    border-inline-start: var(--hairline) solid var(--sep);
    background: var(--bg-2);
  }
  .detail {
    display: flex;
    flex: none;
    flex-direction: column;
    min-inline-size: 0;
  }
  .side {
    flex: none;
    padding: calc(var(--s1) * 2.5) var(--s3);
  }
  /* Below 1285 px the aside folds under the list instead of beside it. */
  @media (max-width: 1284px) {
    .log {
      flex-direction: column;
    }
    .aside {
      flex: none;
      max-block-size: 40%;
      border-inline-start: 0;
      border-block-start: var(--hairline) solid var(--sep);
    }
  }
  /* The kit bar: the title left, the time right. */
  .detail header {
    justify-content: space-between;
  }
  .detail h3 {
    margin: 0;
    font-size: var(--fs-note);
    font-weight: var(--fw-semibold);
  }
  .caption {
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  .detail pre {
    margin: 0;
    padding: var(--s2) var(--s3) var(--s2) 0;
    overflow: auto;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    counter-reset: line;
  }
  /* The kit's line-number column (`.cl .no`). */
  .ln::before {
    display: inline-block;
    inline-size: calc(var(--s1) * 10);
    padding-inline-end: calc(var(--s1) * 3.5);
    box-sizing: border-box;
    color: var(--fg-3);
    text-align: end;
    counter-increment: line;
    content: counter(line);
  }
</style>
