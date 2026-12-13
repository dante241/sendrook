import { get, writable } from 'svelte/store';
import type { Pane } from '../bindings';
import { errorInfo, ipc, newTabId } from '../ipc';
import { draftKinds } from './draft-kinds';
import { responses } from './responses';
import { notify } from './notify';

/** An open request. `id` is the UI-generated tab id; `requestId` the request it shows. */
export interface Tab {
  id: string;
  requestId: string;
  /** Replaced by the next preview open until edited or opened for good. */
  preview: boolean;
  /** Kept at the start of the bar and skipped by "close others/right/all". */
  pinned: boolean;
  dirty: boolean;
  /** Bumped each time the request is reloaded from disk; its editor then shows the disk version. */
  revision: number;
  /** Method of the request's draft once its editor has loaded it (unsaved changes included), so the tab
   *  and the sidebar row show the method the URL bar shows. */
  method?: string;
  /** A request that exists only in this session (reopened from history) until saved somewhere: its name
   *  and the collection or folder it would go back to. */
  draft?: { name: string; parent: string | null };
}

export type CloseChoice = 'save' | 'discard' | 'cancel';

export interface TabsState {
  items: Tab[];
  /** Tab id of the active tab (the primary pane). */
  active: string | null;
  /** Tab id shown in the secondary pane, if split. */
  secondary: string | null;
  focusedPane: Pane;
  /** Request whose unsaved edits wait for the save/discard/cancel answer before its tab closes. */
  closing: string | null;
}

const EMPTY: TabsState = { items: [], active: null, secondary: null, focusedPane: 'primary', closing: null };

const store = writable<TabsState>(EMPTY);
/** The tab `closing` asks about and who waits for the answer. */
let asking: { tab: string; answer: (choice: CloseChoice) => void } | null = null;
/** How the window saves an unsaved request when its tab closes with "Save" (see `setDraftSaver`). */
let draftSaver: ((tab: Tab) => Promise<boolean>) | null = null;

function update(change: (s: TabsState) => Partial<TabsState>) {
  store.update((s) => ({ ...s, ...change(s) }));
}

/** Pinned tabs first, keeping the relative order of each group. */
function ordered(items: Tab[]): Tab[] {
  return [...items.filter((t) => t.pinned), ...items.filter((t) => !t.pinned)];
}

/** Takes tabs `ids` out of the bar; `closeResponses` also frees their responses in the engine. */
function remove(ids: Set<string>, closeResponses = true) {
  if (closeResponses) for (const id of ids) void responses.close(id);
  update((s) => {
    const index = s.items.findIndex((t) => t.id === s.active);
    const items = s.items.filter((t) => !ids.has(t.id));
    let active = s.active;
    if (active !== null && ids.has(active)) {
      active = (items[Math.min(Math.max(index, 0), items.length - 1)] ?? null)?.id ?? null;
    }
    const secondary = s.secondary !== null && ids.has(s.secondary) ? null : s.secondary;
    return { items, active, secondary, focusedPane: secondary ? s.focusedPane : 'primary' };
  });
}

/** Shows request `requestId` in its tab (made first when none shows it); returns the tab id. */
function ensureOpen(requestId: string, preview: boolean): string {
  const existing = get(store).items.find((t) => t.requestId === requestId);
  if (existing) {
    update((s) => ({
      items: preview ? s.items : s.items.map((t) => (t.id === existing.id ? { ...t, preview: false } : t)),
      active: existing.id,
    }));
    return existing.id;
  }
  const tab: Tab = { id: newTabId(), requestId, preview, pinned: false, dirty: false, revision: 0 };
  update((s) => {
    const replace = preview ? s.items.findIndex((t) => t.preview && !t.dirty) : -1;
    const items = [...s.items];
    if (replace >= 0) items.splice(replace, 1, tab);
    else items.push(tab);
    return { items, active: tab.id };
  });
  return tab.id;
}

