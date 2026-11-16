<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import type { ParentRef, TreeNode_Serialize, WorkspaceEvent_Serialize, WorkspaceTree_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { fold } from '../../i18n/fold';
  import { errorInfo, ipc } from '../../ipc';
  import { disposeContextMenus, openContextMenu, type MenuEntry } from '../../native-menu';
  import { tabs } from '../../stores/tabs';
  import { toasts } from '../../stores/toasts';
  import { workspace } from '../../stores/workspace';
  import VirtualList from '../common/VirtualList.svelte';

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

  // The store holds the tree once a workspace is opened or edited; before that, ask the engine directly.
  $effect(() => {
    if ($workspace.tree) tree = $workspace.tree;
  });

  // The selected row follows the active request tab. A multi-selection that already holds the active
  // request is kept (its tab may open after the clicks); when the last tab closes, a selection that only
  // followed that tab is cleared, while one the user clicked since then stays.
  const activeTab = $derived($tabs.active);
  /** The tab id the selection last followed; a row click resets it so the click's selection is kept. */
  let followed: string | null = null;
  $effect(() => {
    const id = activeTab;
    untrack(() => {
      if (id && !selected.includes(id)) selected = [id];
      else if (!id && selected.length === 1 && selected[0] === followed) selected = [];
      followed = id;
    });
  });

  onMount(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    ipc.call('workspace_tree').then(
      (loaded) => {
        if (alive) tree = loaded;
      },
      () => {}, // no workspace open yet: the store fills the tree when one is opened
    );
    void ipc
      .listen<WorkspaceEvent_Serialize>('workspace://changed', (event) => (tree = event.tree))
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
    followed = null;
    if (e.metaKey || e.ctrlKey) {
      selected = selected.includes(id) ? selected.filter((s) => s !== id) : [...selected, id];
      return;
    }
    selected = [id];
    if (row.node.kind === 'Request') tabs.openPreview(id);
    else toggle(id);
  }

  function onTreeKey(e: KeyboardEvent) {
    if (renaming || selected.length === 0) return;
    if (e.key === 'Delete' || (e.key === 'Backspace' && (e.metaKey || e.ctrlKey))) {
      e.preventDefault();
      void remove(ordered(selected));
    } else if (e.key === 'F2' && selected.length === 1) {
      e.preventDefault();
      startRename(selected[0]);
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

  /** Native context menu of a row; ids and order match the M1 menu. */
  function menuItems(row: Row): MenuEntry[] {
    const entry = (id: string, label: string, run: (row: Row) => Promise<unknown> | void): MenuEntry => ({
      id,
      label: t(label),
      action: () => act(row, run),
    });
    return [
      ...(row.node.kind === 'Request'
        ? [
            entry('ctx-copy-curl', 'sidebar-copy-curl', async (r) =>
              copy(await ipc.call('request_export_curl', { id: r.node.id })),
            ),
          ]
        : []),
      entry('ctx-copy-path', 'sidebar-copy-path', async (r) => copy(await ipc.call('item_path', { id: r.node.id }))),
      entry('ctx-reveal', 'sidebar-reveal', (r) => ipc.call('item_reveal', { id: r.node.id })),
      { separator: true },
      entry('ctx-new-request', 'sidebar-new-request', newRequest),
      entry('ctx-rename', 'sidebar-rename', (r) => startRename(r.node.id)),
      entry('ctx-duplicate', 'sidebar-duplicate', duplicate),
      { separator: true },
      entry('ctx-delete', 'sidebar-delete', (r) =>
        remove(selected.includes(r.node.id) ? ordered(selected) : [r.node.id]),
      ),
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
    <p class="empty">{t('sidebar-empty-none')}</p>
  {:else if tree.nodes.length === 0}
    <p class="empty">{t('sidebar-empty')}</p>
  {:else if rows.length === 0}
    <p class="empty">{t('sidebar-no-match', { query: filter.trim() })}</p>
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="list" role="tree" tabindex="0" aria-label={t('sidebar-tree-label')} aria-multiselectable="true" onkeydown={onTreeKey}>
      <VirtualList items={rows} rowHeight={ROW_PX} row={treeRow} />
    </div>
  {/if}
</div>

{#snippet treeRow(row: Row)}
  {@const n = row.node}
  {@const isSelected = selected.includes(n.id)}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    class="row"
    class:selected={isSelected}
    class:drop-into={dropOn === n.id && n.kind !== 'Request'}
    class:drop-before={dropOn === n.id && n.kind === 'Request'}
    role="treeitem"
    tabindex="-1"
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
  .empty {
    margin: 0;
    padding: var(--space-6) var(--space-5);
    color: var(--color-text-muted);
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
