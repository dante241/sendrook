<script lang="ts">
  import { onDestroy } from 'svelte';
  import { get } from 'svelte/store';
  import { t } from '../../i18n';
  import { DETACH_THRESHOLD_PX, isOutside } from '../../ipc';
  import { disposeContextMenus, openContextMenu, showContextMenu, type MenuEntry } from '../../native-menu';
  import { responses } from '../../stores/responses';
  import { tabs, type Tab } from '../../stores/tabs';
  import { findNode, workspace } from '../../stores/workspace';
  import { detachTab, openInNewWindow } from '../../windows';
  import ConflictDialog from './ConflictDialog.svelte';

  // Region entry: the open requests as tabs (roving focus), their native menu, drag to reorder, drag out
  // of the window to detach, and on-disk conflicts.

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

<div class="tabbar" role="tablist" aria-label={t('tabs-label')} data-testid="tabbar" bind:this={bar}>
  {#each $tabs.items as tab (tab.id)}
    {@const name = findNode($workspace.tree, tab.requestId)?.name ?? tab.requestId}
    {@const conflicted = tab.requestId in $workspace.conflicts}
    <!-- The tab's buttons sit beside its `role="tab"` element (never inside it); the wrapper is only
         layout, and takes the pointer, menu and drag input of the whole tab. -->
    <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
    <div
      role="presentation"
      class="tab"
      class:preview={tab.preview}
      class:drop={dropTarget === tab.id}
      class:selected={tab.id === $tabs.active}
      class:pinned={tab.pinned}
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
      <div
        role="tab"
        tabindex={tab.id === roving ? 0 : -1}
        class="label"
        data-testid="tab"
        data-id={tab.id}
        data-request-id={tab.requestId}
        data-active={tab.id === $tabs.active || undefined}
        data-preview={tab.preview || undefined}
        data-pinned={tab.pinned || undefined}
        data-dirty={tab.dirty || undefined}
        data-conflict={conflicted || undefined}
        aria-selected={tab.id === $tabs.active}
        title={name}
        onkeydown={(e) => onKey(e, tab)}
      >
        {#if tab.pinned}
          <svg class="pin" viewBox="0 0 16 16" role="img" aria-label={t('tabs-pinned')}><path d="M6 2h4l-.5 4 2.5 2.5H4L6.5 6zM8 8.5V14" /></svg>
        {/if}
        <span class="name">{name}</span>
      </div>
      {#if conflicted}
        <!-- Mouse shortcuts beside the tab; a tablist owns only tabs, so they stay out of the
             accessibility tree (the conflict dialog opens by itself, Mod+W and the menu close). -->
        <button
          type="button"
          class="icon conflict"
          tabindex="-1"
          aria-hidden="true"
          aria-label={t('tabs-conflict-show')}
          title={t('tabs-conflict-show')}
          onclick={(e) => {
            e.stopPropagation();
            dismissed = dismissed.filter((id) => id !== tab.requestId);
          }}
        >
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2.5l6 11H2zM8 7v3M8 11.75v.01" /></svg>
        </button>
      {/if}
      <button
        type="button"
        class="icon close"
        class:dirty={tab.dirty}
        tabindex="-1"
        aria-hidden="true"
        aria-label={t(tab.dirty ? 'tabs-close-dirty' : 'tabs-close', { name })}
        title={t(tab.dirty ? 'tabs-close-dirty' : 'tabs-close', { name })}
        onclick={(e) => {
          e.stopPropagation();
          tabs.requestClose(tab.id);
        }}
      >
        <span class="dot" aria-hidden="true"></span>
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 4.5l7 7M11.5 4.5l-7 7" /></svg>
      </button>
    </div>
  {/each}
</div>

{#if conflict}
  {#key conflict.id}
    <ConflictDialog id={conflict.id} kind={conflict.kind} onclose={() => (dismissed = [...dismissed, conflict.id])} />
  {/key}
{/if}

<style>
  .tabbar {
    display: flex;
    min-block-size: calc(var(--size-control) + var(--space-4));
    overflow-x: auto;
    background: var(--color-surface);
    border-block-end: 1px solid var(--color-border);
    scrollbar-width: thin;
  }
  .tab {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-shrink: 0;
    max-inline-size: calc(var(--space-8) * 7);
    padding-inline: var(--space-5) var(--space-2);
    border-inline-end: 1px solid var(--color-border);
    color: var(--color-text-muted);
    transition:
      background-color var(--duration-fast) var(--ease-out),
      color var(--duration-fast) var(--ease-out);
  }
  .tab:hover {
    color: var(--color-text);
  }
  .tab.selected {
    background: var(--color-bg);
    color: var(--color-text);
  }
  /* The selected tab is underlined with the accent. */
  .tab.selected::after {
    content: '';
    position: absolute;
    inset-inline: 0;
    inset-block-end: 0;
    block-size: var(--space-1);
    background: var(--color-accent);
  }
  .tab.drop {
    box-shadow: inset var(--space-1) 0 0 var(--color-accent);
  }
  .tab.pinned {
    padding-inline-start: var(--space-4);
  }
  .preview .name {
    font-style: italic;
  }
  .label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    align-self: stretch;
    min-inline-size: 0;
  }
  .name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .pin {
    flex-shrink: 0;
    inline-size: calc(var(--space-6) - var(--space-1));
    block-size: calc(var(--space-6) - var(--space-1));
    fill: none;
    stroke: currentColor;
    stroke-width: 1.4;
    stroke-linejoin: round;
  }
  .icon.conflict {
    color: var(--color-danger);
  }
  .close {
    position: relative;
    inline-size: calc(var(--space-6) + var(--space-3));
    block-size: calc(var(--space-6) + var(--space-3));
  }
  /* The close button shows the unsaved dot until hovered or focused, like most editors. */
  .close svg {
    opacity: 0;
  }
  .tab:hover .close svg,
  .tab.selected .close:not(.dirty) svg,
  .close:hover svg,
  .close:focus-visible svg {
    opacity: 1;
  }
  .dot {
    position: absolute;
    inset: 0;
    margin: auto;
    inline-size: var(--space-4);
    block-size: var(--space-4);
    border-radius: var(--radius-round);
    background: currentColor;
    opacity: 0;
  }
  .close.dirty .dot {
    opacity: 1;
  }
  .tab:hover .close.dirty .dot,
  .close.dirty:focus-visible .dot {
    opacity: 0;
  }
</style>
