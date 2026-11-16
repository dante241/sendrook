import { get, writable } from 'svelte/store';
import type {
  ConflictChoice,
  ConflictKind,
  Diagnostic_Serialize,
  LocalState_Serialize,
  NewItem,
  ParentRef,
  RequestDraft_Serialize,
  TreeNode_Serialize,
  WorkspaceEvent_Serialize,
  WorkspaceTemplate,
  WorkspaceTree_Serialize,
} from '../bindings';
import { errorInfo, ipc, type CommandName, type CommandResult, type Unlisten } from '../ipc';
import { responses } from './responses';
import { tabs, type Tab, type TabsState } from './tabs';
import { toasts } from './toasts';

export interface WorkspaceState {
  tree: WorkspaceTree_Serialize | null;
  /** Load warnings of the last open/create. */
  warnings: Diagnostic_Serialize[];
  /** Requests changed on disk while they had unsaved edits, waiting for keep-mine / take-disk. */
  conflicts: Record<string, ConflictKind>;
  activeEnv: string | null;
}

const EMPTY: WorkspaceState = { tree: null, warnings: [], conflicts: {}, activeEnv: null };

const store = writable<WorkspaceState>(EMPTY);
let unlistenChanges: Unlisten | null = null;
let stopPersisting: (() => void) | null = null;

/** Runs a command; a failure is shown as an error toast and yields `undefined`. */
async function run<K extends CommandName>(cmd: K, args: Record<string, unknown> = {}): Promise<CommandResult<K> | undefined> {
  try {
    return await ipc.call(cmd, args);
  } catch (e) {
    toasts.error(errorInfo(e));
    return undefined;
  }
}

function setTree(tree: WorkspaceTree_Serialize) {
  store.update((s) => ({ ...s, tree }));
}

/** Every node id of the tree. */
function ids(nodes: TreeNode_Serialize[], into = new Set<string>()): Set<string> {
  for (const n of nodes) {
    into.add(n.id);
    ids(n.children, into);
  }
  return into;
}

function onChanged(event: WorkspaceEvent_Serialize) {
  store.update((s) => {
    const conflicts = { ...s.conflicts };
    for (const id of event.removed) delete conflicts[id];
    for (const [id, kind] of event.conflicts) conflicts[id] = kind;
    return { ...s, tree: event.tree, conflicts };
  });
  for (const id of event.removed) tabs.close(id);
  const conflicted = new Set(event.conflicts.map(([id]) => id));
  tabs.reload(event.changed.filter((id) => !conflicted.has(id)));
}

/** Node `id` anywhere in `tree`. */
export function findNode(tree: WorkspaceTree_Serialize | null, id: string): TreeNode_Serialize | null {
  const walk = (nodes: TreeNode_Serialize[]): TreeNode_Serialize | null => {
    for (const n of nodes) {
      if (n.id === id) return n;
      const hit = walk(n.children);
      if (hit) return hit;
    }
    return null;
  };
  return tree ? walk(tree.nodes) : null;
}

/** Restores the saved tabs (skipping ids no longer in the tree), keeping tabs opened meanwhile. */
function restoreTabs(local: LocalState_Serialize, tree: WorkspaceTree_Serialize) {
  const known = ids(tree.nodes);
  const now = get(tabs);
  const open = new Set(now.items.map((t) => t.id));
  const saved: Tab[] = local.open_tabs
    .filter((t) => known.has(t.id) && !open.has(t.id))
    .map((t) => ({ id: t.id, pinned: t.pinned, preview: false, dirty: false, revision: 0 }));
  const active = now.active ?? (local.active_tab && known.has(local.active_tab) ? local.active_tab : null);
  tabs.restore([...saved, ...now.items], active);
}

function localOf(s: TabsState) {
  return {
    open_tabs: s.items.map((t) => ({ id: t.id, pinned: t.pinned })),
    active_tab: s.active,
    active_env: get(store).activeEnv,
  };
}

/** Saves the open tabs to `.sendrook/local.yaml` whenever they differ from `saved`, the last state written
 *  or loaded (by default the current one). */
function persistTabs(saved = JSON.stringify(localOf(get(tabs)))) {
  let last = saved;
  return tabs.subscribe((s) => {
    const local = localOf(s);
    const key = JSON.stringify(local);
    if (key === last) return;
    last = key;
    void run('workspace_local_set', { local });
  });
}

async function load(snapshot: { tree: WorkspaceTree_Serialize; warnings: Diagnostic_Serialize[] }) {
  store.set({ ...EMPTY, tree: snapshot.tree, warnings: snapshot.warnings });
  unlistenChanges ??= await ipc.listen<WorkspaceEvent_Serialize>('workspace://changed', onChanged);
  const local = await run('workspace_local_get');
  if (local) {
    store.update((s) => ({ ...s, activeEnv: local.active_env }));
    restoreTabs(local, snapshot.tree);
  }
  const dirty = await run('workspace_dirty');
  for (const id of dirty ?? []) tabs.markDirty(id);
  stopPersisting = persistTabs();
}

