import { derived, get, writable } from 'svelte/store';
import type {
  ConflictChoice,
  ConflictKind,
  Diagnostic_Serialize,
  WindowBootstrap_Serialize,
  WindowLocalState_Serialize,
  NewItem,
  ParentRef,
  RequestDraft_Serialize,
  RequestKind,
  TreeNode_Serialize,
  WorkspaceEvent_Serialize,
  WorkspaceTemplate,
  WorkspaceTree_Serialize,
} from '../bindings';
import { errorInfo, ipc, listenWindow, type CommandName, type CommandResult, type Unlisten } from '../ipc';
import { holdEdits } from '../components/editor/pending';
import { t } from '../i18n';
import { adoptTransfer, bootstrapWindow, takeBootTabs } from '../windows';
import { draftKinds } from './draft-kinds';
import { clearSchemas } from './graphql-schema';
import { historySelected } from './history-view';
import { responses } from './responses';
import { inspector } from './inspector';
import { tabs, type Tab, type TabsState } from './tabs';
import { notify } from './notify';

export interface WorkspaceState {
  tree: WorkspaceTree_Serialize | null;
  /** Load warnings of the last open/create. */
  warnings: Diagnostic_Serialize[];
  /** Requests changed on disk while they had unsaved edits, waiting for keep-mine / take-disk. */
  conflicts: Record<string, ConflictKind>;
}

const EMPTY: WorkspaceState = { tree: null, warnings: [], conflicts: {} };

const store = writable<WorkspaceState>(EMPTY);
let unlistenChanges: Unlisten | null = null;
let stopPersisting: (() => void) | null = null;

/** Runs a command; a failure is shown as an error card and yields `undefined`. */
async function run<K extends CommandName>(cmd: K, args: Record<string, unknown> = {}): Promise<CommandResult<K> | undefined> {
  try {
    return await ipc.call(cmd, args);
  } catch (e) {
    notify.error(errorInfo(e));
    return undefined;
  }
}

function setTree(tree: WorkspaceTree_Serialize) {
  store.update((s) => ({ ...s, tree }));
}

/** `nodes` with each request retagged with its draft's kind from `kinds`; the same array when none differs. */
function withKinds(nodes: TreeNode_Serialize[], kinds: ReadonlyMap<string, RequestKind>): TreeNode_Serialize[] {
  let changed = false;
  const out = nodes.map((n) => {
    const kind = kinds.get(n.id);
    if (kind && n.kind === 'Request' && n.request_kind !== kind) {
      changed = true;
      return { ...n, request_kind: kind };
    }
    const children = withKinds(n.children, kinds);
    if (children === n.children) return n;
    changed = true;
    return { ...n, children };
  });
  return changed ? out : nodes;
}

/** The state as shown: the engine's tree (saved kinds) with the kinds of the requests' drafts on top. */
const shown = derived([store, draftKinds], ([s, kinds]) => {
  if (!s.tree || kinds.size === 0) return s;
  const nodes = withKinds(s.tree.nodes, kinds);
  return nodes === s.tree.nodes ? s : { ...s, tree: { ...s.tree, nodes } };
});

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
  // A conflicted request keeps its draft (and its kind); the others now are what is on disk.
  const conflicted = new Set(event.conflicts.map(([id]) => id));
  draftKinds.forget([...event.removed, ...event.changed.filter((id) => !conflicted.has(id))]);
  tabs.closeRequests(event.removed);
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

/** Name a new request of `kind` starts with. */
export function newRequestName(kind: RequestKind): string {
  return kind === 'http' ? t('sidebar-request-new-name') : t(`sidebar-request-new-name-${kind}`);
}

/** Kind of request `id` as the tree knows it; HTTP when the request is not in the tree. */
export function requestKindOf(tree: WorkspaceTree_Serialize | null, id: string | null): RequestKind {
  return (id && findNode(tree, id)?.request_kind) || 'http';
}

