<script lang="ts">
  // The message log of a session: a virtual list of rows that follows its tail while scrolled to the
  // bottom, and the selected message in full beside it. The `realtime` variant (WebSocket, SSE) reads
  // direction, time, message and size, with a text filter, a direction switch and Clear (the view and
  // the engine's log); the `grpc` variant reads `#`, message and `+ms` (the time since the row before,
  // the first row's since `origin`), its end row the call's final status; the `jsonrpc` variant (MCP)
  // reads direction, method or a summary of the answer, id and ms. The owner may add a foot
  // under the rows (the composer) and a side part under the message (Connection); the aside shows as
  // soon as it has either. The `graphql` variant (a subscription) reads like `realtime`. A row's
  // Socket.IO event (or graphql-ws message type) shows as a chip before its message, an ack as
  // `ack <id>`; with `listeners` (Socket.IO) a row of chips, the listeners and every event seen,
  // keeps only the rows of the pressed one, and a field adds a listener. An MQTT row adds its topic,
  // QoS, retained mark and packet id after the packet name.
  import { untrack, type Snippet } from 'svelte';
  import type { MessageBody, SessionMessage } from '../../bindings';
  import { currentLang, t, tCode } from '../../i18n';
  import { NO_VALUE, formatSize } from '../../i18n/format';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import TextField from '../../ui/TextField.svelte';
  import ToggleChip from '../../ui/ToggleChip.svelte';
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
    variant?: 'realtime' | 'grpc' | 'jsonrpc' | 'graphql';
    /** `grpc`: when the call opened (µs since the epoch), the first row's `+ms` counts from it. */
    origin?: number | null;
    /** Socket.IO: the request's listeners, the filter chips with the events seen; none elsewhere. */
    listeners?: readonly string[] | null;
    /** Socket.IO: adds a listener. */
    onlisten?: (name: string) => void;
    /** Out: the messages (not info rows) the filter, direction or listener chip shows; null while none narrows the log. */
    matched?: number | null;
  }

  let {
    tabId,
    rows,
    closed = null,
    clear: clearAll,
    onClear,
    foot,
    side,
    variant = 'realtime',
    origin = null,
    listeners = null,
    onlisten,
    matched = $bindable(null),
  }: Props = $props();
  const grpc = $derived(variant === 'grpc');
  const jsonrpc = $derived(variant === 'jsonrpc');
  const plain = $derived(variant === 'realtime' || variant === 'graphql');
  const uid = $props.id();

  type Dir = 'all' | 'sent' | 'received';
  const DIRS = [
    { value: 'all', labelKey: 'realtime-log-all' },
    { value: 'sent', labelKey: 'realtime-log-sent' },
    { value: 'received', labelKey: 'realtime-log-received' },
  ] as const;
  const MARK: Record<SessionMessage['dir'], string> = { sent: '↑', received: '↓', info: '●' };

  let query = $state('');
  let dir = $state<Dir>('all');
  /** The pressed listener chip: only its event's rows show. */
  let only = $state<string | null>(null);
  let listenerName = $state('');
  let selectedSeq = $state<number | null>(null);
  let detail = $state<{ message: SessionMessage; body: MessageBody } | null>(null);
  let following = true;
  let list: VirtualList<SessionMessage> | undefined = $state();
  let rowsEl: HTMLDivElement;

  // State is read once per derivation, not per row: each read is a reactive lookup.
  const shown = $derived.by(() => {
    const q = query.toLocaleLowerCase();
    const side = dir;
    const event = listeners ? only : null;
    return rows.filter(
      (m) => (side === 'all' || m.dir === side) && (event === null || m.event === event) && (!q || m.preview.toLocaleLowerCase().includes(q)),
    );
  });
  $effect.pre(() => {
    const narrowed = query !== '' || dir !== 'all' || (listeners !== null && only !== null);
    matched = narrowed ? shown.reduce((n, m) => n + (m.dir === 'info' ? 0 : 1), 0) : null;
  });
  /** Socket.IO: the listeners, then the other events seen, each once. */
  const chips = $derived.by(() => {
    if (!listeners) return [];
    const names = new Set(listeners);
    for (const m of rows) if (m.kind === 'event' && m.dir !== 'info' && m.event) names.add(m.event);
    return [...names];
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
    // A Socket.IO connect reports its namespace and session id; an expired ack its warning code.
    if (m.kind === 'open' && m.event != null) return t('realtime-log-sio-open', { namespace: m.event, sid: m.preview });
    if (m.kind === 'ack' && m.event) return tCode(m.event, { id: String(m.ack_id ?? ''), packet_id: String(m.packet_id ?? '') });
    // An MQTT notice (`mqtt.version_fallback`) names itself by its code.
    if (m.kind === 'text' && m.event?.includes('.')) return tCode(m.event);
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

  function addListener(e: KeyboardEvent) {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    const name = listenerName.trim();
    if (!name) return;
    onlisten?.(name);
    listenerName = '';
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
    {#if plain}
      <div class="bar">
        <span class="filter"
          ><SearchField bind:value={query} placeholderKey="realtime-log-filter" icon={false} testid="message-log-filter" /></span
        >
        <Segmented options={DIRS} bind:value={dir} label={t('realtime-log-label')} testid="message-log-dir" />
        <span class="grow"></span>
        <Button testid="message-log-clear" onclick={clear}>{t('realtime-log-clear')}</Button>
      </div>
    {/if}
    {#if listeners}
      <div class="listeners" data-testid="sio-listeners">
        <span class="cap" id="{uid}-listeners">{t('sio-listeners')}</span>
        <!-- A list of filters, each pressed on its own (pressing another moves the filter): not a mode switch. -->
        <ul class="chips" aria-labelledby="{uid}-listeners">
          {#each chips as name (name)}
            <li>
              <ToggleChip
                testid="sio-listener"
                pressed={only === name}
                title={name}
                onclick={() => (only = only === name ? null : name)}>{name}</ToggleChip
              >
            </li>
          {/each}
        </ul>
        <span class="add"
          ><TextField
            testid="sio-listener-add"
            mono
            spellcheck="false"
            autocomplete="off"
            placeholder={t('sio-listener-add')}
            aria-label={t('sio-listener-add')}
            bind:value={listenerName}
            onkeydown={addListener}
          /></span
        >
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
              {#if m.dir !== 'info' && (m.event || m.ack_id != null || m.topic != null || m.packet_id != null)}
                <span class="text tagged mono" title={text(m)}>
                  {#if m.event}<span class="chip event" data-testid="message-log-event" title={m.event}>{m.event}</span>{/if}
                  {#if m.topic != null}<span class="chip event" data-testid="message-log-topic" title={m.topic}>{m.topic}</span>{/if}
                  {#if m.qos != null}<span class="chip event fixed" data-testid="message-log-qos"
                      >{t('realtime-log-qos', { qos: m.qos })}</span
                    >{/if}
                  {#if m.retain}<span class="chip event fixed" data-testid="message-log-retain">{t('realtime-log-retain')}</span>{/if}
                  {#if m.packet_id != null}<span class="chip ack" data-testid="message-log-packet-id"
                      >{t('realtime-log-packet-id', { id: String(m.packet_id) })}</span
                    >{/if}
                  {#if m.ack_id != null}<span class="chip ack" data-testid="message-log-ack"
                      >{t('realtime-log-ack', { id: String(m.ack_id) })}</span
                    >{/if}
                  <span class="body">{text(m)}</span>
                </span>
              {:else}
                <span class={['text', m.dir !== 'info' && 'mono']} title={text(m)}>{text(m)}</span>
              {/if}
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
  /* A field squeezed narrower than its placeholder (a 1024 px window, a longer language) ends it in `…`. */
  .filter :global(input),
  .add > :global(input) {
    text-overflow: ellipsis;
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
  /* The size heading fills its column (text at the start, as in the artboard); one longer than the column
     (Vietnamese "Kích thước") stays on one line and grows leftward into the message column's free space,
     instead of wrapping out of the 24 px head. */
  .head > .size {
    justify-self: end;
    inline-size: max-content;
    min-inline-size: 100%;
    white-space: nowrap;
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
  /* A row's event chip and ack label before its message; a long event name ends in `…` (title whole). */
  .tagged {
    display: flex;
    gap: var(--s1);
    align-items: center;
  }
  .tagged > .body {
    flex: 1 1 0;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .chip {
    flex: 0 1 auto;
    min-inline-size: 0;
    max-inline-size: 50%;
    padding: 0 calc(var(--s1) * 1.25);
    border-radius: var(--r-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--fs-small);
    line-height: var(--lh-tag);
  }
  .chip.event {
    background: var(--badge-bg);
    color: var(--badge-fg);
  }
  .chip.ack {
    flex: none;
    padding: 0;
    color: var(--link);
  }
  /* Short MQTT marks (QoS, retained) keep their width; the topic gives way first. */
  .chip.fixed {
    flex: none;
  }
  .row[aria-selected='true'] .chip {
    color: var(--sel-fg);
  }
  /* Socket.IO listeners: chips that wrap, the add field last; scrolls past a few lines. */
  .listeners {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: var(--s1) var(--s2);
    align-items: center;
    max-block-size: calc(var(--s5) * 4);
    overflow-y: auto;
    padding: var(--s1) var(--s3);
    border-block-end: var(--hairline) solid var(--sep);
  }
  .cap {
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s1) var(--s2);
    min-inline-size: 0;
    margin: 0;
    padding: 0;
  }
  .chips > li {
    display: flex;
    min-inline-size: 0;
    list-style: none;
  }
  /* Grows into the row's free space up to a bound, so a longer placeholder still reads whole. */
  .add {
    display: flex;
    flex: 1 1 calc(var(--s5) * 7);
    min-inline-size: 0;
    max-inline-size: calc(var(--s5) * 12);
  }
  .add > :global(input) {
    flex: 1;
    min-inline-size: 0;
    background: var(--field-bg);
    color: var(--fg);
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
  /* The owner's side parts (MQTT Subscriptions, then Connection) stacked. */
  .side {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: var(--s3);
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
