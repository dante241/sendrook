<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { save } from '@tauri-apps/plugin-dialog';
  import type { ParentRef, TreeNode_Serialize, WorkspaceEvent_Serialize, WorkspaceTree_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { fold } from '../../i18n/fold';
  import { errorInfo, ipc, listenWindow } from '../../ipc';
  import { disposeContextMenus, openContextMenu, showContextMenu, type MenuEntry } from '../../native-menu';
  import { tabs } from '../../stores/tabs';
  import { toasts } from '../../stores/toasts';
  import { workspace } from '../../stores/workspace';
  import EmptyState from '../common/EmptyState.svelte';
  import VirtualList from '../common/VirtualList.svelte';
  import ItemConfigDialog from '../config/ItemConfigDialog.svelte';

  // The request tree: filter, expand/collapse, selection, inline rename, context menu, drag and drop.

  interface Row {
    node: TreeNode_Serialize;
    depth: number;
    /** Position among its siblings (what `item_move` counts in). */
    index: number;
    parent: ParentRef;
  }

  /** Row height for virtual scrolling; must equal `--size-row-tree` in tokens.css. */
  const ROW_PX = 28;

  let tree = $state<WorkspaceTree_Serialize | null>(null);
  let filter = $state('');
  const collapsed = new SvelteSet<string>();
  let selected = $state<string[]>([]);
  let renaming = $state<string | null>(null);
  let draft = $state('');
  let dragging: string[] = [];
  let dropOn = $state<string | null>(null);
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
  let list = $state<{ scrollToIndex: (index: number) => void }>();

  // The store holds the tree once a workspace is opened or edited; before that, ask the engine directly.
  $effect(() => {
    if ($workspace.tree) tree = $workspace.tree;
  });

  // The selected row follows the active request tab. A multi-selection that already holds the active
  // request is kept (its tab may open after the clicks); when the last tab closes, nothing stays selected.
  const activeTab = $derived($tabs.items.find((t) => t.id === $tabs.active)?.requestId ?? null);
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
    return () => {
      alive = false;
      unlisten?.();
    };
  });

  const childRef = (n: TreeNode_Serialize): ParentRef => (n.kind === 'Collection' ? { Collection: n.id } : { Folder: n.id });

  /** Every node by id, in tree order. */
  const byId = $derived.by(() => {
    const map = new Map<string, Row>();
    const walk = (nodes: TreeNode_Serialize[], depth: number, parent: ParentRef) =>
      nodes.forEach((node, index) => {
        map.set(node.id, { node, depth, index, parent });
        walk(node.children, depth + 1, childRef(node));
      });
    if (tree) walk(tree.nodes, 0, 'Workspace');
    return map;
  });

  const query = $derived(fold(filter.trim()));

  const matches = (n: TreeNode_Serialize) => [n.name, n.url ?? '', n.method ?? ''].some((s) => fold(s).includes(query));
  const hits = (n: TreeNode_Serialize): boolean => matches(n) || n.children.some(hits);

  /** Visible rows. While filtering: only hits and their parents; expansion is left alone. */
  const rows = $derived.by(() => {
    const out: Row[] = [];
    const walk = (nodes: TreeNode_Serialize[], depth: number, parent: ParentRef) =>
      nodes.forEach((node, index) => {
        if (query && !hits(node)) return;
        out.push({ node, depth, index, parent });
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

  const isOpen = (n: TreeNode_Serialize) => n.kind !== 'Request' && (query !== '' || !collapsed.has(n.id));
  const parentId = (r: Row) => (r.parent === 'Workspace' ? null : Object.values(r.parent)[0]);

  /** `ids` in tree order. */
  const ordered = (ids: string[]) => [...byId.keys()].filter((id) => ids.includes(id));

  function setAll(collapse: boolean) {
    collapsed.clear();
    if (collapse) for (const [id, r] of byId) if (r.node.kind !== 'Request') collapsed.add(id);
  }

  function toggle(id: string) {
    if (collapsed.has(id)) collapsed.delete(id);
    else collapsed.add(id);
  }

  function onRowClick(e: MouseEvent, row: Row) {
    const id = row.node.id;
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

  /** WAI-ARIA tree keys on the focused row, then Delete/F2 on the selection. */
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
    if (selected.length === 0) return;
    if (e.key === 'Delete' || (e.key === 'Backspace' && (e.metaKey || e.ctrlKey))) {
      e.preventDefault();
      void remove(ordered(selected));
    } else if (e.key === 'F2' && selected.length === 1) {
      e.preventDefault();
      startRename(selected[0]);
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
        if (!isOpen(n)) collapsed.delete(n.id);
        else if (rows[at + 1]?.depth === row.depth + 1) void focusRow(at + 1);
        return true;
      case 'ArrowLeft': {
        if (isOpen(n) && query === '') {
          collapsed.add(n.id);
          return true;
        }
        const up = parentId(row);
        if (up) void focusRow(rows.findIndex((r) => r.node.id === up));
        return true;
      }
      case 'Enter':
        selected = [n.id];
        if (n.kind === 'Request') tabs.openPreview(n.id);
        else toggle(n.id);
        return true;
      default:
        return false;
    }
  }

  async function remove(ids: string[]) {
    const name = byId.get(ids[0])?.node.name ?? '';
    const undo = await workspace.remove(ids);
    if (undo === undefined) return;
    selected = [];
    toasts.info('sidebar-deleted', { count: ids.length, name }, {
      label: 'sidebar-undo',
      testid: 'toast-undo',
      run: () => void workspace.restore(undo),
    });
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
      action: () => act(row, run),
    });
    const up = parentId(row);
    const siblings = (up ? byId.get(up)?.node.children.length : tree?.nodes.length) ?? 0;
    // `item_move` counts the index with the moved item taken out, so one step either way is ±1.
    const step = (by: number) => (r: Row) => workspace.move([r.node.id], r.parent, r.index + by);
    const request = row.node.kind === 'Request';
    return [
      ...(request
        ? [
            entry('ctx-copy-curl', 'sidebar-copy-curl', async (r) =>
              copy((await ipc.call('request_export_snippet', { id: r.node.id, lang: 'curl' })).text),
            ),
            entry('ctx-copy-snippet', 'sidebar-copy-snippet', (r) => oncopysnippet?.(r.node.id)),
          ]
        : []),
      entry('ctx-copy-path', 'sidebar-copy-path', async (r) => copy(await ipc.call('item_path', { id: r.node.id }))),
      entry('ctx-reveal', 'sidebar-reveal', (r) => ipc.call('item_reveal', { id: r.node.id })),
      { separator: true },
      entry('ctx-new-request', 'sidebar-new-request', newRequest),
      ...(request
        ? []
        : [
            entry('ctx-import', 'sidebar-import', (r) => onimport?.(childRef(r.node))),
            entry('ctx-export-postman', 'sidebar-export-postman', exportPostman),
          ]),
      entry('ctx-rename', 'sidebar-rename', (r) => startRename(r.node.id)),
      entry('ctx-duplicate', 'sidebar-duplicate', duplicate),
      entry('ctx-move-up', 'sidebar-move-up', step(-1), row.index > 0),
      entry('ctx-move-down', 'sidebar-move-down', step(1), row.index < siblings - 1),
      { separator: true },
      ...(request
        ? [
            entry('ctx-open-beside', 'sidebar-open-beside', (r) => onopenbeside?.(r.node.id)),
            entry('ctx-open-window', 'sidebar-open-window', (r) => onopenwindow?.(r.node.id)),
            { separator: true } as const,
          ]
        : []),
      ...(request
        ? []
        : [
            entry('configure', 'sidebar-configure', (r) => {
              configuring = r.node.id;
            }),
            ...(row.node.kind === 'Collection'
              ? [entry('ctx-collection-docs', 'sidebar-collection-docs', (r) => oncollectiondocs?.(r.node.id))]
              : []),
            { separator: true } as const,
          ]),
      entry('ctx-delete', 'sidebar-delete', () => remove(targets)),
    ];
  }

  onDestroy(disposeContextMenus);

  /** Runs a menu entry; failures become error toasts. */
  async function act(row: Row, run: (row: Row) => Promise<unknown> | void) {
    try {
      await run(row);
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  /** Asks where to save, then the engine writes the collection or folder as a Postman v2.1 file. */
  async function exportPostman(row: Row) {
    const path = await save({ defaultPath: `${row.node.name}.postman_collection.json` });
    if (!path) return;
    const saved = await ipc.call('collection_export', { id: row.node.id, format: 'postman', path });
    toasts.info('export-postman-done', { warnings: saved.warnings.length });
  }

  async function copy(text: string) {
    await navigator.clipboard.writeText(text);
    toasts.info('sidebar-copied');
  }

  async function newRequest(row: Row) {
    const parent = row.node.kind === 'Request' ? row.parent : childRef(row.node);
    if (row.node.kind !== 'Request') collapsed.delete(row.node.id);
    const id = await workspace.createItem(parent, 'Request', t('sidebar-request-new-name'), null);
    if (!id) return;
    selected = [id];
    tabs.openPinned(id);
  }

  async function duplicate(row: Row) {
    const id = await workspace.duplicate(row.node.id, t('sidebar-duplicate-name', { name: row.node.name }));
    if (id) selected = [id];
  }

  function onDragStart(e: DragEvent, row: Row) {
    if (!selected.includes(row.node.id)) selected = [row.node.id];
    dragging = ordered(selected);
    e.dataTransfer?.setData('text/plain', dragging.join('\n'));
    if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
  }

  function onDragOver(e: DragEvent, row: Row) {
    if (dragging.length === 0 || dragging.includes(row.node.id)) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    dropOn = row.node.id;
  }

  /** Into a folder/collection (at its end), else before the row; collections only reorder among themselves.
   *  `item_move` counts `index` after the moved items are taken out, so dragged siblings above it don't count. */
  function onDrop(e: DragEvent, row: Row) {
    e.preventDefault();
    const ids = dragging;
    dragging = [];
    dropOn = null;
    if (ids.length === 0 || ids.includes(row.node.id)) return;
    const into = row.node.kind !== 'Request' && !ids.some((id) => byId.get(id)?.node.kind === 'Collection');
    const parent = into ? childRef(row.node) : row.parent;
    const index = into ? row.node.children.length : row.index;
    const key = JSON.stringify(parent);
    const above = ids.filter((id) => {
      const r = byId.get(id);
      return r !== undefined && r.index < index && JSON.stringify(r.parent) === key;
    }).length;
    void workspace.move(ids, parent, index - above);
  }

  function onDragEnd() {
    dragging = [];
    dropOn = null;
  }
</script>

<div class="sidebar" data-testid="sidebar-tree">
  <div class="toolbar">
    <input
      type="search"
      data-testid="sidebar-filter"
      placeholder={t('sidebar-filter-placeholder')}
      aria-label={t('sidebar-filter-label')}
      bind:value={filter}
      onkeydown={(e) => e.key === 'Escape' && (filter = '')}
    />
    <button type="button" class="icon" data-testid="collapse-all" title={t('sidebar-collapse-all')} aria-label={t('sidebar-collapse-all')} onclick={() => setAll(true)}>
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5 3.5l3 3 3-3M5 12.5l3-3 3 3" /></svg>
    </button>
    <button type="button" class="icon" data-testid="expand-all" title={t('sidebar-expand-all')} aria-label={t('sidebar-expand-all')} onclick={() => setAll(false)}>
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5 6l3-3 3 3M5 10l3 3 3-3" /></svg>
    </button>
  </div>

  {#if !tree}
    <EmptyState message={t('sidebar-empty-none')} />
  {:else if tree.nodes.length === 0}
    <EmptyState message={t('sidebar-empty')} />
  {:else if rows.length === 0}
    <EmptyState message={t('sidebar-no-match', { query: filter.trim() })} />
  {:else}
    <!-- Focus lives on the rows (roving tabindex): the tree itself is not a tab stop. -->
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div class="list" role="tree" aria-label={t('sidebar-tree-label')} aria-multiselectable="true" onkeydown={onTreeKey}>
      <VirtualList items={rows} rowHeight={ROW_PX} row={treeRow} keep={stop} bind:this={list} />
    </div>
  {/if}
</div>

{#if configuring}
  <ItemConfigDialog id={configuring} onclose={() => (configuring = null)} />
{/if}

{#snippet treeRow(row: Row, i: number)}
  {@const n = row.node}
  {@const isSelected = selected.includes(n.id)}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    class="row"
    class:selected={isSelected}
    class:drop-into={dropOn === n.id && n.kind !== 'Request'}
    class:drop-before={dropOn === n.id && n.kind === 'Request'}
    role="treeitem"
    tabindex={i === stop ? 0 : -1}
    onfocus={() => (focusId = n.id)}
    aria-level={row.depth + 1}
    aria-selected={isSelected}
    aria-expanded={n.kind === 'Request' ? undefined : query !== '' || !collapsed.has(n.id)}
    data-testid="tree-row"
    data-id={n.id}
    data-kind={n.kind}
    data-method={n.method ?? undefined}
    data-index={row.index}
    data-selected={isSelected ? '' : undefined}
    draggable={renaming !== n.id}
    style:padding-inline-start="calc(var(--space-4) + {row.depth} * var(--indent-step))"
    title={n.url ?? undefined}
    onclick={(e) => onRowClick(e, row)}
    ondblclick={() => n.kind === 'Request' && tabs.openPinned(n.id)}
    oncontextmenu={(e) => openMenu(e, row)}
    ondragstart={(e) => onDragStart(e, row)}
    ondragover={(e) => onDragOver(e, row)}
    ondragleave={() => dropOn === n.id && (dropOn = null)}
    ondrop={(e) => onDrop(e, row)}
    ondragend={onDragEnd}
  >
    {#if n.kind === 'Request'}
      <span class="method">{n.method}</span>
    {:else}
      <svg class="chevron" class:open={query !== '' || !collapsed.has(n.id)} viewBox="0 0 16 16" aria-hidden="true">
        <path d="M6 4l4 4-4 4" />
      </svg>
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
      <span class="name" class:collection={n.kind === 'Collection'}>{n.name}</span>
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
  .toolbar {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-3) var(--space-4);
  }
  .toolbar input {
    flex: 1;
    min-inline-size: 0;
    margin-inline-end: var(--space-2);
  }
  .list {
    flex: 1;
    min-block-size: 0;
    outline-offset: calc(var(--border-width) * -2);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    block-size: 100%;
    padding-inline-end: var(--space-4);
    white-space: nowrap;
  }
  .row:hover {
    background: var(--color-surface-2);
  }
  .row.selected {
    background: var(--color-selection);
  }
  .row.drop-into {
    box-shadow: inset 0 0 0 var(--space-1) var(--color-accent);
  }
  .row.drop-before {
    box-shadow: inset 0 var(--space-1) 0 var(--color-accent);
  }
  .chevron {
    flex-shrink: 0;
    inline-size: var(--indent-step);
    block-size: var(--indent-step);
    fill: none;
    stroke: var(--color-text-muted);
    stroke-width: 1.5;
    stroke-linecap: round;
    transition: transform var(--duration-fast) var(--ease-out);
  }
  .chevron.open {
    transform: rotate(90deg);
  }
  .method {
    flex-shrink: 0;
    inline-size: calc(var(--space-8) + var(--space-5) + var(--space-4));
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: var(--editor-font);
    font-size: var(--font-size-small);
    font-weight: var(--font-weight-semibold);
    color: var(--color-method-other);
  }
  [data-method='GET'] .method {
    color: var(--color-method-get);
  }
  [data-method='POST'] .method {
    color: var(--color-method-post);
  }
  [data-method='PUT'] .method {
    color: var(--color-method-put);
  }
  [data-method='PATCH'] .method {
    color: var(--color-method-patch);
  }
  [data-method='DELETE'] .method {
    color: var(--color-method-delete);
  }
  [data-method='HEAD'] .method {
    color: var(--color-method-head);
  }
  [data-method='OPTIONS'] .method {
    color: var(--color-method-options);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .name.collection {
    font-weight: var(--font-weight-semibold);
  }
  .rename {
    flex: 1;
    min-inline-size: 0;
    padding-block: var(--space-1);
  }
</style>
