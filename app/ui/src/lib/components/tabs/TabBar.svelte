<script lang="ts">
  import { onMount } from 'svelte';
  import { get } from 'svelte/store';
  import { t } from '../../i18n';
  import { shortcutFor } from '../../shortcuts';
  import { tabs } from '../../stores/tabs';
  import { findNode, workspace } from '../../stores/workspace';
  import ConflictDialog from './ConflictDialog.svelte';

  // Region entry: the open requests as tabs, their menu, drag-to-reorder and on-disk conflicts.

  let menu = $state<{ id: string; x: number; y: number } | null>(null);
  let dragged: string | null = null;
  let dropTarget = $state<string | null>(null);
  /** Conflicts the user put aside with Esc; the tab keeps its marker and can reopen the question. */
  let dismissed = $state<string[]>([]);

  /** First conflict of an open tab still waiting for an answer. */
  const conflict = $derived.by(() => {
    const open = new Set($tabs.items.map((tab) => tab.id));
    const entry = Object.entries($workspace.conflicts).find(([id]) => open.has(id) && !dismissed.includes(id));
    return entry ? { id: entry[0], kind: entry[1] } : null;
  });

  const menuTab = $derived(menu ? $tabs.items.find((tab) => tab.id === menu?.id) : undefined);

  function openMenu(e: MouseEvent, id: string) {
    e.preventDefault();
    menu = { id, x: e.clientX, y: e.clientY };
  }

  function pick(run: (id: string) => void) {
    if (menu) run(menu.id);
    menu = null;
  }

  function drop(target: string) {
    const from = dragged;
    dragged = null;
    dropTarget = null;
    if (!from || from === target) return;
    tabs.move(from, get(tabs).items.findIndex((tab) => tab.id === target));
  }

  onMount(() => {
    // Mod+9 is the last tab however many are open; this runs before the app's per-position handler.
    const onKey = (e: KeyboardEvent) => {
      if (menu && e.key === 'Escape') {
        e.preventDefault();
        e.stopImmediatePropagation();
        menu = null;
        return;
      }
      if (e.isComposing || shortcutFor(e) !== 'tab-9') return;
      if (document.querySelector('[aria-modal="true"], dialog[open]')) return;
      const last = get(tabs).items.at(-1);
      if (!last) return;
      tabs.activate(last.id);
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    const onPointer = (e: PointerEvent) => {
      if (menu && !(e.target as Element | null)?.closest('.menu')) menu = null;
    };
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('pointerdown', onPointer, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('pointerdown', onPointer, true);
    };
  });
</script>

<div class="tabbar" role="tablist" aria-label={t('tabs-label')}>
  {#each $tabs.items as tab (tab.id)}
    {@const name = findNode($workspace.tree, tab.id)?.name ?? tab.id}
    {@const conflicted = tab.id in $workspace.conflicts}
    <div
      role="tab"
      tabindex={tab.id === $tabs.active ? 0 : -1}
      class="tab"
      class:preview={tab.preview}
      class:drop={dropTarget === tab.id}
      data-testid="tab"
      data-id={tab.id}
      data-active={tab.id === $tabs.active || undefined}
      data-preview={tab.preview || undefined}
      data-pinned={tab.pinned || undefined}
      data-dirty={tab.dirty || undefined}
      data-conflict={conflicted || undefined}
      aria-selected={tab.id === $tabs.active}
      title={name}
      draggable="true"
      onclick={() => tabs.activate(tab.id)}
      ondblclick={() => tabs.openPinned(tab.id)}
      onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && tabs.activate(tab.id)}
      onauxclick={(e) => e.button === 1 && tabs.requestClose(tab.id)}
      oncontextmenu={(e) => openMenu(e, tab.id)}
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
      ondragend={() => {
        dragged = null;
        dropTarget = null;
      }}
    >
      {#if tab.pinned}
        <svg class="pin" viewBox="0 0 16 16" role="img" aria-label={t('tabs-pinned')}><path d="M6 2h4l-.5 4 2.5 2.5H4L6.5 6zM8 8.5V14" /></svg>
      {/if}
      <span class="name">{name}</span>
      {#if conflicted}
        <button
          type="button"
          class="icon conflict"
          aria-label={t('tabs-conflict-show')}
          title={t('tabs-conflict-show')}
          onclick={(e) => {
            e.stopPropagation();
            dismissed = dismissed.filter((id) => id !== tab.id);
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

{#if menu && menuTab}
  <div class="menu" role="menu" aria-label={t('tabs-menu-label')} style:inset-inline-start="{menu.x}px" style:inset-block-start="{menu.y}px">
    <button type="button" role="menuitem" data-testid="tab-pin" onclick={() => pick((id) => tabs.pin(id, !menuTab.pinned))}>
      {t(menuTab.pinned ? 'tabs-unpin' : 'tabs-pin')}
    </button>
    <hr />
    <button type="button" role="menuitem" data-testid="tab-close-others" onclick={() => pick(tabs.closeOthers)}>
      {t('tabs-close-others')}
    </button>
    <button type="button" role="menuitem" data-testid="tab-close-right" onclick={() => pick(tabs.closeRight)}>
      {t('tabs-close-right')}
    </button>
    <button type="button" role="menuitem" data-testid="tab-close-all" onclick={() => pick(() => tabs.closeAll())}>
      {t('tabs-close-all')}
    </button>
  </div>
{/if}

{#if conflict}
  {#key conflict.id}
    <ConflictDialog id={conflict.id} kind={conflict.kind} onclose={() => (dismissed = [...dismissed, conflict.id])} />
  {/key}
{/if}

<style>
  .tabbar {
    display: flex;
    min-block-size: 2.25rem;
    overflow-x: auto;
    background: var(--surface);
    border-block-end: 1px solid var(--border);
    scrollbar-width: thin;
  }
  .tab {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    flex-shrink: 0;
    max-inline-size: 14rem;
    padding-inline: 0.75rem 0.25rem;
    border-inline-end: 1px solid var(--border);
    color: var(--text-muted);
    cursor: default;
    user-select: none;
    transition: background-color 150ms var(--ease-out), color 150ms var(--ease-out);
  }
  .tab:hover {
    color: var(--text);
  }
  .tab[aria-selected='true'] {
    background: var(--bg);
    color: var(--text);
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  .tab.drop {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .tab[data-pinned] {
    padding-inline-start: 0.5rem;
  }
  .preview .name {
    font-style: italic;
  }
  .name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .pin {
    flex-shrink: 0;
    inline-size: 0.875rem;
    block-size: 0.875rem;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.4;
    stroke-linejoin: round;
  }
  .icon.conflict {
    color: var(--danger);
  }
  .close {
    position: relative;
    inline-size: 1.375rem;
    block-size: 1.375rem;
  }
  /* The close button shows the unsaved dot until hovered or focused, like most editors. */
  .close svg {
    opacity: 0;
  }
  .tab:hover .close svg,
  .tab[aria-selected='true'] .close:not(.dirty) svg,
  .close:hover svg,
  .close:focus-visible svg {
    opacity: 1;
  }
  .dot {
    position: absolute;
    inset: 0;
    margin: auto;
    inline-size: 0.5rem;
    block-size: 0.5rem;
    border-radius: 50%;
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
    padding: 0.3125rem 0.625rem;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    text-align: start;
  }
  .menu button:hover,
  .menu button:focus-visible {
    background: var(--surface-2);
  }
  hr {
    margin: 0.25rem 0;
    border: 0;
    border-block-start: 1px solid var(--border);
  }
</style>
