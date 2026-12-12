// The session console as the panel sees it: a revision-stamped snapshot of the engine's shared
// console, refreshed on `console://changed` only while open. The global listener is held while the
// window's UI subscribes to the store and while the panel is open, so it is attached before the
// first read and no change is lost; events at or below the snapshot revision are already
// reflected, and a burst of newer ones is coalesced into a single reload.

import { writable } from 'svelte/store';
import type { ConsoleEntry_Serialize, ConsoleFilter_Serialize, ConsoleSummary_Serialize } from '../bindings';
import { errorInfo, ipc, type Unlisten } from '../ipc';
import { notify } from './notify';

export type ConsoleFilter = ConsoleFilter_Serialize;

export interface ConsoleState {
  open: boolean;
  filter: ConsoleFilter;
  /** Entries matching `filter`, newest first, as the engine listed them. */
  entries: ConsoleSummary_Serialize[];
  /** Entries in the console regardless of the filter. */
  total: number;
  /** Entries at the engine's `error` level regardless of the filter (the Errors count). */
  errors: number;
  evicted: number;
  /** Revision the entries were read at; `-1` before the first read. */
  revision: number;
  selected: string | null;
  detail: ConsoleEntry_Serialize | null;
  /** Bumped once per refresh that brought entries the previous snapshot did not have. */
  arrivals: number;
  /** Sends of this window that failed (`errors`) or completed with warnings while the panel was closed; opening it clears both. */
  unseen: { errors: number; warnings: number };
}

const NO_FILTER: ConsoleFilter = { query: '', outcome: null, level: null };
const NONE_UNSEEN = { errors: 0, warnings: 0 };

function initial(): ConsoleState {
  return { open: false, filter: NO_FILTER, entries: [], total: 0, errors: 0, evicted: 0, revision: -1, selected: null, detail: null, arrivals: 0, unseen: NONE_UNSEEN };
}

/** The engine's `error` level: a failed send, or a script that logged a warning or an error. */
export function isError(e: ConsoleSummary_Serialize): boolean {
  return e.outcome === 'failed' || e.script_logs.some((l) => l.level === 'warn' || l.level === 'error');
}

let state = initial();
/** Mounted UI holds the listener for as long as it subscribes. */
const store = writable<ConsoleState>(state, () => {
  void hold();
  return release;
});

function update(fn: (s: ConsoleState) => ConsoleState): void {
  state = fn(state);
  store.set(state);
}

let listener: Promise<Unlisten> | null = null;
/** Store subscription plus an open panel; the listener lives while either holds it. */
let holders = 0;

function hold(): Promise<unknown> {
  holders++;
  listener ??= ipc.listen<{ revision: number }>('console://changed', (p) => onChanged(p.revision));
  return listener;
}

function release(): void {
  if (--holders > 0 || !listener) return;
  const pending = listener;
  listener = null;
  void pending.then((off) => off());
}

let selecting = 0;
/** Bumped on open/close so reads of an old session are dropped. */
let session = 0;
/** Highest revision announced by an event and not yet read. */
let wanted = -1;
/** A reload must happen regardless of revisions (filter changed). */
let dirty = false;
let timer: ReturnType<typeof setTimeout> | null = null;
let reading: Promise<void> | null = null;

export function isEmpty(f: ConsoleFilter) {
  return f.query === '' && f.outcome === null && f.level === null;
}

