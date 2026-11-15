<script lang="ts">
  import { onMount } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import type { ParentRef, TreeNode_Serialize, WorkspaceEvent_Serialize, WorkspaceTree_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { fold } from '../../i18n/fold';
  import { errorInfo, ipc } from '../../ipc';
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

  const ROW_PX = 28;

  let tree = $state<WorkspaceTree_Serialize | null>(null);
  let filter = $state('');
  const collapsed = new SvelteSet<string>();
  let selected = $state<string[]>([]);
  let renaming = $state<string | null>(null);
  let draft = $state('');
  let menu = $state<{ row: Row; x: number; y: number } | null>(null);
  let menuEl = $state<HTMLElement>();
  let dragging: string[] = [];
  let dropOn = $state<string | null>(null);

  // The store holds the tree once a workspace is opened or edited; before that, ask the engine directly.
  $effect(() => {
    if ($workspace.tree) tree = $workspace.tree;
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
    e.preventDefault();
    if (!selected.includes(row.node.id)) selected = [row.node.id];
    menu = { row, x: e.clientX, y: e.clientY };
  }

  function closeMenuOutside(e: Event) {
    if (menu && !menuEl?.contains(e.target as Node)) menu = null;
  }

  /** Runs a menu entry; failures become error toasts. */
  function act(run: (row: Row) => Promise<unknown> | void) {
    const row = menu?.row;
    menu = null;
    if (!row) return;
    void (async () => {
      try {
        await run(row);
      } catch (e) {
        toasts.error(errorInfo(e));
      }
    })();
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

<svelte:window onpointerdown={closeMenuOutside} onblur={() => (menu = null)} />

<div class="sidebar">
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
    style:padding-inline-start="{0.5 + row.depth * 0.875}rem"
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

{#if menu}
  {@const n = menu.row.node}
  <div
    class="menu"
    role="menu"
    tabindex="-1"
    aria-label={t('sidebar-menu-label', { name: n.name })}
    style:left="{menu.x}px"
    style:top="{menu.y}px"
    bind:this={menuEl}
    onkeydown={(e) => e.key === 'Escape' && (menu = null)}
  >
    {#if n.kind === 'Request'}
      <button type="button" role="menuitem" data-testid="ctx-copy-curl" onclick={() => act(async (r) => copy(await ipc.call('request_export_curl', { id: r.node.id })))}>
        {t('sidebar-copy-curl')}
      </button>
    {/if}
    <button type="button" role="menuitem" data-testid="ctx-copy-path" onclick={() => act(async (r) => copy(await ipc.call('item_path', { id: r.node.id })))}>
      {t('sidebar-copy-path')}
    </button>
    <button type="button" role="menuitem" data-testid="ctx-reveal" onclick={() => act((r) => ipc.call('item_reveal', { id: r.node.id }))}>
      {t('sidebar-reveal')}
    </button>
    <hr />
    <button type="button" role="menuitem" data-testid="ctx-new-request" onclick={() => act(newRequest)}>
      {t('sidebar-new-request')}
    </button>
    <button type="button" role="menuitem" data-testid="ctx-rename" onclick={() => act((r) => startRename(r.node.id))}>
      {t('sidebar-rename')}
    </button>
    <button type="button" role="menuitem" data-testid="ctx-duplicate" onclick={() => act(duplicate)}>
      {t('sidebar-duplicate')}
    </button>
    <hr />
    <button
      type="button"
      role="menuitem"
      class="danger"
      data-testid="ctx-delete"
      onclick={() => act((r) => remove(selected.includes(r.node.id) ? ordered(selected) : [r.node.id]))}
    >
      {t('sidebar-delete')}
    </button>
  </div>
{/if}

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
    /* Method colours: one hue per verb, readable on both themes. */
    --m-get: oklch(0.6 0.14 150);
    --m-post: oklch(0.65 0.14 70);
    --m-put: oklch(0.6 0.13 245);
    --m-patch: oklch(0.6 0.14 300);
    --m-delete: oklch(0.6 0.18 27);
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 0.125rem;
    padding: 0.375rem 0.5rem;
  }
  .toolbar input {
    flex: 1;
    min-inline-size: 0;
    margin-inline-end: 0.25rem;
  }
  .list {
    flex: 1;
    min-block-size: 0;
    outline-offset: -2px;
  }
  .empty {
    margin: 0;
    padding: 1rem 0.875rem;
    color: var(--text-muted);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 0.375rem;
    block-size: 100%;
    padding-inline-end: 0.5rem;
    cursor: default;
    user-select: none;
    white-space: nowrap;
  }
  .row:hover {
    background: var(--surface-2);
  }
  .row.selected {
    background: var(--selection);
  }
  .row.drop-into {
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .row.drop-before {
    box-shadow: inset 0 2px 0 var(--accent);
  }
  .chevron {
    flex-shrink: 0;
    inline-size: 0.875rem;
    block-size: 0.875rem;
    fill: none;
    stroke: var(--text-muted);
    stroke-width: 1.5;
    stroke-linecap: round;
    transition: transform 150ms var(--ease-out);
  }
  .chevron.open {
    transform: rotate(90deg);
  }
  .method {
    flex-shrink: 0;
    inline-size: 3.25rem;
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: var(--editor-font);
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--text-muted);
  }
  [data-method='GET'] .method {
    color: var(--m-get);
  }
  [data-method='POST'] .method {
    color: var(--m-post);
  }
  [data-method='PUT'] .method {
    color: var(--m-put);
  }
  [data-method='PATCH'] .method {
    color: var(--m-patch);
  }
  [data-method='DELETE'] .method {
    color: var(--m-delete);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .name.collection {
    font-weight: 600;
  }
  .rename {
    flex: 1;
    min-inline-size: 0;
    padding-block: 0.125rem;
  }
  .menu {
    position: fixed;
    z-index: var(--z-modal);
    display: flex;
    flex-direction: column;
    min-inline-size: 12rem;
    padding: 0.25rem;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: var(--shadow-lg);
  }
  .menu button {
    border-color: transparent;
    background: transparent;
    text-align: start;
    padding: 0.3125rem 0.625rem;
  }
  .menu button:hover,
  .menu button:focus-visible {
    background: var(--surface-2);
  }
  .menu .danger {
    color: var(--danger);
  }
  .menu hr {
    margin: 0.25rem 0;
    border: 0;
    border-block-start: 1px solid var(--border);
  }
  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }
  }
</style>
