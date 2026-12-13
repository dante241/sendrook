// The kind of each request's draft as the window last saw it. A kind change is an unsaved draft edit, while
// the tree the engine sends carries the saved kind; the workspace tree shows these kinds on top of it, so
// the pane's editor, its badge and ⌘↵ follow the draft until it is saved, discarded or reloaded from disk.

import { writable } from 'svelte/store';
import type { RequestDraft_Serialize, RequestKind } from '../bindings';

const store = writable<ReadonlyMap<string, RequestKind>>(new Map());

export const draftKinds = {
  subscribe: store.subscribe,
  /** Records the kind of `draft`, request `id`'s draft as an edit, save, discard or conflict answer left it. */
  note(id: string, draft: RequestDraft_Serialize) {
    const kind = draft.request.kind ?? 'http';
    store.update((m) => (m.get(id) === kind ? m : new Map(m).set(id, kind)));
  },
  /** Forgets `ids` (reloaded from disk or deleted): the tree's kind is theirs again. */
  forget(ids: readonly string[]) {
    store.update((m) => {
      if (!ids.some((id) => m.has(id))) return m;
      const next = new Map(m);
      for (const id of ids) next.delete(id);
      return next;
    });
  },
  /** Forgets every draft kind (another workspace is loaded). */
  clear() {
    store.set(new Map());
  },
};
