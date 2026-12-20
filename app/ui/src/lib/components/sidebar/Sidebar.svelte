<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import type {
    LoadTestSection,
    ParentRef,
    RequestKind,
    TreeNode_Serialize,
    WorkspaceEvent_Serialize,
    WorkspaceTree_Serialize,
  } from '../../bindings';
  import { executeCommand, registerCommands } from '../../commands';
  import { exportEntries } from '../../export-collection';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc, listenWindow } from '../../ipc';
  import { disposeContextMenus, openContextMenu, showContextMenu, type MenuEntry } from '../../native-menu';
  import { tabs } from '../../stores/tabs';
  import { notify } from '../../stores/notify';
  import { treeSelection, view } from '../../stores/view';
  import { gitMarks } from '../../stores/git';
  import EnvList from '../env/EnvList.svelte';
  import HistoryList from '../history/HistoryList.svelte';
  import { historyText } from '../../stores/history';
  import { envFilter } from '../env/env-view';
  import { newRequestName, workspace } from '../../stores/workspace';
  import { askTemplateName, openExtensions, requestTemplates } from '../../stores/templates';
  import { settings } from '../../stores/settings';
  import { commandAccelerator } from '../../menu-bridge';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import Icon from '../../ui/Icon.svelte';
  import { ICONS } from '../../ui/icons';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import ToolbarButton from '../../ui/ToolbarButton.svelte';
  import VirtualList from '../../ui/VirtualList.svelte';
  import ItemConfigDialog from '../config/ItemConfigDialog.svelte';
  import { requestLabel } from '../../request-label';
  import { matchFilter, splitByRanges, type FilterMatch } from './filter';

  const REQUEST_KINDS: readonly RequestKind[] = ['http', 'graphql', 'websocket', 'sse', 'grpc', 'mcp', 'socketio', 'mqtt', 'soap'];

  // The sidebar: section switcher, request filter, and the request tree with expand/collapse,
  // multi-selection, inline rename, context menu, drag and drop.

  interface Row {
    node: TreeNode_Serialize;
    depth: number;
    /** Position among its siblings (what `item_move` counts in). */
    index: number;
    parent: ParentRef;
    /** Children shown under it: all of them, or while filtering the ones that match. */
    count: number;
  }

  type Section = 'collections' | 'environments' | 'history';

  /** Row height for virtual scrolling; must equal `--row-tree` in tokens.css. */
  const ROW_PX = 28;

  const SECTIONS = [
    { value: 'collections', labelKey: 'sidebar-view-collections', testid: 'sidebar-view-collections' },
    { value: 'environments', labelKey: 'sidebar-view-environments', testid: 'sidebar-view-environments' },
    { value: 'history', labelKey: 'sidebar-view-history', testid: 'sidebar-view-history' },
  ] as const;

  const FolderGlyph = ICONS.folder;

  let tree = $state<WorkspaceTree_Serialize | null>(null);
  let filter = $state('');
  const collapsed = new SvelteSet<string>();
  let selected = $state<string[]>([]);
  // The toolbar names a selection of several rows.
  $effect(() => treeSelection.set(selected));
  onDestroy(() => treeSelection.set([]));
  /** Where a shift-click range starts: the row last clicked without shift. */
  let anchor = $state<string | null>(null);
  let renaming = $state<string | null>(null);
  let draft = $state('');
  let dragging = $state<string[]>([]);
  /** Where the dragged rows would land: before or after row `id` among its siblings, or into it (at its end). */
  let drop = $state<{ id: string; at: 'before' | 'after' | 'into' } | null>(null);
  /** The row a drag started on, drawn under the pointer while it moves. */
  let ghost = $state<{ id: string; x: number; y: number } | null>(null);
  /** A pressed row, dragging once the pointer moved past `DRAG_SLOP_PX`. */
  let press: { id: string; x: number; y: number } | null = null;
  /** A drag just ended: the click its release makes on the row neither selects nor toggles. */
  let dragged = false;
  /** Collection or folder whose variables and headers are being configured. */
  let configuring = $state<string | null>(null);

  let {
    onopenbeside,
    onopenwindow,
    oncollectiondocs,
    onimport,
    oncopysnippet,
  }: {
    onopenbeside?: (id: string) => void;
    onopenwindow?: (id: string) => void;
    oncollectiondocs?: (id: string) => void;
    /** Opens the Import dialog into a collection or folder. */
    onimport?: (parent: ParentRef) => void;
    /** Opens the code snippet dialog for a request. */
    oncopysnippet?: (id: string) => void;
  } = $props();

  /** Row that last had keyboard focus; the tree's single tab stop (roving tabindex). */
  let focusId = $state<string | null>(null);
  let list = $state<{ scrollToIndex: (index: number) => void; pin: (index: number) => void }>();
  let treeEl = $state<HTMLElement>();

  const section = $derived<Section>($view === 'environments' || $view === 'history' ? $view : 'collections');

  // The store holds the tree once a workspace is opened or edited; before that, ask the engine directly.
  $effect(() => {
    if ($workspace.tree) tree = $workspace.tree;
  });

  // The selected row follows the active request tab. A multi-selection that already holds the active
  // request is kept (its tab may open after the clicks); when the last tab closes, nothing stays selected.
  const activeTab = $derived($tabs.items.find((t) => t.id === $tabs.active)?.requestId ?? null);
  /** Method of each open request's draft, unsaved changes included: a row shows what its URL bar shows. */
  const draftMethods = $derived(new Map($tabs.items.flatMap((t) => (t.method ? [[t.requestId, t.method] as const] : []))));
  $effect(() => {
    const id = activeTab;
    untrack(() => {
      if (id && !selected.includes(id)) selected = [id];
      else if (!id) selected = [];
    });
  });

  onMount(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    ipc.call('workspace_tree').then(
      (loaded) => {
        if (!alive) return;
        tree = loaded;
        workspace.adopt(loaded);
      },
      () => {}, // no workspace open yet: the store fills the tree when one is opened
    );
    // Workspace changes are per window (each window may show another workspace).
    void listenWindow<WorkspaceEvent_Serialize>('workspace://changed', (event) => (tree = event.tree))
      .then((u) => (alive ? (unlisten = u) : u()));
    const unregister = registerCommands({
      'expand-all': { run: () => setAll(false) },
      'collapse-all': { run: () => setAll(true) },
      'run-collection': {
        run: () => {
          const id = runTarget();
          return id ? openRunner(id) : undefined;
        },
        available: () => ({ enabled: runTarget() !== null }),
      },
      'load-test': loadTestCommand('load'),
      monitors: loadTestCommand('monitors'),
      'api-design': { run: () => ipc.call('window_open_api_design', { open: { spec: null } }) },
    });
    return () => {
      alive = false;
      unlisten?.();
      unregister();
    };
  });

  const childRef = (n: TreeNode_Serialize): ParentRef => (n.kind === 'Collection' ? { Collection: n.id } : { Folder: n.id });

  const hasRequest = (n: TreeNode_Serialize): boolean => n.kind === 'Request' || n.children.some(hasRequest);

  /** The collection or folder `run-collection` runs: the selected one, a selected request's parent, else
   *  the first collection. */
  function runTarget(): string | null {
    const r = selected.length > 0 ? byId.get(selected[0]) : undefined;
    if (r) return r.node.kind === 'Request' ? parentKey(r.parent) : r.node.id;
    return tree?.nodes.find((n) => n.kind === 'Collection')?.id ?? null;
  }

  const openRunner = (id: string) => ipc.call('window_open_runner', { target: { kind: 'item', id } });

  /** The node the load test window opens on: the selected one, else the first collection. */
  function loadTestTarget(): string | null {
    if (selected.length > 0 && byId.has(selected[0])) return selected[0];
    return tree?.nodes.find((n) => n.kind === 'Collection')?.id ?? null;
  }

  const openLoadTest = (id: string, section: LoadTestSection) =>
    ipc.call('window_open_load_test', {
      open: { target: { kind: 'item', id }, section, monitor_id: null, run_id: null },
    });

  function loadTestCommand(section: LoadTestSection) {
    return {
      run: () => {
        const id = loadTestTarget();
        return id ? openLoadTest(id, section) : undefined;
      },
      available: () => ({ enabled: loadTestTarget() !== null }),
    };
  }

  /** Every node by id, in tree order. */
  const byId = $derived.by(() => {
    const map = new Map<string, Omit<Row, 'count'>>();
    const walk = (nodes: TreeNode_Serialize[], depth: number, parent: ParentRef) =>
      nodes.forEach((node, index) => {
        map.set(node.id, { node, depth, index, parent });
        walk(node.children, depth + 1, childRef(node));
      });
    if (tree) walk(tree.nodes, 0, 'Workspace');
    return map;
  });

  const query = $derived(filter.trim());

  /** While filtering: how each node matches, and which nodes stay (a match or the parent of one). */
  const filtered = $derived.by(() => {
    const matches = new Map<string, FilterMatch>();
    const kept = new Set<string>();
    let requests = 0;
    const walk = (node: TreeNode_Serialize): boolean => {
      // Highlights land on what the row shows; a request shown by its URL path still matches its real name.
      const label = requestLabel(node);
      const m = matchFilter(label === node.name ? node : { ...node, name: label }, query);
      if (!m.match && label !== node.name) m.match = matchFilter(node, query).match;
      matches.set(node.id, m);
      if (m.match && node.kind === 'Request') requests++;
      let keep = m.match;
      for (const child of node.children) keep = walk(child) || keep;
      if (keep) kept.add(node.id);
      return keep;
    };
    if (query && tree) tree.nodes.forEach(walk);
    return { matches, kept, requests };
  });

  /** Visible rows. While filtering: only matches and their parents, every parent open; expansion is left alone. */
  const rows = $derived.by(() => {
    const out: Row[] = [];
    const shown = (n: TreeNode_Serialize) => !query || filtered.kept.has(n.id);
    const walk = (nodes: TreeNode_Serialize[], depth: number, parent: ParentRef) =>
      nodes.forEach((node, index) => {
        if (!shown(node)) return;
        out.push({ node, depth, index, parent, count: node.children.filter(shown).length });
        const open = query ? true : !collapsed.has(node.id);
        if (node.kind !== 'Request' && open) walk(node.children, depth + 1, childRef(node));
      });
    if (tree) walk(tree.nodes, 0, 'Workspace');
    return out;
  });

  /** Index of the tab stop row: the focused row, else the selection, else the first row. */
  const stop = $derived.by(() => {
    for (const id of [focusId, selected[0]]) {
      const i = id ? rows.findIndex((r) => r.node.id === id) : -1;
      if (i >= 0) return i;
    }
    return 0;
  });

  /** Where each selected row sits in its run of adjacent selected rows. */
  const blocks = $derived.by(() => {
    const on = new Set(selected);
    const out = new Map<string, 'single' | 'first' | 'middle' | 'last'>();
    rows.forEach((r, i) => {
      if (!on.has(r.node.id)) return;
      const up = i > 0 && on.has(rows[i - 1].node.id);
      const down = i < rows.length - 1 && on.has(rows[i + 1].node.id);
      out.set(r.node.id, up && down ? 'middle' : up ? 'last' : down ? 'first' : 'single');
    });
    return out;
  });

  const isOpen = (n: TreeNode_Serialize) => n.kind !== 'Request' && (query !== '' || !collapsed.has(n.id));
  const parentId = (r: Omit<Row, 'count'>) => (r.parent === 'Workspace' ? null : Object.values(r.parent)[0]);

  /** `ids` in tree order. */
  const ordered = (ids: string[]) => [...byId.keys()].filter((id) => ids.includes(id));

  function setAll(collapse: boolean) {
    collapsed.clear();
    if (collapse) for (const [id, r] of byId) if (r.node.kind !== 'Request') collapsed.add(id);
  }

  /** Opens or closes a folder/collection; its row stays where it is on screen, even at the end of the list. */
  function setOpen(id: string, open: boolean) {
    const at = rows.findIndex((r) => r.node.id === id);
    if (at >= 0) list?.pin(at);
    if (open) collapsed.delete(id);
    else collapsed.add(id);
  }

  function toggle(id: string) {
    setOpen(id, collapsed.has(id));
  }

  function onRowClick(e: MouseEvent, row: Row) {
    if (dragged) {
      dragged = false;
      return;
    }
    const id = row.node.id;
    if (e.shiftKey) {
      // Every visible row between the anchor and this one, in display order.
      const from = rows.findIndex((r) => r.node.id === (anchor ?? selected[0]));
      const to = rows.findIndex((r) => r.node.id === id);
      if (from < 0) selected = [id];
      else selected = rows.slice(Math.min(from, to), Math.max(from, to) + 1).map((r) => r.node.id);
      return;
    }
    anchor = id;
    if (e.metaKey || e.ctrlKey) {
      selected = selected.includes(id) ? selected.filter((s) => s !== id) : [...selected, id];
      return;
    }
    selected = [id];
    if (row.node.kind === 'Request') tabs.openPreview(id);
    else toggle(id);
  }

  /** Renders row `index` if it is scrolled away and moves keyboard focus onto it. */
  async function focusRow(index: number) {
    const target = rows[index];
    if (!target) return;
    focusId = target.node.id;
    list?.scrollToIndex(index);
    await tick();
    document.querySelector<HTMLElement>(`[role="treeitem"][data-id="${CSS.escape(target.node.id)}"]`)?.focus();
  }

  /** WAI-ARIA tree keys on the focused row, then Delete/F2 on the selection, or on the focused row
   *  when it is not part of the selection. */
  function onTreeKey(e: KeyboardEvent) {
    if (renaming) return;
    const id = (e.target as HTMLElement).closest<HTMLElement>('[role="treeitem"]')?.dataset.id;
    const found = id ? rows.findIndex((r) => r.node.id === id) : -1;
    const at = found >= 0 ? found : stop;
    const current = rows[at];
    if (current && onRowKey(e, current, at)) {
      e.preventDefault();
      return;
    }
    if (!current) return;
    const targets = selected.includes(current.node.id) ? ordered(selected) : [current.node.id];
    if (e.key === 'Delete' || (e.key === 'Backspace' && (e.metaKey || e.ctrlKey))) {
      e.preventDefault();
      void remove(targets);
    } else if (e.key === 'F2' && targets.length === 1) {
      e.preventDefault();
      startRename(targets[0]);
    }
  }

  /** Handles a navigation key on `row` (at `at` among the visible rows); false when not one. */
  function onRowKey(e: KeyboardEvent, row: Row, at: number): boolean {
    const n = row.node;
    if ((e.key === 'F10' && e.shiftKey) || e.key === 'ContextMenu') {
      const box = document.querySelector(`[role="treeitem"][data-id="${CSS.escape(n.id)}"]`)?.getBoundingClientRect();
      if (!selected.includes(n.id)) selected = [n.id];
      void showContextMenu(menuItems(row), { x: box?.left ?? 0, y: box?.bottom ?? 0 });
      return true;
    }
    if (e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return false;
    switch (e.key) {
      case 'ArrowDown':
        void focusRow(Math.min(at + 1, rows.length - 1));
        return true;
      case 'ArrowUp':
        void focusRow(Math.max(at - 1, 0));
        return true;
      case 'Home':
        void focusRow(0);
        return true;
      case 'End':
        void focusRow(rows.length - 1);
        return true;
      case 'ArrowRight':
        if (n.kind === 'Request') return true;
        if (!isOpen(n)) setOpen(n.id, true);
        else if (rows[at + 1]?.depth === row.depth + 1) void focusRow(at + 1);
        return true;
      case 'ArrowLeft': {
        if (isOpen(n) && query === '') {
          setOpen(n.id, false);
          return true;
        }
        const up = parentId(row);
        if (up) void focusRow(rows.findIndex((r) => r.node.id === up));
        return true;
      }
      case 'Enter':
        selected = [n.id];
        anchor = n.id;
        if (n.kind === 'Request') tabs.openPreview(n.id);
        else toggle(n.id);
        return true;
      default:
        return false;
    }
  }

  /** Moves `ids` to the Trash without asking; the status message offers Undo, and says so when the
   *  engine could not use the Trash (the warnings sheet lists every warning). */
  async function remove(ids: string[]) {
    const receipt = await workspace.remove(ids);
    if (!receipt) return;
    selected = [];
    const moved = { count: ids.length };
    const [first] = receipt.warnings;
    const opts = { undo: async () => void (await workspace.restore(receipt.undo)), warnings: receipt.warnings };
    if (first) {
      const warning = tCode(first.code, first.args ?? undefined);
      notify.status('sidebar-moved-to-trash-warned', { moved: t('notify-moved-to-trash', moved), warning }, opts);
    } else notify.status('notify-moved-to-trash', moved, { ...opts, icon: 'trash-2' });
  }

  function startRename(id: string) {
    draft = byId.get(id)?.node.name ?? '';
    renaming = id;
  }

  /** Enter or blur: an empty or unchanged name is dropped. */
  function commitRename() {
    const id = renaming;
    renaming = null;
    const name = draft.trim();
    if (id && name && name !== byId.get(id)?.node.name) void workspace.rename(id, name);
  }

  function onRenameKey(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Enter') commitRename();
    else if (e.key === 'Escape') renaming = null;
  }

  function focusSelect(input: HTMLInputElement) {
    input.focus();
    input.select();
  }

  function openMenu(e: MouseEvent, row: Row) {
    if (!selected.includes(row.node.id)) selected = [row.node.id];
    void openContextMenu(e, menuItems(row));
  }

  /** Native context menu of a row; ids and order match the testids tests use. The delete
   *  targets are captured now, so a selection change while the menu is open does not change them. */
  function menuItems(row: Row): MenuEntry[] {
    const targets = selected.includes(row.node.id) ? ordered(selected) : [row.node.id];
    const entry = (id: string, label: string, run: (row: Row) => Promise<unknown> | void, enabled = true): MenuEntry => ({
      id,
      label: t(label),
      enabled,
      action: () => act(() => run(row)),
    });
    const up = parentId(row);
    const siblings = (up ? byId.get(up)?.node.children.length : tree?.nodes.length) ?? 0;
    // `item_move` counts the index with the moved item taken out, so one step either way is ±1.
    const step = (by: number) => (r: Row) => workspace.move([r.node.id], r.parent, r.index + by);
    const request = row.node.kind === 'Request';
    const loadTest = entry('ctx-load-test', 'sidebar-load-test', (r) => openLoadTest(r.node.id, 'load'));
    return [
      ...(request
        ? [
            entry('ctx-copy-curl', 'sidebar-copy-curl', async (r) =>
              copy((await ipc.call('request_export_snippet', { id: r.node.id, lang: 'curl', resolve: true })).text),
            ),
            entry('ctx-copy-snippet', 'sidebar-copy-snippet', (r) => oncopysnippet?.(r.node.id)),
          ]
        : []),
      entry('ctx-copy-path', 'sidebar-copy-path', async (r) => copy(await ipc.call('item_path', { id: r.node.id }))),
      entry('ctx-reveal', 'sidebar-reveal', (r) => ipc.call('item_reveal', { id: r.node.id })),
      { separator: true },
      newRequestMenu('ctx-new-request', (kind) => createRequest(row.node.kind === 'Request' ? row.parent : childRef(row.node), kind)),
      ...(request ? [requestKindMenu(row.node)] : [newTemplateMenu('ctx-new-template', childRef(row.node))]),
      ...(request
        ? []
        : [
            entry('ctx-new-folder', 'sidebar-new-folder', (r) => createContainer(childRef(r.node), 'Folder')),
            entry('ctx-import', 'sidebar-import', (r) => onimport?.(childRef(r.node))),
            {
              id: 'ctx-export',
              label: t('sidebar-export'),
              items: exportEntries('ctx-export', row.node.id, row.node.name),
            },
          ]),
      entry('ctx-rename', 'sidebar-rename', (r) => startRename(r.node.id)),
      entry('ctx-duplicate', 'sidebar-duplicate', duplicate),
      ...(request
        ? [entry('ctx-save-template', 'ctx-save-template', (r) => askTemplateName({ kind: 'request', requestId: r.node.id, name: r.node.name }))]
        : []),
      entry('ctx-move-up', 'sidebar-move-up', step(-1), row.index > 0),
      entry('ctx-move-down', 'sidebar-move-down', step(1), row.index < siblings - 1),
      { separator: true },
      ...(request
        ? [
            entry('ctx-open-beside', 'sidebar-open-beside', (r) => onopenbeside?.(r.node.id)),
            entry('ctx-open-window', 'sidebar-open-window', (r) => onopenwindow?.(r.node.id)),
            loadTest,
            { separator: true } as const,
          ]
        : []),
      ...(request
        ? []
        : [
            runEntry(row.node),
            loadTest,
            entry('configure', 'sidebar-configure', (r) => {
              configuring = r.node.id;
            }),
            ...(row.node.kind === 'Collection'
              ? [entry('ctx-collection-docs', 'sidebar-collection-docs', (r) => oncollectiondocs?.(r.node.id))]
              : []),
            { separator: true } as const,
          ]),
      entry('expand-all', 'sidebar-expand-all', () => executeCommand('expand-all')),
      entry('collapse-all', 'sidebar-collapse-all', () => executeCommand('collapse-all')),
      { separator: true },
      entry('ctx-delete', 'sidebar-delete', () => remove(targets)),
    ];
  }

  /** "Run Collection…" / "Run Folder…", disabled with "(no requests)" when nothing under it can run. */
  function runEntry(node: TreeNode_Serialize): MenuEntry {
    const label = t(node.kind === 'Collection' ? 'sidebar-run-collection' : 'sidebar-run-folder');
    const runnable = hasRequest(node);
    return {
      id: 'ctx-run',
      label: runnable ? label : t('sidebar-run-empty', { label }),
      enabled: runnable,
      action: () => act(() => openRunner(node.id)),
    };
  }

  onDestroy(disposeContextMenus);

  /** Runs a menu entry; failures become error cards. */
  async function act(run: () => Promise<unknown> | void) {
    try {
      await run();
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function copy(text: string) {
    await navigator.clipboard.writeText(text);
    notify.status('sidebar-copied');
  }

  /** Where a new request or folder goes from the tree selection: into a lone selected collection or
   *  folder, next to a lone selected request; `null` without one. */
  function selectedParent(): ParentRef | null {
    const r = selected.length === 1 ? byId.get(selected[0]) : undefined;
    if (!r) return null;
    return r.node.kind === 'Request' ? r.parent : childRef(r.node);
  }

  const parentKey = (parent: ParentRef) => (parent === 'Workspace' ? null : Object.values(parent)[0]);

  /** `New Request ▸` with one entry per kind (`<prefix>-<kind>`); HTTP shows the New request shortcut. */
  function newRequestMenu(id: string, create: (kind: RequestKind) => Promise<unknown> | void): MenuEntry {
    const accelerator = commandAccelerator('new-request', $settings?.shortcuts ?? {});
    return {
      id,
      label: t('sidebar-new-request'),
      items: REQUEST_KINDS.map((kind) => ({
        id: `${id}-${kind}`,
        label: t(`new-menu-request-${kind}`),
        ...(kind === 'http' ? { accelerator } : {}),
        action: () => act(() => create(kind)),
      })),
    };
  }

  /** The template submenu: one entry per request template (built by the engine under `parent`), a
   *  separator, then the Extensions window on its templates. */
  function newTemplateMenu(id: string, parent: ParentRef | null): MenuEntry {
    const templates = $requestTemplates;
    const entries: MenuEntry[] =
      templates.length > 0
        ? templates.map((tpl) => ({
            id: `${id}:${tpl.path}`,
            label: tpl.name,
            enabled: parent !== null,
            action: () => act(async () => parent && (await createFromTemplate(parent, tpl.path))),
          }))
        : [{ id: `${id}-none`, label: t('new-menu-template-none'), enabled: false, action: () => {} }];
    return {
      id,
      label: t(id),
      items: [
        ...entries,
        { separator: true },
        { id: `${id}-manage`, label: t('new-menu-template-manage'), action: () => openExtensions('templates') },
      ],
    };
  }

  async function createFromTemplate(parent: ParentRef, path: string) {
    const up = parentKey(parent);
    if (up) collapsed.delete(up);
    const id = await workspace.instantiate(path, parent);
    if (!id) return;
    selected = [id];
    tabs.openPinned(id);
  }

  /** `Request Kind ▸` of a request row: every kind, its own checked. */
  function requestKindMenu(node: TreeNode_Serialize): MenuEntry {
    const current = node.request_kind ?? 'http';
    return {
      id: 'ctx-request-kind',
      label: t('ctx-request-kind'),
      items: REQUEST_KINDS.map((kind) => ({
        id: `ctx-request-kind-${kind}`,
        label: t(`ctx-request-kind-${kind}`),
        checked: kind === current,
        action: () => act(() => workspace.setRequestKind(node.id, kind)),
      })),
    };
  }

  async function createRequest(parent: ParentRef, kind: RequestKind = 'http') {
    const up = parentKey(parent);
    if (up) collapsed.delete(up);
    const id = await workspace.createItem(parent, 'Request', newRequestName(kind), null, kind === 'http' ? undefined : kind);
    if (!id) return;
    selected = [id];
    tabs.openPinned(id);
  }

  /** Creates a folder or a collection under `parent`, selects it and starts its inline rename. */
  async function createContainer(parent: ParentRef, kind: 'Folder' | 'Collection') {
    const name = t(kind === 'Folder' ? 'sidebar-folder-new-name' : 'sidebar-collection-new-name');
    const id = await workspace.createItem(parent, kind, name, null);
    if (!id) return;
    const up = parentKey(parent);
    if (up) collapsed.delete(up);
    // An empty container matches no filter: drop it so the new row shows.
    filter = '';
    selected = [id];
    anchor = id;
    await tick();
    const at = rows.findIndex((r) => r.node.id === id);
    if (at >= 0) {
      focusId = id;
      list?.scrollToIndex(at);
      await tick();
    }
    startRename(id);
  }

  /** The `+` menu under the button: a request or folder into the selection (else where New Request
   *  puts it), a collection at the workspace root. */
  function openNewMenu(button: HTMLElement) {
    const into = selectedParent();
    const folderInto = into ?? workspace.parentFor(activeTab);
    const box = button.getBoundingClientRect();
    void showContextMenu(
      [
        newRequestMenu('new-menu-request', (kind) =>
          into ? createRequest(into, kind) : executeCommand(kind === 'http' ? 'new-request' : `new-request-${kind}`),
        ),
        newTemplateMenu('new-menu-template', folderInto),
        {
          id: 'new-menu-folder',
          label: t('sidebar-new-folder'),
          enabled: folderInto !== null,
          action: () => act(async () => folderInto && (await createContainer(folderInto, 'Folder'))),
        },
        { separator: true },
        {
          id: 'new-menu-collection',
          label: t('sidebar-new-collection'),
          action: () => act(() => createContainer('Workspace', 'Collection')),
        },
      ],
      { x: box.left, y: box.bottom },
    );
  }

  /** Right-click on the tree's empty area (not on a row or the head): New Collection at the root. */
  function onBlankMenu(e: MouseEvent) {
    if (!tree || (e.target as HTMLElement).closest('[role="treeitem"], .side-head, input')) return;
    void openContextMenu(e, [
      {
        id: 'ctx-new-collection',
        label: t('sidebar-new-collection'),
        action: () => act(() => createContainer('Workspace', 'Collection')),
      },
    ]);
  }

  async function duplicate(row: Row) {
    const id = await workspace.duplicate(row.node.id, t('sidebar-duplicate-name', { name: row.node.name }));
    if (id) selected = [id];
  }

  // Rows move with pointer events, not HTML5 drag and drop: the desktop WebView hands every native drag to
  // the window's file-drop handler, so `dragover`/`drop` never reach the page there.
  const DRAG_SLOP_PX = 4;
  /** Distance from the tree's top or bottom edge where a drag scrolls the list. */
  const EDGE_PX = 24;

  function onPointerDown(e: PointerEvent, row: Row) {
    dragged = false;
    if (e.button !== 0 || e.shiftKey || e.metaKey || e.ctrlKey || renaming === row.node.id) return;
    press = { id: row.node.id, x: e.clientX, y: e.clientY };
    window.addEventListener('pointermove', onPointerMove);
    window.addEventListener('pointerup', onPointerUp);
    window.addEventListener('pointercancel', endDrag);
    window.addEventListener('keydown', onDragKey, true);
  }

  function onPointerMove(e: PointerEvent) {
    if (!press) return;
    if (dragging.length === 0) {
      if (Math.hypot(e.clientX - press.x, e.clientY - press.y) < DRAG_SLOP_PX) return;
      if (!selected.includes(press.id)) selected = [press.id];
      dragging = ordered(selected);
    }
    e.preventDefault();
    ghost = { id: press.id, x: e.clientX, y: e.clientY };
    const box = treeEl?.getBoundingClientRect();
    const viewport = treeEl?.querySelector<HTMLElement>('.viewport');
    if (box && viewport && box.height > 0) {
      if (e.clientY < box.top + EDGE_PX) viewport.scrollTop -= ROW_PX / 2;
      else if (e.clientY > box.bottom - EDGE_PX) viewport.scrollTop += ROW_PX / 2;
    }
    const under = document.elementFromPoint?.(e.clientX, e.clientY) ?? (e.target as Element | null);
    const el = under?.closest<HTMLElement>('[data-testid="tree-row"]');
    const row = el && treeEl?.contains(el) ? byId.get(el.dataset.id ?? '') : undefined;
    const at = row && !dragging.includes(row.node.id) ? dropAt(row, e.clientY, el!.getBoundingClientRect()) : null;
    drop = row && at ? { id: row.node.id, at } : null;
  }

  function onPointerUp() {
    const moved = dragging.length > 0;
    const target = drop;
    const ids = dragging;
    endDrag();
    if (!moved) return;
    dragged = true;
    const row = target && byId.get(target.id);
    if (row && target) moveTo(ids, row, target.at);
  }

  /** Escape cancels a drag: its release then changes nothing. */
  function onDragKey(e: KeyboardEvent) {
    if (e.key !== 'Escape' || dragging.length === 0) return;
    e.preventDefault();
    e.stopPropagation();
    endDrag();
  }

  onDestroy(() => endDrag());

  function endDrag() {
    press = null;
    dragging = [];
    drop = null;
    ghost = null;
    window.removeEventListener('pointermove', onPointerMove);
    window.removeEventListener('pointerup', onPointerUp);
    window.removeEventListener('pointercancel', endDrag);
    window.removeEventListener('keydown', onDragKey, true);
  }

  /** Whether row `id` is `ancestor` or lies inside it. */
  function within(id: string, ancestor: string): boolean {
    for (let r = byId.get(id); r; r = byId.get(parentId(r) ?? '')) if (r.node.id === ancestor) return true;
    return false;
  }

  /** Where a drop at height `y` of `row` lands. A request row splits in halves (before/after); a folder or
   *  collection row keeps a quarter at each edge for before/after and takes the middle as "into". Collections
   *  only reorder among themselves, other rows never sit beside a collection, and nothing drops inside itself. */
  function dropAt(row: Omit<Row, 'count'>, y: number, box: DOMRect): 'before' | 'after' | 'into' | null {
    const n = row.node;
    if (dragging.some((id) => within(n.id, id))) return null;
    const f = box.height > 0 ? (y - box.top) / box.height : 0;
    const lists = dragging.some((id) => byId.get(id)?.node.kind === 'Collection');
    if (lists) return n.kind === 'Collection' ? (f < 0.5 ? 'before' : 'after') : null;
    if (n.kind === 'Collection') return 'into';
    if (n.kind === 'Request') return f < 0.5 ? 'before' : 'after';
    return f < 0.25 ? 'before' : f > 0.75 ? 'after' : 'into';
  }

  /** `item_move` counts `index` after the moved items are taken out, so dragged siblings above it don't count.
   *  "After" an open folder means first inside it, where the line is drawn (above its first child). */
  function moveTo(ids: string[], row: Omit<Row, 'count'>, at: 'before' | 'after' | 'into') {
    const first = at === 'after' && isOpen(row.node) && row.node.children.length > 0;
    const into = at === 'into' || first;
    const parent = into ? childRef(row.node) : row.parent;
    const index = first ? 0 : into ? row.node.children.length : at === 'after' ? row.index + 1 : row.index;
    const key = JSON.stringify(parent);
    const above = ids.filter((id) => {
      const r = byId.get(id);
      return r !== undefined && r.index < index && JSON.stringify(r.parent) === key;
    }).length;
    void workspace.move(ids, parent, index - above);
  }

  function clearFilter() {
    filter = '';
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="sidebar" data-testid="sidebar-tree" oncontextmenu={section === 'collections' ? onBlankMenu : undefined}>
  <div class="side-head">
    {#if tree?.read_only}
      <p class="readonly" role="status" data-testid="ws-readonly">{t('workspace-readonly')}</p>
    {/if}
    {#if section === 'environments'}
      <SearchField
        bind:value={$envFilter}
        testid="sidebar-filter"
        placeholderKey="env-filter-placeholder"
        aria-label={t('env-filter-label')}
      />
    {:else if section === 'history'}
      <SearchField
        bind:value={$historyText}
        testid="history-search"
        placeholderKey="sidebar-history-search-placeholder"
        aria-label={t('sidebar-history-search-label')}
      />
    {:else}
      <div class="filter-row">
        <SearchField
          bind:value={filter}
          testid="sidebar-filter"
          placeholderKey="sidebar-filter-placeholder"
          aria-label={t('sidebar-filter-label')}
          count={query ? filtered.requests : undefined}
        />
        <ToolbarButton
          icon="plus"
          label={t('sidebar-new-menu')}
          testid="sidebar-new-request"
          onclick={() => openNewMenu(document.querySelector<HTMLElement>('[data-testid="sidebar-new-request"]')!)}
        />
      </div>
    {/if}
    <Segmented
      options={SECTIONS}
      value={section}
      variant="nav"
      label={t('sidebar-sections-label')}
      testid="sidebar-switcher"
      onchange={(next) => view.set(next === 'collections' ? 'requests' : next)}
    />
  </div>

  {#if section === 'environments'}
    <EnvList />
  {:else if section === 'history'}
    <HistoryList />
  {:else}
  {#if !tree}
    <Empty side>{t('sidebar-empty-none')}</Empty>
  {:else if tree.nodes.length === 0}
    <Empty side>{t('sidebar-empty')}</Empty>
  {:else if rows.length === 0}
    <Empty side data-testid="sidebar-no-match">
      <b>{t('sidebar-no-match', { query })}</b>
      <span>{t('sidebar-no-match-hint')}</span>
      {#snippet action()}
        <Button variant="link" testid="sidebar-clear-filter" onclick={clearFilter}>{t('sidebar-clear-filter')}</Button>
      {/snippet}
    </Empty>
  {:else}
    <!-- Focus lives on the rows (roving tabindex): the tree itself is not a tab stop. -->
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div class="list side-tree" role="tree" aria-label={t('sidebar-tree-label')} aria-multiselectable="true" onkeydown={onTreeKey} bind:this={treeEl}>
      <VirtualList items={rows} rowHeight={ROW_PX} row={treeRow} keep={stop} edge bind:this={list} />
    </div>
  {/if}
  {/if}
</div>

{#if ghost}
  {@const g = byId.get(ghost.id)?.node}
  {#if g}
    <div class="ghost follow" style:left="{ghost.x}px" style:top="{ghost.y}px" aria-hidden="true">
      {#if g.kind === 'Request'}<MethodBadge method={draftMethods.get(g.id) ?? g.method ?? ''} kind={g.request_kind ?? 'http'} />{/if}
      {requestLabel(g)}
    </div>
  {/if}
{/if}

{#if configuring}
  <ItemConfigDialog id={configuring} onclose={() => (configuring = null)} />
{/if}

{#snippet treeRow(row: Row, i: number)}
  {@const n = row.node}
  {@const isSelected = selected.includes(n.id)}
  {@const isCurrent = n.kind === 'Request' && n.id === activeTab}
  <!-- Only the current request, or each row of a multi-selection, is drawn selected: a lone folder picked
       to expand it while another request is current stays plain. -->
  {@const multi = isSelected && !isCurrent && selected.length > 1}
  {@const block = blocks.get(n.id)}
  {@const ranges = query ? (filtered.matches.get(n.id)?.ranges ?? []) : []}
  {@const method = draftMethods.get(n.id) ?? n.method ?? ''}
  {@const mark = $gitMarks.get(n.id)}
  {@const label = requestLabel(n)}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    class="row"
    class:on={isCurrent}
    class:multi
    class:jt={multi && (block === 'middle' || block === 'last')}
    class:jb={multi && (block === 'middle' || block === 'first')}
    class:dragging={dragging.includes(n.id)}
    class:drop-into={drop?.id === n.id && drop.at === 'into'}
    class:drop-before={drop?.id === n.id && drop.at === 'before'}
    class:drop-after={drop?.id === n.id && drop.at === 'after'}
    role="treeitem"
    tabindex={i === stop ? 0 : -1}
    onfocus={() => (focusId = n.id)}
    aria-level={row.depth + 1}
    aria-selected={isSelected}
    aria-current={isCurrent ? 'true' : undefined}
    aria-expanded={n.kind === 'Request' ? undefined : query !== '' || !collapsed.has(n.id)}
    data-testid="tree-row"
    data-id={n.id}
    data-kind={n.kind}
    data-method={method || undefined}
    data-index={row.index}
    data-selected={isSelected ? '' : undefined}
    data-block={block}
    style:padding-inline-start="calc(var(--s1) * 2.5 + {row.depth} * var(--indent-tree))"
    title={label === n.name ? (n.url ?? undefined) : `${n.name}\n${n.url}`}
    onclick={(e) => onRowClick(e, row)}
    ondblclick={() => n.kind === 'Request' && tabs.openPinned(n.id)}
    oncontextmenu={(e) => openMenu(e, row)}
    onpointerdown={(e) => onPointerDown(e, row)}
  >
    <!-- One lead grid for every kind: a chevron column (empty on a request) and an icon column holding the
         method badge or the folder glyph, so names at one depth start at one x. -->
    <span class="chevron" class:open={n.kind !== 'Request' && (query !== '' || !collapsed.has(n.id))} data-testid="tree-row-chevron">
      {#if n.kind !== 'Request'}<Icon name="chevron-right" size={9} />{/if}
    </span>
    {#if n.kind === 'Request'}
      <MethodBadge {method} kind={n.request_kind ?? 'http'} />
    {:else}
      <span class="lead" data-testid="tree-row-lead"><FolderGlyph class="fold" size={16} strokeWidth={1.75} aria-hidden="true" /></span>
    {/if}
    {#if renaming === n.id}
      <input
        class="rename"
        data-testid="tree-rename-input"
        aria-label={t('sidebar-rename-label', { name: n.name })}
        bind:value={draft}
        use:focusSelect
        onkeydown={onRenameKey}
        onblur={() => renaming === n.id && commitRename()}
        onclick={(e) => e.stopPropagation()}
      />
    {:else}
      <span class="name" class:collection={n.kind === 'Collection'}>
        {#each splitByRanges(label, ranges) as part, k (k)}{#if part.hit}<mark class="hl">{part.text}</mark>{:else}{part.text}{/if}{/each}
      </span>
      {#if n.kind !== 'Request'}<span class="dim count" data-testid="tree-row-count">{row.count}</span>{/if}
      {#if mark}
        <span
          class="dim git"
          data-testid="tree-row-git"
          data-git={mark}
          title={t(`git-mark-${mark}`)}
          aria-label={t(`git-mark-${mark}`)}
          >{t(`git-letter-${mark}`)}</span
        >
      {/if}
    {/if}
  </div>
{/snippet}

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  .readonly {
    margin: 0;
    padding: var(--s15) var(--s3);
    border-radius: var(--r-sm);
    background: color-mix(in oklch, var(--err), transparent 88%);
    color: var(--fg);
    font-size: var(--fs-chrome);
  }
  .list {
    flex: 1;
    min-block-size: 0;
    /* The end inset is the tree scroller's reserved bar column (`VirtualList` `edge`), on the sidebar's edge. */
    padding-inline-start: calc(var(--s1) * 2.5);
    outline-offset: calc(var(--hairline) * -2);
  }
  .row.drop-into {
    box-shadow: inset 0 0 0 var(--s05) var(--accent);
  }
  /* The line at the bottom edge, painted without moving the row (as the key-value tables draw it). */
  .row.drop-after {
    background-image: linear-gradient(to top, var(--accent) var(--s05), transparent var(--s05));
  }
  .chevron {
    display: inline-flex;
    justify-content: center;
    flex-shrink: 0;
    opacity: 0.6;
    transition: transform var(--fast) var(--ease);
  }
  .chevron.open {
    transform: rotate(90deg);
  }
  /* The folder glyph starts where a badge's text starts. */
  .lead {
    display: inline-flex;
    flex-shrink: 0;
  }
  .name {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* Folders and collections read as the tree's structure: their names are heavier than the requests'. */
  .row[data-kind='Folder'] .name,
  .row[data-kind='Collection'] .name {
    font-weight: var(--fw-semibold);
  }
  /* A folder's request count follows its name, apart from the Git letter at the row's end. */
  .dim.count {
    flex-shrink: 0;
    margin-inline-start: 0;
  }
  /* The Git status letter: a quiet fixed column at the row's end, so letters line up down the tree. */
  .git {
    flex-shrink: 0;
    margin-inline-start: auto;
    inline-size: var(--s3);
    text-align: center;
    color: var(--fg-3);
    font-family: var(--mono);
    font-weight: var(--fw-regular);
  }
  /* A conflict needs the user: it keeps the warning colour and weight. */
  .git[data-git='conflicted'] {
    color: var(--warn);
    font-weight: var(--fw-semibold);
  }
  /* The ghost follows the pointer from just below its tip; it never takes the pointer, so the row under it
     stays the drop target. */
  .ghost.follow {
    position: fixed;
    pointer-events: none;
    translate: var(--s2) var(--s2);
    white-space: nowrap;
  }
  /* A field of its own inside the row: on the selected row it would otherwise inherit the row's tint
     and accent text; it keeps the field background and the normal text colour. */
  .rename {
    flex: 1;
    min-inline-size: 0;
    padding-block: var(--s05);
    padding-inline: var(--s1);
    border: 0;
    border-radius: var(--r-xs);
    background-color: var(--bg);
    background-image: linear-gradient(var(--field-bg), var(--field-bg));
    color: var(--fg);
    box-shadow: inset 0 0 0 var(--hairline) var(--accent);
  }
</style>
