// What the History view shows, shared by its parts in the sidebar (the list), the toolbar (mode, Open,
// Save to Collection) and the content area (the entry or the comparison).
import { writable } from 'svelte/store';
import type { HistorySummary } from '../bindings';

/** The entry picked in the list. */
export const historySelected = writable<HistorySummary | null>(null);
/** What the content area shows of the picked entry. */
export const historyMode = writable<'request' | 'response' | 'compare'>('response');
/** The moment "Today" and "Yesterday" are counted from (unix ms). */
export const historyNow = writable<number>(Date.now());
