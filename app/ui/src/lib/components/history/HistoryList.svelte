<script lang="ts">
  import type { HistorySummary } from '../../bindings';
  import { currentLang, t, tCode } from '../../i18n';
  import { historyEntries, historyError, historyLoading, historyText, loadMoreHistory } from '../../stores/history';
  import { historyNow, historySelected } from '../../stores/history-view';
  import { settings } from '../../stores/settings';
  import Empty from '../../ui/Empty.svelte';
  import VirtualList from '../../ui/VirtualList.svelte';
  import HistoryRow from './HistoryRow.svelte';
  import { HISTORY_ROW_PX, HISTORY_SEC_PX } from './history-rows';

  // The history list of the sidebar: entries grouped under Today / Yesterday / a date (counted from
  // `historyNow`), two-line rows (method, name, time; preview · status or error code), picked with the
  // mouse or ↑/↓ (Enter moves to the entry's view), the next page loaded at the end of the scroll, and
  // the retention limits in the footer.

  type Item = { kind: 'sec'; label: string } | { kind: 'row'; entry: HistorySummary; index: number };

  const DAY_MS = 86_400_000;
  /** Rows left below the viewport when the next page is asked for. */
  const PREFETCH_PX = HISTORY_ROW_PX * 4;

  let list = $state<{ scrollToIndex: (index: number) => void }>();
  let listbox = $state<HTMLElement>();

  const startOfDay = (ms: number) => {
    const d = new Date(ms);
    return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  };

  const timeFormat = $derived(new Intl.DateTimeFormat(currentLang(), { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }));

  function dayLabel(day: number, today: number, lang: string): string {
    const ago = Math.round((today - day) / DAY_MS);
    if (ago === 0) return t('history-today');
    if (ago === 1) return t('history-yesterday');
    const sameYear = new Date(day).getFullYear() === new Date(today).getFullYear();
    return new Intl.DateTimeFormat(lang, { day: 'numeric', month: 'short', year: sameYear ? undefined : 'numeric' }).format(day);
  }

  const items = $derived.by(() => {
    const lang = currentLang();
    const today = startOfDay($historyNow);
    const out: Item[] = [];
    let day: number | null = null;
    $historyEntries.forEach((entry, index) => {
      const d = startOfDay(entry.started_unix_ms);
      if (d !== day) {
        day = d;
        out.push({ kind: 'sec', label: dayLabel(d, today, lang) });
      }
      out.push({ kind: 'row', entry, index });
    });
    return out;
  });

  const selectedId = $derived($historySelected?.id ?? null);
  /** Position in `items` of the picked entry, kept in the DOM while it scrolls away. */
  const selectedItem = $derived(items.findIndex((i) => i.kind === 'row' && i.entry.id === selectedId));

  const days = $derived($settings?.history?.max_days ?? 30);
  const kept = $derived($settings?.history?.max_entries ?? 5000);
  const searching = $derived($historyText.trim() !== '');

  function pick(entry: HistorySummary) {
    historySelected.set(entry);
    listbox?.focus();
  }

  function onKey(e: KeyboardEvent) {
    const entries = $historyEntries;
    if (e.key === 'Enter') {
      if (!$historySelected) return;
      e.preventDefault();
      document.querySelector<HTMLElement>('[data-testid="history-view"]')?.focus();
      return;
    }
    if ((e.key !== 'ArrowDown' && e.key !== 'ArrowUp') || entries.length === 0) return;
    e.preventDefault();
    const at = entries.findIndex((x) => x.id === selectedId);
    const step = e.key === 'ArrowDown' ? 1 : -1;
    const next = at < 0 ? (step > 0 ? 0 : entries.length - 1) : Math.min(entries.length - 1, Math.max(0, at + step));
    historySelected.set(entries[next]);
    const item = items.findIndex((i) => i.kind === 'row' && i.index === next);
    if (item >= 0) list?.scrollToIndex(item);
  }

  function onScroll(e: Event) {
    const el = e.target as HTMLElement;
    if (el.scrollTop + el.clientHeight >= el.scrollHeight - PREFETCH_PX) void loadMoreHistory();
  }
</script>

<!-- Keys reach the list from the focused listbox inside it. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="hist" data-testid="history-list" onkeydown={onKey} onscrollcapture={onScroll}>
  {#if $historyError}
    <Empty side tone="error" data-testid="history-unavailable">
      <b>{tCode($historyError.code, $historyError.detail)}</b>
      <code>{$historyError.code}</code>
    </Empty>
  {:else if items.length === 0}
    {#if !$historyLoading}
      {#if searching}
        <Empty side data-testid="history-no-match">{t('history-no-match', { query: $historyText.trim() })}</Empty>
      {:else}
        <Empty side data-testid="history-empty">
          <b>{t('history-empty')}</b>
          <span>{t('history-empty-hint')}</span>
        </Empty>
      {/if}
    {/if}
  {:else}
    <div
      class="rows"
      role="listbox"
      tabindex="0"
      aria-label={t('history-list-label')}
      aria-activedescendant={selectedId ? `history-${selectedId}` : undefined}
      bind:this={listbox}
    >
      <VirtualList
        {items}
        rowHeight={(item: Item) => (item.kind === 'sec' ? HISTORY_SEC_PX : HISTORY_ROW_PX)}
        row={historyItem}
        keep={selectedItem}
        bind:this={list}
      />
    </div>
  {/if}
</div>
<div class="bar bot foot" data-testid="history-footer">{t('history-footer', { days, entries: kept })}</div>

{#snippet historyItem(item: Item)}
  {#if item.kind === 'sec'}
    <div class="sec" role="presentation" data-testid="history-section">{item.label}</div>
  {:else}
    <HistoryRow
      entry={item.entry}
      time={timeFormat.format(item.entry.started_unix_ms)}
      selected={item.entry.id === selectedId}
      onpick={() => pick(item.entry)}
    />
  {/if}
{/snippet}

<style>
  .hist {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-block-size: 0;
  }
  .rows {
    flex: 1;
    min-block-size: 0;
    padding-inline: calc(var(--s1) * 2.5);
    outline-offset: calc(var(--hairline) * -2);
  }
  .sec {
    block-size: var(--row-history-sec);
    box-sizing: border-box;
    align-items: flex-end;
  }
  /* One line in the 28 px bar: a narrow sidebar ends it with an ellipsis rather than wrapping. */
  .foot {
    flex-shrink: 0;
    padding-inline: calc(var(--s1) * 3.5);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
</style>