/** The folder or collection directly holding node `id`, `null` at the top or when absent. */
export function findParent(tree: WorkspaceTree_Serialize | null, id: string): TreeNode_Serialize | null {
  const walk = (nodes: TreeNode_Serialize[], parent: TreeNode_Serialize | null): TreeNode_Serialize | null | undefined => {
    for (const n of nodes) {
      if (n.id === id) return parent;
      const hit = walk(n.children, n);
      if (hit !== undefined) return hit;
    }
    return undefined;
  };
  return (tree && walk(tree.nodes, null)) ?? null;
}

/** Restores this window's saved tabs (skipping requests no longer in the tree), keeping tabs opened meanwhile. */
function restoreTabs(
  local: Pick<WindowLocalState_Serialize, 'tabs' | 'focused_pane'> & { active_tab?: string | null; secondary_tab?: string | null },
  tree: WorkspaceTree_Serialize,
) {
  const known = ids(tree.nodes);
  const now = get(tabs);
  const open = new Set(now.items.map((t) => t.requestId));
  const saved: Tab[] = local.tabs
    .filter((t) => known.has(t.request_id) && !open.has(t.request_id))
    .map((t) => ({ id: t.tab_id, requestId: t.request_id, pinned: t.pinned, preview: false, dirty: false, revision: 0 }));
  const restored = new Set(saved.map((t) => t.id));
  const pick = (id: string | null | undefined) => (id && restored.has(id) ? id : null);
  tabs.restore([...saved, ...now.items], now.active ?? pick(local.active_tab), {
    secondary: now.secondary ?? pick(local.secondary_tab),
    focusedPane: now.secondary ? now.focusedPane : local.focused_pane,
  });
}

/** This window's entry of `local.yaml`: its tabs, and the inspector only while it is hidden. Unsaved
 *  requests (reopened from history) exist only in this session and are left out. */
function localOf(s: TabsState, inspectorShown: boolean) {
  const kept = s.items.filter((t) => !t.draft);
  const known = (id: string | null) => (id !== null && kept.some((t) => t.id === id) ? id : null);
  return {
    tabs: kept.map((t) => ({ tab_id: t.id, request_id: t.requestId, pinned: t.pinned })),
    active_tab: known(s.active),
    secondary_tab: known(s.secondary),
    focused_pane: s.focusedPane,
    ...(inspectorShown ? {} : { inspector_hidden: true }),
  };
}

const windowLocal = derived([tabs, inspector], ([s, shown]) => localOf(s, shown));

/** Saves this window's tabs (and inspector) to `.sendrook/local.yaml` whenever they differ from `saved`,
 *  the last state written or loaded (by default the current one). A save in flight is held like a typed
 *  edit, so a detach finds the tab list (and its pins) saved. */
function persistTabs(saved = JSON.stringify(get(windowLocal))) {
  let last = saved;
  let saving: Promise<unknown> = Promise.resolve();
  const release = holdEdits(() => saving);
  const stop = windowLocal.subscribe((state) => {
    const key = JSON.stringify(state);
    if (key === last) return;
    last = key;
    saving = run('workspace_local_set', { state });
  });
  return () => {
    stop();
    release();
  };
}

async function load(snapshot: { tree: WorkspaceTree_Serialize; warnings: Diagnostic_Serialize[] }) {
  draftKinds.clear();
  store.set({ ...EMPTY, tree: snapshot.tree, warnings: snapshot.warnings });
  unlistenChanges ??= await listenWindow<WorkspaceEvent_Serialize>('workspace://changed', onChanged);
  const local = await run('workspace_local_get');
  // A window opened onto a request has saved no tabs yet: it opens with the ones from its bootstrap
  // and saves them at once, so from then on it shows only what it saved.
  const initial = takeBootTabs();
  const booted = local?.tabs.length === 0 && initial?.tabs.length ? initial : null;
  if (local) {
    restoreTabs(booted ? { ...local, ...booted } : local, snapshot.tree);
    inspector.set(!local.inspector_hidden);
  }
  const dirty = await run('workspace_dirty');
  for (const id of dirty ?? []) tabs.markDirty(id);
  stopPersisting = persistTabs(booted ? '' : undefined);
}

/** Closes what belongs to the previous workspace (its tabs: `old`, the history entry picked in it) once the
 *  engine has switched away from it. Tabs opened while the switch was in flight are kept. */
