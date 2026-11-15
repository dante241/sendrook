import { get, writable } from 'svelte/store';
import { errorInfo, ipc } from '../ipc';
import { responses } from './responses';
import { toasts } from './toasts';

/** An open request; the tab id is the request id. */
export interface Tab {
  id: string;
  /** Replaced by the next preview open until edited or opened for good. */
  preview: boolean;
  /** Kept at the start of the bar and skipped by "close others/right/all". */
  pinned: boolean;
  dirty: boolean;
  /** Bumped each time the request is reloaded from disk; its editor then shows the disk version. */
  revision: number;
}

export interface TabsState {
  items: Tab[];
  active: string | null;
  /** Dirty tab waiting for the save/discard/cancel answer before closing. */
  closing: string | null;
}

const store = writable<TabsState>({ items: [], active: null, closing: null });

function update(change: (s: TabsState) => Partial<TabsState>) {
  store.update((s) => ({ ...s, ...change(s) }));
}

/** Pinned tabs first, keeping the relative order of each group. */
function ordered(items: Tab[]): Tab[] {
  return [...items.filter((t) => t.pinned), ...items.filter((t) => !t.pinned)];
}

function remove(ids: Set<string>) {
  for (const id of ids) void responses.close(id);
  update((s) => {
    const index = s.items.findIndex((t) => t.id === s.active);
    const items = s.items.filter((t) => !ids.has(t.id));
    let active = s.active;
    if (active !== null && ids.has(active)) {
      active = (items[Math.min(Math.max(index, 0), items.length - 1)] ?? null)?.id ?? null;
    }
    return { items, active };
  });
}

function ensureOpen(id: string, preview: boolean) {
  update((s) => {
    const existing = s.items.find((t) => t.id === id);
    if (existing) {
      const items = preview ? s.items : s.items.map((t) => (t.id === id ? { ...t, preview: false } : t));
      return { items, active: id };
    }
    const tab: Tab = { id, preview, pinned: false, dirty: false, revision: 0 };
    const replace = preview ? s.items.findIndex((t) => t.preview && !t.dirty) : -1;
    const items = [...s.items];
    if (replace >= 0) items.splice(replace, 1, tab);
    else items.push(tab);
    return { items, active: id };
  });
}

export const tabs = {
  subscribe: store.subscribe,
  /** Opens `id` in the preview tab (replacing the previous preview). */
  openPreview(id: string) {
    ensureOpen(id, true);
  },
  /** Opens `id` as a permanent tab. */
  openPinned(id: string) {
    ensureOpen(id, false);
  },
  pin(id: string, pinned = true) {
    update((s) => ({ items: ordered(s.items.map((t) => (t.id === id ? { ...t, pinned, preview: false } : t))) }));
  },
  close(id: string) {
    remove(new Set([id]));
  },
  closeOthers(id: string) {
    remove(new Set(get(store).items.filter((t) => t.id !== id && !t.pinned).map((t) => t.id)));
  },
  closeRight(id: string) {
    const items = get(store).items;
    const from = items.findIndex((t) => t.id === id);
    remove(new Set(items.slice(from + 1).filter((t) => !t.pinned).map((t) => t.id)));
  },
  closeAll() {
    remove(new Set(get(store).items.filter((t) => !t.pinned).map((t) => t.id)));
  },
  /** Moves tab `id` to `index`, staying inside its pinned/unpinned group. */
  move(id: string, index: number) {
    update((s) => {
      const tab = s.items.find((t) => t.id === id);
      if (!tab) return {};
      const items = s.items.filter((t) => t.id !== id);
      items.splice(Math.max(0, Math.min(index, items.length)), 0, tab);
      return { items: ordered(items) };
    });
  },
  activate(id: string) {
    update((s) => (s.items.some((t) => t.id === id) ? { active: id } : {}));
  },
  /** Marks unsaved edits; an edited preview tab becomes permanent. */
  markDirty(id: string, dirty = true) {
    update((s) => ({
      items: s.items.map((t) => (t.id === id ? { ...t, dirty, preview: dirty ? false : t.preview } : t)),
    }));
  },
  /** Signals that the open, non-dirty tabs among `ids` changed on disk and must reload their content.
   *  Dirty tabs are left alone: their edits go through the conflict dialog instead. */
  reload(ids: Iterable<string>) {
    const changed = new Set(ids);
    update((s) => ({
      items: s.items.map((t) => (changed.has(t.id) && !t.dirty ? { ...t, revision: t.revision + 1 } : t)),
    }));
  },
  /** Closes `id`, first asking (via `closing`) when it has unsaved edits. */
  requestClose(id: string) {
    const tab = get(store).items.find((t) => t.id === id);
    if (tab?.dirty) update(() => ({ closing: id }));
    else if (tab) tabs.close(id);
  },
  /** Answer to the unsaved-edits question raised by `requestClose`. */
  async resolveClose(choice: 'save' | 'discard' | 'cancel') {
    const id = get(store).closing;
    update(() => ({ closing: null }));
    if (!id || choice === 'cancel') return;
    try {
      await ipc.call(choice === 'save' ? 'request_save' : 'request_discard', { id });
      tabs.close(id);
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  },
  /** Replaces the open tabs (session restore); `active` defaults to the first. */
  restore(items: Tab[], active: string | null) {
    store.set({ items: ordered(items), active: active ?? items[0]?.id ?? null, closing: null });
  },
};