export const tabs = {
  subscribe: store.subscribe,
  /** Opens request `requestId` in the preview tab (replacing the previous preview); returns the tab id. */
  openPreview(requestId: string): string {
    return ensureOpen(requestId, true);
  },
  /** Opens request `requestId` as a permanent tab; returns the tab id. */
  openPinned(requestId: string): string {
    return ensureOpen(requestId, false);
  },
  /**
   * Opens the unsaved request `requestId` (named `name`, belonging under `parent`) in a new active tab
   * whose id is `viewId`, the id its response was opened under.
   */
  openUnsaved(viewId: string, requestId: string, name: string, parent: string | null): string {
    const tab: Tab = { id: viewId, requestId, preview: false, pinned: false, dirty: false, revision: 0, draft: { name, parent } };
    update((s) => ({ items: [...s.items.filter((t) => t.id !== viewId), tab], active: viewId }));
    return viewId;
  },
  /** The unsaved request `requestId` was saved into the workspace: its tabs become ordinary ones. */
  markSaved(requestId: string) {
    update((s) => ({
      items: s.items.map((t) => (t.requestId === requestId ? { ...t, draft: undefined, dirty: false } : t)),
    }));
  },
  /** The tab's unsaved request, if it shows one (see `Tab.draft`). */
  draftOf(tabId: string | null): Tab['draft'] {
    return get(store).items.find((t) => t.id === tabId)?.draft;
  },
  /** Request shown by tab `tabId`. */
  requestOf(tabId: string | null): string | null {
    return get(store).items.find((t) => t.id === tabId)?.requestId ?? null;
  },
  pin(id: string, pinned = true) {
    update((s) => ({ items: ordered(s.items.map((t) => (t.id === id ? { ...t, pinned, preview: false } : t))) }));
  },
  close(id: string) {
    remove(new Set([id]));
  },
  /** Closes every tab showing one of `requestIds` (deleted or gone from disk). */
  closeRequests(requestIds: Iterable<string>) {
    const gone = new Set(requestIds);
    remove(new Set(get(store).items.filter((t) => gone.has(t.requestId)).map((t) => t.id)));
  },
  /** Takes tab `id` out without freeing its response: another window now owns it. */
  drop(id: string) {
    remove(new Set([id]), false);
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
  /** Adds tab `tab` (taken over from another window, keeping its id) and makes it active. */
  adopt(tab: Tab) {
    update((s) => ({ items: ordered([...s.items.filter((t) => t.id !== tab.id), tab]), active: tab.id }));
  },
  activate(id: string) {
    update((s) => (s.items.some((t) => t.id === id) ? { active: id } : {}));
  },
  /** Shows tab `id` in the secondary pane (`null` closes the split). */
  setSecondary(id: string | null) {
    update((s) => {
      const secondary = id !== null && s.items.some((t) => t.id === id) ? id : null;
      return { secondary, focusedPane: secondary ? s.focusedPane : 'primary' };
    });
  },
  focusPane(pane: Pane) {
    update((s) => ({ focusedPane: pane === 'secondary' && !s.secondary ? 'primary' : pane }));
  },
  /** Marks the unsaved edits of request `requestId` on its tabs; an edited preview tab becomes permanent. */
  markDirty(requestId: string, dirty = true) {
    update((s) => ({
      items: s.items.map((t) => (t.requestId === requestId ? { ...t, dirty, preview: dirty ? false : t.preview } : t)),
    }));
  },
  /** Records the method of request `requestId`'s draft on its tab (see `Tab.method`). */
  setMethod(requestId: string, method: string) {
    if (!get(store).items.some((t) => t.requestId === requestId && t.method !== method)) return;
    update((s) => ({ items: s.items.map((t) => (t.requestId === requestId ? { ...t, method } : t)) }));
  },
  /** Signals that requests `requestIds` changed on disk: their non-dirty tabs reload their content.
   *  Dirty tabs are left alone: their edits go through the conflict dialog instead. */
  reload(requestIds: Iterable<string>) {
    const changed = new Set(requestIds);
    update((s) => ({
      items: s.items.map((t) => (changed.has(t.requestId) && !t.dirty ? { ...t, revision: t.revision + 1 } : t)),
    }));
  },
  /** Tabs with unsaved edits, in bar order. */
  dirtyTabs(): Tab[] {
    return get(store).items.filter((t) => t.dirty);
  },
  /**
   * Asks (via `closing`) what to do with the unsaved edits of tab `id`'s request; resolves once the answer
   * was carried out: saved or discarded (and the tab closed), or cancelled.
   */
  ask(id: string): Promise<CloseChoice> {
    const tab = get(store).items.find((t) => t.id === id);
    if (!tab) return Promise.resolve('cancel');
    asking?.answer('cancel');
    return new Promise((answer) => {
      asking = { tab: id, answer };
      update(() => ({ closing: tab.requestId }));
    });
  },
  /** Closes tab `id`, first asking when it has unsaved edits. */
  requestClose(id: string) {
    const tab = get(store).items.find((t) => t.id === id);
    if (tab?.dirty) void tabs.ask(id);
    else if (tab) tabs.close(id);
  },
  /** Answer to the unsaved-edits question raised by `ask`. */
  async resolveClose(choice: CloseChoice) {
    const pending = asking;
    const requestId = get(store).closing;
    asking = null;
    update(() => ({ closing: null }));
    if (!pending || !requestId) return;
    if (choice === 'cancel') return pending.answer('cancel');
    const draft = get(store).items.find((t) => t.id === pending.tab && t.draft);
    if (choice === 'save' && draft) {
      // An unsaved request has nowhere to be saved yet: the window asks where, and the tab closes once it is.
      const saved = draftSaver ? await draftSaver(draft) : false;
      if (saved) tabs.close(pending.tab);
      return pending.answer(saved ? 'save' : 'cancel');
    }
    try {
      await ipc.call(choice === 'save' ? 'request_save' : 'request_discard', { id: requestId });
      // A discarded draft takes its kind with it: the tree's saved kind is the request's again. A saved
      // one keeps it, as it now is the saved kind.
      if (choice === 'discard') draftKinds.forget([requestId]);
      tabs.markDirty(requestId, false);
      tabs.close(pending.tab);
      pending.answer(choice);
    } catch (e) {
      notify.error(errorInfo(e));
      pending.answer('cancel');
    }
  },
  /**
   * Sets how the window saves an unsaved request (reopened from history) when its tab closes with
   * "Save": resolves whether it was saved. Returns the undo.
   */
  setDraftSaver(save: (tab: Tab) => Promise<boolean>): () => void {
    draftSaver = save;
    return () => {
      if (draftSaver === save) draftSaver = null;
    };
  },
  /** Replaces the open tabs (session restore); `active` defaults to the first. */
  restore(items: Tab[], active: string | null, panes: { secondary?: string | null; focusedPane?: Pane } = {}) {
    asking?.answer('cancel');
    asking = null;
    const sorted = ordered(items);
    const secondary = panes.secondary && sorted.some((t) => t.id === panes.secondary) ? panes.secondary : null;
    store.set({
      items: sorted,
      active: active ?? sorted[0]?.id ?? null,
      secondary,
      focusedPane: secondary ? (panes.focusedPane ?? 'primary') : 'primary',
      closing: null,
    });
  },
};