function leave(old: Set<string>) {
  stopPersisting?.();
  stopPersisting = null;
  unlistenChanges?.();
  unlistenChanges = null;
  responses.reset();
  clearSchemas();
  historySelected.set(null);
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
  const saved = JSON.stringify(get(windowLocal));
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
  subscribe: shown.subscribe,
  /**
   * Boots this window from `window_bootstrap`: a window opened onto a workspace opens it with its own
   * tabs, then takes over the tab detached onto it; otherwise nothing is opened here (the caller decides
   * about the recent workspace).
   */
  async bootstrap(): Promise<WindowBootstrap_Serialize> {
    const boot = await bootstrapWindow();
    if (boot.workspace) await workspace.open(boot.workspace);
    await adoptTransfer(boot);
    return boot;
  },
  /** Opens the workspace at `path` and restores its tabs. */
  open(path: string): Promise<boolean> {
    return switchTo(run('workspace_open', { path }));
  },
  /** Creates the workspace folder `<name>` inside `parent` (see `workspace_create`) and opens it here. */
  create(parent: string, name: string, template: WorkspaceTemplate, git: boolean, gitignore: boolean): Promise<boolean> {
    return switchTo(run('workspace_create', { parent, name, template, git, gitignore }));
  },
  /**
   * Back to the no-workspace state (what a fresh page load sees). Exists for the dev fixture
   * (`src/dev/fixture.ts`) so each screen starts from an empty store.
   */
  reset() {
    leave(new Set(get(tabs).items.map((t) => t.id)));
    draftKinds.clear();
    store.set(EMPTY);
    inspector.set(true);
    takeBootTabs();
  },
  /** Shows `tree`, the workspace the engine already has open for this window, until `open` loads it;
   *  keeps the sidebar and the status bar on the same workspace. A tree already held wins. */
  adopt(tree: WorkspaceTree_Serialize) {
    if (!get(store).tree) store.update((s) => ({ ...s, tree }));
  },
  /**
   * Switches request `id` to `kind` (an edit of its draft, saved like any other); the tree shows the
   * draft's kind at once, and keeps it over tree refreshes, so the pane switches editor. Choosing the kind
   * it already has does nothing.
   */
  async setRequestKind(id: string, kind: RequestKind): Promise<void> {
    if (requestKindOf(get(shown).tree, id) === kind) return;
    const draft = await run('request_edit', { id, edit: { Kind: kind } });
    if (!draft) return;
    tabs.markDirty(id, draft.dirty);
    draftKinds.note(id, draft);
  },
  /** Creates a folder, collection or request (of `requestKind`, HTTP when omitted); returns its id. */
  async createItem(
    parent: ParentRef,
    kind: NewItem,
    name: string,
    index: number | null,
    requestKind?: RequestKind,
  ): Promise<string | undefined> {
    const r = await run('item_create', { parent, kind, name, index, ...(requestKind ? { requestKind } : {}) });
    if (!r) return undefined;
    setTree(r[1]);
    return r[0];
  },
  /** Builds a request under `parent` from request template `path` (the engine names it); its id, `undefined` on failure. */
  async instantiate(path: string, parent: ParentRef): Promise<string | undefined> {
    const r = await run('template_instantiate', { path, parent, name: null, index: null });
    if (!r) return undefined;
    setTree(r[1]);
    return r[0];
  },
  async rename(id: string, name: string): Promise<boolean> {
    const tree = await run('item_rename', { id, name });
    if (tree) setTree(tree);
    return Boolean(tree);
  },
  /** Deletes `ids`; returns the undo token for `restore` and the engine's warnings (e.g. no Trash). */
  async remove(ids: string[]): Promise<{ undo: number; warnings: CommandResult<'item_delete'>['warnings'] } | undefined> {
    const receipt = await run('item_delete', { ids });
    if (!receipt) return undefined;
    setTree(receipt.tree);
    draftKinds.forget(ids);
    tabs.closeRequests(ids);
    return { undo: receipt.undo, warnings: receipt.warnings };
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
    draftKinds.note(id, draft);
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
