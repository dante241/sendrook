<script lang="ts">
  import { onDestroy } from 'svelte';
  import { get } from 'svelte/store';
  import { executeCommand } from '../../commands';
  import { t } from '../../i18n';
  import { DETACH_THRESHOLD_PX, isOutside } from '../../ipc';
  import { disposeContextMenus, openContextMenu, showContextMenu, type MenuEntry } from '../../native-menu';
  import { responses } from '../../stores/responses';
  import { tabs, type Tab } from '../../stores/tabs';
  import { findNode, workspace } from '../../stores/workspace';
  import { requestLabel } from '../../request-label';
  import Icon from '../../ui/Icon.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import { detachTab, openInNewWindow } from '../../windows';
  import ConflictDialog from './ConflictDialog.svelte';

  // Region entry: the open requests as tabs (roving focus) with a button for a new one, their native
  // menu, drag to reorder, drag out of the window to detach, and on-disk conflicts.

  let { onopenbeside }: { onopenbeside?: (tabId: string) => void } = $props();

  let bar: HTMLElement;
  let dragged: string | null = null;
  let dropTarget = $state<string | null>(null);
  /** Conflicts the user put aside with Esc; the tab keeps its marker and can reopen the question. */
  let dismissed = $state<string[]>([]);
  /** Tab holding the roving focus after arrow keys; `null` = the active tab. */
  let focusId = $state<string | null>(null);
  /** A pressed tab, being dragged once it moved past the threshold. */
  let press: { tab: Tab; x: number; y: number; dragging: boolean } | null = null;

  const activeId = $derived($tabs.active);
  const roving = $derived(
    focusId && $tabs.items.some((tab) => tab.id === focusId) ? focusId : (activeId ?? $tabs.items[0]?.id ?? null),
  );
  $effect(() => {
    void activeId;
    focusId = null;
  });

  /** First conflict of an open request still waiting for an answer. */
  const conflict = $derived.by(() => {
    const open = new Set($tabs.items.map((tab) => tab.requestId));
    const entry = Object.entries($workspace.conflicts).find(([id]) => open.has(id) && !dismissed.includes(id));
    return entry ? { id: entry[0], kind: entry[1] } : null;
  });

  function menuItems(tab: Tab): MenuEntry[] {
    // Pinned tabs never close from these items, so only unpinned ones count as something to close.
    const items = get(tabs).items;
    const at = items.findIndex((other) => other.id === tab.id);
    const others = items.some((other) => other.id !== tab.id && !other.pinned);
    const right = items.slice(at + 1).some((other) => !other.pinned);
    // A tab whose send is running cannot move to another window until it finishes.
    const movable = !responses.isSending(tab.id);
    return [
      { id: 'tab-pin', label: t(tab.pinned ? 'tabs-unpin' : 'tabs-pin'), action: () => tabs.pin(tab.id, !tab.pinned) },
      { separator: true },
      { id: 'tab-close-others', label: t('tabs-close-others'), enabled: others, action: () => tabs.closeOthers(tab.id) },
      { id: 'tab-close-right', label: t('tabs-close-right'), enabled: right, action: () => tabs.closeRight(tab.id) },
      { id: 'tab-close-all', label: t('tabs-close-all'), action: () => tabs.closeAll() },
      { separator: true },
      { id: 'tab-open-beside', label: t('tabs-open-beside'), action: () => onopenbeside?.(tab.id) },
      {
        id: 'tab-open-window',
        label: t('tabs-open-window'),
        enabled: movable,
        action: () => openInNewWindow({ type: 'request', request_id: tab.requestId }),
      },
      { id: 'tab-detach', label: t('tabs-detach'), enabled: movable, action: () => detachTab(tab.id) },
    ];
  }

  function tabEls(): HTMLElement[] {
    return [...bar.querySelectorAll<HTMLElement>('[role="tab"]')];
  }

  function focusAt(index: number) {
    const items = get(tabs).items;
    const tab = items[(index + items.length) % items.length];
    if (!tab) return;
    focusId = tab.id;
    tabEls()
      .find((el) => el.dataset.id === tab.id)
      ?.focus();
  }

  function onKey(e: KeyboardEvent, tab: Tab) {
    const index = get(tabs).items.findIndex((other) => other.id === tab.id);
    const last = get(tabs).items.length - 1;
    if (e.key === 'ArrowRight') focusAt(index + 1);
    else if (e.key === 'ArrowLeft') focusAt(index - 1);
    else if (e.key === 'Home') focusAt(0);
    else if (e.key === 'End') focusAt(last);
    else if (e.key === 'Enter' || e.key === ' ') tabs.activate(tab.id);
    else if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) {
      const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
      void showContextMenu(menuItems(tab), { x: rect.left, y: rect.bottom });
    } else return;
    e.preventDefault();
  }

  function drop(target: string) {
    const from = dragged;
    dragged = null;
    dropTarget = null;
    if (!from || from === target) return;
    tabs.move(from, get(tabs).items.findIndex((tab) => tab.id === target));
  }

  const windowRect = () => ({ left: 0, top: 0, right: window.innerWidth, bottom: window.innerHeight });

  function onPointerDown(e: PointerEvent, tab: Tab) {
    if (e.button > 0) return;
    press = { tab, x: e.clientX, y: e.clientY, dragging: false };
    try {
      (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    } catch {
      // Capture only keeps moves outside the bar coming; without it a drop out of the window is missed.
    }
  }

  function onPointerMove(e: PointerEvent) {
    if (!press || press.dragging) return;
    press.dragging = Math.hypot(e.clientX - press.x, e.clientY - press.y) >= DETACH_THRESHOLD_PX;
  }

  function onPointerUp(e: PointerEvent) {
    const done = press;
    press = null;
    if (done?.dragging && isOutside({ x: e.clientX, y: e.clientY }, windowRect())) void detachTab(done.tab.id);
  }

  /** Escape cancels a drag, pointer or native: its end then changes nothing. */
  function onWindowKey(e: KeyboardEvent) {
    if (e.key !== 'Escape' || (!press && !dragged)) return;
    press = null;
    dragged = null;
    dropTarget = null;
    e.preventDefault();
  }

  onDestroy(disposeContextMenus);
</script>

<svelte:window onkeydown={onWindowKey} />

<div class="tabs">
  <div class="strip" role="tablist" aria-label={t('tabs-label')} data-testid="tabbar" bind:this={bar}>
    {#each $tabs.items as tab (tab.id)}
      {@const node = findNode($workspace.tree, tab.requestId)}
      {@const name = node?.name ?? tab.draft?.name ?? tab.requestId}
      <!-- A request still named like a new one shows its URL path; the tooltip keeps its real name. -->
      {@const label = node ? requestLabel(node) : name}
      <!-- The draft's method once its editor has loaded it (unsaved changes included), else the saved one. -->
      {@const method = tab.method ?? node?.method}
      {@const conflicted = tab.requestId in $workspace.conflicts}
      <!-- The tab's buttons sit beside its `role="tab"` element (never inside it); the wrapper is only
           layout, and takes the pointer, menu and drag input of the whole tab. -->
      <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
      <div
        role="presentation"
        class="tab cell"
        class:on={tab.id === $tabs.active}
        class:pinned={tab.pinned}
        class:drop={dropTarget === tab.id}
        draggable="true"
        onclick={() => tabs.activate(tab.id)}
        ondblclick={() => tabs.openPinned(tab.requestId)}
        onauxclick={(e) => e.button === 1 && tabs.requestClose(tab.id)}
        oncontextmenu={(e) => openContextMenu(e, menuItems(tab))}
        onpointerdown={(e) => onPointerDown(e, tab)}
        onpointermove={onPointerMove}
        onpointerup={onPointerUp}
        onpointercancel={() => (press = null)}
        ondragstart={(e) => {
          dragged = tab.id;
          e.dataTransfer?.setData('text/plain', tab.id);
          if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
        }}
        ondragover={(e) => {
          if (!dragged) return;
          e.preventDefault();
          dropTarget = tab.id;
        }}
        ondragleave={() => dropTarget === tab.id && (dropTarget = null)}
        ondrop={(e) => {
          e.preventDefault();
          drop(tab.id);
        }}
        ondragend={(e) => {
          // The webview took over the drag from the pointer: a drag that ended beyond the window detaches.
          const out = dragged === tab.id && e.dataTransfer?.dropEffect === 'none';
          dragged = null;
          dropTarget = null;
          if (out && isOutside({ x: e.clientX, y: e.clientY }, windowRect())) void detachTab(tab.id);
        }}
      >
        <!-- Mouse shortcut on the left of the tab; a tablist owns only tabs, so it stays out of the
             accessibility tree (Mod+W and the menu close too). A pinned tab closes from its menu only. -->
        {#if !tab.pinned}
          <button
            type="button"
            class="x"
            tabindex="-1"
            aria-hidden="true"
            title={t(tab.dirty ? 'tabs-close-dirty' : 'tabs-close', { name })}
            onclick={(e) => {
              e.stopPropagation();
              tabs.requestClose(tab.id);
            }}
          >
            <Icon name="x" size={9} />
          </button>
        {/if}
        <div
          role="tab"
          tabindex={tab.id === roving ? 0 : -1}
          class="label"
          class:preview={tab.preview}
          data-testid="tab"
          data-id={tab.id}
          data-request-id={tab.requestId}
          data-active={tab.id === $tabs.active || undefined}
          data-preview={tab.preview || undefined}
          data-pinned={tab.pinned || undefined}
          data-dirty={tab.dirty || undefined}
          data-unsaved={tab.draft ? 'true' : undefined}
          data-conflict={conflicted || undefined}
          aria-selected={tab.id === $tabs.active}
          title={name}
          onkeydown={(e) => onKey(e, tab)}
        >
          {#if tab.pinned}<Icon name="pin" size={12} label={t('tabs-pinned')} />{/if}
          <!-- A pinned tab shows its pin only; method and name stay for its name and tooltip. -->
          {#if method}<span class:sr={tab.pinned}><MethodBadge {method} kind={node?.request_kind ?? 'http'} testid="tab-method" /></span>{/if}
          <span class="t" class:sr={tab.pinned}>{label}</span>
          {#if tab.dirty}<span class="dot" role="img" aria-label={t('tabs-unsaved')} data-testid="tab-dirty"></span>{/if}
        </div>
        {#if conflicted}
          <!-- Reopens the question put aside with Esc; mouse only, like the close button. -->
          <button
            type="button"
            class="warn"
            tabindex="-1"
            aria-hidden="true"
            title={t('tabs-conflict-show')}
            onclick={(e) => {
              e.stopPropagation();
              dismissed = dismissed.filter((id) => id !== tab.requestId);
            }}
          >
            <Icon name="triangle-alert" size={12} />
          </button>
        {/if}
      </div>
    {/each}
  </div>
  <button type="button" class="tab-add" data-testid="tab-add" aria-label={t('tabs-new')} title={t('tabs-new')} onclick={() => executeCommand('new-request')}>
    <Icon name="plus" size={12} />
  </button>
</div>

{#if conflict}
  {#key conflict.id}
    <ConflictDialog id={conflict.id} kind={conflict.kind} onclose={() => (dismissed = [...dismissed, conflict.id])} />
  {/key}
{/if}

<style>
  /* The tabs hug their labels; the toolbar's free space after the new-tab button drags the window. */
  .strip {
    display: flex;
    flex: 0 1 auto;
    gap: var(--s1);
    align-items: center;
    min-inline-size: 0;
    block-size: 100%;
  }
  .cell.drop {
    box-shadow: inset var(--s05) 0 0 var(--accent);
  }
  .label {
    display: flex;
    align-items: center;
    gap: var(--s15);
    align-self: stretch;
    min-inline-size: 0;
    border-radius: var(--r-pill);
  }
  /* Pinned tabs are compact, icon-only capsules at the start of the strip. */
  .cell.pinned {
    flex: 0 0 calc(var(--s1) * 11);
    min-inline-size: 0;
    padding: 0;
  }
  .label.preview {
    font-style: italic;
  }
  .label :global(svg) {
    flex-shrink: 0;
  }
  /* The close button shows on the selected tab and on hover. */
  .x {
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .cell:hover .x,
  .cell.on .x,
  .x:hover {
    opacity: 1;
  }
  .x:hover {
    background: var(--fill-2);
  }
  .dot {
    flex-shrink: 0;
  }
  .warn {
    position: absolute;
    inset-inline-end: calc(var(--s1) * 1.25);
    display: flex;
    align-items: center;
    color: var(--err);
  }
</style>
