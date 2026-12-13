<script lang="ts">
  // The message log of a realtime session (WebSocket, SSE): a virtual list of rows (direction, time,
  // message, size) that follows its tail while scrolled to the bottom, a text filter and a direction
  // switch, Clear (the view and the engine's log), and the selected message in full beside it.
  import { untrack } from 'svelte';
  import type { MessageBody, SessionMessage } from '../../bindings';
  import { currentLang, t } from '../../i18n';
  import { formatSize } from '../../i18n/format';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import VirtualList from '../../ui/VirtualList.svelte';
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
  }

  let { tabId, rows, closed = null, clear: clearAll, onClear }: Props = $props();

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

  const shown = $derived.by(() => {
    const q = query.toLocaleLowerCase();
    return rows.filter((m) => (dir === 'all' || m.dir === dir) && (!q || m.preview.toLocaleLowerCase().includes(q)));
  });
  const selectedIndex = $derived(shown.findIndex((m) => m.seq === selectedSeq));

  // New rows while at the bottom bring the newest into view.
  const newest = () => rows.at(-1)?.seq ?? -1;
  let seen = untrack(newest);
  $effect(() => {
    const grew = newest() > seen;
    seen = newest();
    const last = shown.length - 1;
    if (grew && following && last >= 0) untrack(() => list?.scrollToIndex(last));
  });

  function text(m: SessionMessage): string {
    if (m.dir !== 'info') return m.preview;
    if (m.kind === 'open') return t('realtime-log-open', { protocol: m.preview });
    if (m.kind === 'close' && closed) return t('realtime-log-closed', { code: closed.code ?? '', reason: closed.reason ?? '' }).trim();
    return m.preview;
  }

  async function select(m: SessionMessage) {
    selectedSeq = m.seq;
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

<div class="log" data-testid="message-log">
  <div class="main">
    <div class="bar">
      <SearchField bind:value={query} placeholderKey="realtime-log-filter" size="sm" testid="message-log-filter" />
      <Segmented options={DIRS} bind:value={dir} size="sm" label={t('realtime-log-label')} testid="message-log-dir" />
      <Button size="sm" testid="message-log-clear" onclick={clear}>{t('realtime-log-clear')}</Button>
    </div>
    <div class="head" aria-hidden="true">
      <span></span>
      <span>{t('realtime-log-col-time')}</span>
      <span>{t('realtime-log-col-message')}</span>
      <span class="size">{t('realtime-log-col-size')}</span>
    </div>
    <div class="rows" role="listbox" tabindex="0" aria-label={t('realtime-log-label')} bind:this={rowsEl} {onkeydown}>
      <VirtualList
        bind:this={list}
        items={shown}
        rowHeight={MESSAGE_ROW_HEIGHT}
        keep={selectedIndex}
        onscroll={(atEnd) => (following = atEnd)}
      >
        {#snippet row(m: SessionMessage)}
          <!-- svelte-ignore a11y_click_events_have_key_events (↑/↓ are handled by the listbox) -->
          <div
            class={['row', m.dir]}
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
            <span class="mark" aria-hidden="true">{MARK[m.dir]}</span>
            <span class="time">{formatTime(m.at_unix_us, currentLang())}</span>
            <span class="text" title={text(m)}>{text(m)}</span>
            <span class="size">{m.dir === 'info' ? '' : formatSize(m.size)}</span>
          </div>
        {/snippet}
      </VirtualList>
    </div>
  </div>
  {#if detail}
    <aside class="detail" data-testid="message-detail">
      <header>
        <h3>{t('realtime-detail-title')}</h3>
        <span class="caption">{formatTime(detail.message.at_unix_us, currentLang())}</span>
      </header>
      <pre>{detail.body.format === 'binary' ? detail.body.data : prettyBody(detail.body.data)}</pre>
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
  .bar {
    display: flex;
    gap: var(--s2);
    align-items: center;
    padding: var(--s1) var(--s2);
    border-block-end: 1px solid var(--sep);
  }
  .bar > :global(:first-child) {
    flex: 1;
    min-inline-size: 0;
  }
  .head,
  .row {
    display: grid;
    grid-template-columns: var(--s4) calc(var(--s5) * 4.5) minmax(0, 1fr) calc(var(--s5) * 3);
    gap: var(--s2);
    align-items: center;
    padding-inline: var(--s2);
  }
  .head {
    padding-block: var(--s1);
    color: var(--fg-3);
    font-size: var(--fs-small);
    border-block-end: 1px solid var(--sep);
  }
  .rows {
    flex: 1;
    min-block-size: 0;
  }
  .row {
    block-size: var(--row-h-log);
    font-family: var(--mono);
    font-size: var(--fs-mono);
    color: var(--fg);
    border-block-end: 1px solid var(--sep-soft);
    cursor: default;
  }
  .row[aria-selected='true'] {
    background: var(--sel-bg);
    box-shadow: var(--sh-sel-mark);
  }
  .mark {
    text-align: center;
  }
  .sent .mark {
    color: var(--accent);
  }
  .received .mark {
    color: var(--ok);
  }
  .info .mark,
  .info .text {
    color: var(--fg-2);
  }
  .time,
  .size {
    color: var(--fg-2);
  }
  .size {
    text-align: end;
  }
  .text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .detail {
    display: flex;
    flex-direction: column;
    inline-size: calc(var(--s5) * 14);
    min-inline-size: 0;
    border-inline-start: 1px solid var(--sep);
  }
  /* Below 1285 px the message folds under the list instead of beside it. */
  @media (max-width: 1284px) {
    .log {
      flex-direction: column;
    }
    .detail {
      inline-size: auto;
      max-block-size: 40%;
      border-inline-start: 0;
      border-block-start: 1px solid var(--sep);
    }
  }
  .detail header {
    display: flex;
    gap: var(--s2);
    align-items: baseline;
    padding: var(--s2);
    border-block-end: 1px solid var(--sep);
  }
  .detail h3 {
    margin: 0;
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  .caption {
    color: var(--fg-2);
    font-family: var(--mono);
    font-size: var(--fs-small);
  }
  .detail pre {
    flex: 1;
    margin: 0;
    padding: var(--s2);
    overflow: auto;
    font-family: var(--mono);
    font-size: var(--fs-mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