/** Reads the console once; with a filter, the unfiltered list supplies the total. */
async function read(): Promise<void> {
  const mine = session;
  const filter = state.filter;
  dirty = false;
  // Only changes announced after this read starts can still be ahead of what it returns.
  wanted = -1;
  try {
    const [all, shown] = isEmpty(filter)
      ? await ipc.call('console_list', { filter }).then((s) => [s, s] as const)
      : await Promise.all([ipc.call('console_list', { filter: NO_FILTER }), ipc.call('console_list', { filter })]);
    // Closed meanwhile, the filter moved on, or a clear already superseded this read.
    if (mine !== session || filter !== state.filter) return;
    const revision = Math.min(all.revision, shown.revision);
    if (revision < state.revision) return;
    const selected = state.selected;
    const before = state.entries.find((e) => e.id === selected);
    const after = shown.entries.find((e) => e.id === selected);
    update((s) => {
      const known = new Set(s.entries.map((e) => e.id));
      const fresh = s.revision >= 0 && shown.entries.some((e) => !known.has(e.id));
      return {
        ...s,
        entries: shown.entries,
        total: all.entries.length,
        errors: all.entries.filter(isError).length,
        evicted: shown.evicted_count,
        revision,
        selected: after ? s.selected : null,
        detail: after ? s.detail : null,
        arrivals: fresh ? s.arrivals + 1 : s.arrivals,
      };
    });
    // The shown detail is a copy of the entry: re-read it when its summary moved (it finished).
    if (selected !== null && after && JSON.stringify(before) !== JSON.stringify(after)) void loadDetail(selected);
  } catch (e) {
    if (mine === session) notify.error(errorInfo(e));
  }
}

function schedule() {
  if (timer || reading || !state.open) return;
  // One macrotask of slack lets a burst of events land before the read starts.
  timer = setTimeout(() => {
    timer = null;
    if (!state.open) return;
    reading = read().finally(() => {
      reading = null;
      if (state.open && (dirty || wanted > state.revision)) schedule();
    });
  }, 0);
}

function onChanged(revision: number) {
  if (!state.open || revision <= state.revision) return;
  wanted = Math.max(wanted, revision);
  schedule();
}

async function open(): Promise<void> {
  if (state.open) return;
  const mine = ++session;
  wanted = -1;
  update((s) => ({ ...s, open: true, revision: -1, arrivals: 0, unseen: NONE_UNSEEN }));
  await hold();
  if (mine !== session) return;
  reading = read();
  await reading;
  reading = null;
  if (state.open && (dirty || wanted > state.revision)) schedule();
}

function close(): void {
  session++;
  if (timer) clearTimeout(timer);
  timer = null;
  dirty = false;
  wanted = -1;
  if (!state.open) return;
  update((s) => ({ ...s, open: false }));
  release();
}

function setFilter(f: ConsoleFilter): void {
  update((s) => ({ ...s, filter: { query: f.query, outcome: f.outcome ?? null, level: f.level ?? null } }));
  if (!state.open) return;
  dirty = true;
  schedule();
}

async function select(id: string): Promise<void> {
  update((s) => ({ ...s, selected: id, detail: s.detail?.id === id ? s.detail : null }));
  await loadDetail(id);
}

/** Reads entry `id` into `detail` unless another selection or reload superseded it meanwhile. */
async function loadDetail(id: string): Promise<void> {
  const mine = ++selecting;
  try {
    const detail = await ipc.call('console_get', { id });
    if (mine === selecting && state.selected === id) update((s) => ({ ...s, detail }));
  } catch (e) {
    if (mine === selecting) notify.error(errorInfo(e));
  }
}

async function clear(): Promise<void> {
  try {
    const revision = await ipc.call('console_clear');
    update((s) => ({ ...s, entries: [], total: 0, errors: 0, revision: Math.max(s.revision, revision), selected: null, detail: null }));
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Counts a finished send of this window the console logged as failed or warned about, unless the panel shows it already. */
function noteSend(kind: 'error' | 'warning'): void {
  if (state.open) return;
  update((s) => ({
    ...s,
    unseen: kind === 'error' ? { ...s.unseen, errors: s.unseen.errors + 1 } : { ...s.unseen, warnings: s.unseen.warnings + 1 },
  }));
}

async function copy(ids: string[]): Promise<void> {
  try {
    const text = await ipc.call('console_copy', { ids });
    await navigator.clipboard.writeText(text);
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

export const console = {
  subscribe: store.subscribe,
  get isOpen(): boolean {
    return state.open;
  },
  open,
  close,
  setFilter,
  select,
  clear,
  noteSend,
  async copySelected(): Promise<void> {
    if (state.selected !== null) await copy([state.selected]);
  },
  async copyFiltered(): Promise<void> {
    await copy(state.entries.map((e) => e.id));
  },
};
