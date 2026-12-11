import { get, writable, type Readable } from 'svelte/store';
import type { ErrorInfo, HistoryCursor, HistorySummary } from '../bindings';
import { errorInfo, ipc } from '../ipc';
import { historyNow, historySelected } from './history-view';
import { notify } from './notify';

// The history list of the open workspace (`history_list`, newest first). While the list is shown
// (`historyEntries` subscribed) it follows `history://changed`, searches `historyText` 150 ms after the
// last keystroke and pages with the `next` cursor. A history store that cannot be opened
// (`history.unavailable`, `history.too_new`) is kept in `historyError` and not asked again until the
// history changes or the list is shown again. The picked entry is let go once it is no longer stored
// (deleted or cleared).

const DEBOUNCE_MS = 150;
const PAGE = 50;
/** Errors that mean the history store itself is off, not this one call. */
const OFF = new Set(['history.unavailable', 'history.too_new']);

/** Text of the sidebar's search field. */
export const historyText = writable('');

const loading = writable(false);
const error = writable<ErrorInfo | null>(null);
const entries = writable<HistorySummary[]>([], start);

let next: HistoryCursor | null = null;
/** Bumped by every first-page load and by closing the list: answers of an older generation are dropped. */
let generation = 0;
let timer: ReturnType<typeof setTimeout> | undefined;

function start() {
  let shown = true;
  error.set(null);
  void reload();
  let first = true;
  const stopText = historyText.subscribe(() => {
    if (first) {
      first = false;
      return;
    }
    clearTimeout(timer);
    if (!get(error)) timer = setTimeout(() => void reload(), DEBOUNCE_MS);
  });
  const unlisten = ipc.listen('history://changed', () => {
    if (!shown) return;
    historyNow.set(Date.now());
    void reload();
  });
  return () => {
    shown = false;
    clearTimeout(timer);
    generation++;
    next = null;
    loading.set(false);
    // Shown again, the list asks again: an error from before must not keep it from subscribing.
    error.set(null);
    stopText();
    void unlisten.then((stop) => stop());
  };
}

async function list(before: HistoryCursor | null) {
  const text = get(historyText).trim();
  return ipc.call('history_list', { query: { text: text || null, request_id: null, before, limit: PAGE } });
}

/** Lists the first page again for the current text. */
async function reload(): Promise<void> {
  clearTimeout(timer);
  const mine = ++generation;
  loading.set(true);
  try {
    const page = await list(null);
    if (mine !== generation) return;
    entries.set(page.entries);
    next = page.next ?? null;
    error.set(null);
    void dropGone(page.entries);
  } catch (e) {
    if (mine !== generation) return;
    const info = errorInfo(e);
    if (!OFF.has(info.code)) {
      notify.error(info);
      return;
    }
    entries.set([]);
    next = null;
    error.set(info);
  } finally {
    if (mine === generation) loading.set(false);
  }
}

/** Lets go of the picked entry when the store no longer has it; one the page does not show (searched
 *  out, further down) is asked for. */
async function dropGone(shown: HistorySummary[]) {
  const picked = get(historySelected);
  if (!picked || shown.some((e) => e.id === picked.id)) return;
  try {
    await ipc.call('history_get', { id: picked.id });
  } catch (e) {
    if (errorInfo(e).code === 'history.not_found' && get(historySelected)?.id === picked.id) historySelected.set(null);
  }
}

/** Appends the page after the last entry shown; does nothing while loading or after the last page. */
export async function loadMoreHistory(): Promise<void> {
  if (!next || get(loading) || get(error)) return;
  const mine = generation;
  loading.set(true);
  try {
    const page = await list(next);
    if (mine !== generation) return;
    entries.update((shown) => [...shown, ...page.entries]);
    next = page.next ?? null;
  } catch (e) {
    if (mine === generation) notify.error(errorInfo(e));
  } finally {
    if (mine === generation) loading.set(false);
  }
}

/** Entries shown, newest first. */
export const historyEntries: Readable<HistorySummary[]> = { subscribe: entries.subscribe };
/** A list call is in flight. */
export const historyLoading: Readable<boolean> = { subscribe: loading.subscribe };
/** Why the history store is off, or `null`. */
export const historyError: Readable<ErrorInfo | null> = { subscribe: error.subscribe };