/** Closes what belongs to the previous workspace (its tabs: `old`) once the engine has switched away from it.
 *  Tabs opened while the switch was in flight are kept. */
function leave(old: Set<string>) {
  stopPersisting?.();
  stopPersisting = null;
  unlistenChanges?.();
  unlistenChanges = null;
  responses.reset();
  const { items, active } = get(tabs);
  tabs.restore(
    items.filter((t) => !old.has(t.id)),
    active !== null && !old.has(active) ? active : null,
  );
}

/** Moves the UI to the workspace the engine opened; when opening failed the current one stays fully live. */
async function switchTo(opening: Promise<{ tree: WorkspaceTree_Serialize; warnings: Diagnostic_Serialize[] } | undefined>) {
  const old = new Set(get(tabs).items.map((t) => t.id));
  // While the engine switches, a tab save could land in either workspace: hold it until the outcome is known.
  const persisting = stopPersisting !== null;
  const saved = JSON.stringify(localOf(get(tabs)));
  stopPersisting?.();
  stopPersisting = null;
  const snapshot = await opening;
  if (!snapshot) {
    if (persisting) stopPersisting = persistTabs(saved);
    return false;
  }
  leave(old);
  await load(snapshot);
  return true;
}

export const workspace = {
  subscribe: store.subscribe,
  /** Opens the workspace at `path` and restores its tabs. */
  open(path: string): Promise<boolean> {
    return switchTo(run('workspace_open', { path }));
  },
  create(path: string, name: string, template: WorkspaceTemplate): Promise<boolean> {
    return switchTo(run('workspace_create', { path, name, template }));
  },
  /**
   * Back to the no-workspace state (what a fresh page load sees). Exists for the dev fixture
   * (`src/dev/fixture.ts`) so each screen starts from an empty store.
   */
  reset() {
    leave(new Set(get(tabs).items.map((t) => t.id)));
    store.set(EMPTY);
  },
  /** Creates an item and returns its id. */
  async createItem(parent: ParentRef, kind: NewItem, name: string, index: number | null): Promise<string | undefined> {
    const r = await run('item_create', { parent, kind, name, index });
    if (!r) return undefined;
    setTree(r[1]);
    return r[0];
  },
  async rename(id: string, name: string): Promise<boolean> {
    const tree = await run('item_rename', { id, name });
    if (tree) setTree(tree);
    return Boolean(tree);
  },
  /** Deletes `ids` and returns the undo token for `restore`. */
  async remove(ids: string[]): Promise<number | undefined> {
    const receipt = await run('item_delete', { ids });
    if (!receipt) return undefined;
    setTree(receipt.tree);
    for (const id of ids) tabs.close(id);
    return receipt.undo;
  },
  async restore(undo: number): Promise<boolean> {
    const tree = await run('item_restore', { undo });
    if (tree) setTree(tree);
    return Boolean(tree);
  },
  /** Duplicates `id` under the translated `name`; returns the copy's id. */
  async duplicate(id: string, name: string): Promise<string | undefined> {
    const r = await run('item_duplicate', { id, name });
    if (!r) return undefined;
    setTree(r[1]);
    return r[0];
  },
  async move(ids: string[], parent: ParentRef, index: number): Promise<boolean> {
    const tree = await run('item_move', { ids, parent, index });
    if (tree) setTree(tree);
    return Boolean(tree);
  },
  /** Commits the request's draft to disk. */
  async saveRequest(id: string): Promise<RequestDraft_Serialize | undefined> {
    const draft = await run('request_save', { id });
    if (draft) tabs.markDirty(id, draft.dirty);
    return draft;
  },
  /** Ids with unsaved drafts; their tabs are marked dirty. */
  async dirtyIds(): Promise<string[]> {
    const dirty = (await run('workspace_dirty')) ?? [];
    for (const id of dirty) tabs.markDirty(id);
    return dirty;
  },
  /** Settles an on-disk conflict of `id`. */
  async resolveConflict(id: string, choice: ConflictChoice): Promise<RequestDraft_Serialize | undefined> {
    const draft = await run('request_resolve_conflict', { id, choice });
    if (!draft) return undefined;
    store.update((s) => {
      const conflicts = { ...s.conflicts };
      delete conflicts[id];
      return { ...s, conflicts };
    });
    tabs.markDirty(id, draft.dirty);
    return draft;
  },
  /** Folder or collection holding `id` (or `id` itself when it is one), else the first collection. */
  parentFor(id: string | null): ParentRef | null {
    const tree = get(store).tree;
    if (!tree) return null;
    const find = (nodes: TreeNode_Serialize[], parent: TreeNode_Serialize | null): TreeNode_Serialize | null => {
      for (const n of nodes) {
        if (n.id === id) return n.kind === 'Request' ? parent : n;
        const hit = find(n.children, n);
        if (hit) return hit;
      }
      return null;
    };
    const node = (id && find(tree.nodes, null)) || tree.nodes[0];
    if (!node) return null;
    return node.kind === 'Collection' ? { Collection: node.id } : { Folder: node.id };
  },
};
