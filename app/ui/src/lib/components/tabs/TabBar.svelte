<script lang="ts">
  import { tabs } from '../../stores/tabs';
  import { findNode, workspace } from '../../stores/workspace';

  // Region entry: the tab bar. Minimal tabs until the full tab bar is built.
</script>

<div class="tabbar" role="tablist">
  {#each $tabs.items as tab (tab.id)}
    {@const name = findNode($workspace.tree, tab.id)?.name ?? tab.id}
    <button
      type="button"
      role="tab"
      class="tab"
      class:preview={tab.preview}
      data-testid="tab"
      data-id={tab.id}
      data-active={tab.id === $tabs.active || undefined}
      data-preview={tab.preview || undefined}
      data-pinned={tab.pinned || undefined}
      data-dirty={tab.dirty || undefined}
      aria-selected={tab.id === $tabs.active}
      title={name}
      onclick={() => tabs.activate(tab.id)}
      ondblclick={() => tabs.openPinned(tab.id)}
    >
      {name}
    </button>
  {/each}
</div>

<style>
  .tabbar {
    display: flex;
    min-block-size: 2.25rem;
    overflow-x: auto;
    background: var(--surface);
    border-block-end: 1px solid var(--border);
  }
  .tab {
    max-inline-size: 14rem;
    padding: 0 0.875rem;
    border: 0;
    border-inline-end: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tab[aria-selected='true'] {
    background: var(--bg);
    color: var(--text);
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  .preview {
    font-style: italic;
  }
</style>
