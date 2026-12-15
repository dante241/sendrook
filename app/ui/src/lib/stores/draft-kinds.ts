// The kind of each request's draft as the window last saw it. A kind change is an unsaved draft edit, while
// the tree the engine sends carries the saved kind; the workspace tree shows these kinds on top of it, so
// the pane's editor, its badge and ⌘↵ follow the draft until it is saved, discarded or reloaded from disk.

import { writable } from 'svelte/store';
import type { RequestDraft_Serialize, RequestKind } from '../bindings';

const store = writable<ReadonlyMap<string, RequestKind>>(new Map());

/** Counts notes, so a draft read earlier can be told from one noted since. */
let stamp = 0;
/** The draft each request's last note carried, with its stamp: the editor a kind change swaps in shows
 *  it rather than the draft the pane opened with, which misses every edit made since. */
const drafts = new Map<string, { draft: RequestDraft_Serialize; at: number }>();

export const draftKinds = {
  subscribe: store.subscribe,
  /** Records the kind of `draft`, request `id`'s draft as an edit, save, discard or conflict answer left it. */
  note(id: string, draft: RequestDraft_Serialize) {
    drafts.set(id, { draft, at: ++stamp });
    const kind = draft.request.kind ?? 'http';
    store.update((m) => (m.get(id) === kind ? m : new Map(m).set(id, kind)));
  },
  /** The current stamp: a draft read now is older than any noted after it. */
  stamp(): number {
    return stamp;
  },
  /** Request `id`'s draft as last noted, when that note came after stamp `since`. */
  newer(id: string, since: number): RequestDraft_Serialize | null {
    const noted = drafts.get(id);
    return noted && noted.at > since ? noted.draft : null;
  },
  /** Forgets `ids` (reloaded from disk or deleted): the tree's kind is theirs again. */
  forget(ids: readonly string[]) {
    for (const id of ids) drafts.delete(id);
    store.update((m) => {
      if (!ids.some((id) => m.has(id))) return m;
      const next = new Map(m);
      for (const id of ids) next.delete(id);
      return next;
    });
  },
  /** Forgets every draft kind (another workspace is loaded). */
  clear() {
    drafts.clear();
    store.set(new Map());
  },
};
