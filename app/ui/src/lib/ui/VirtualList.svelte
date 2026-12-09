<script lang="ts" generics="T">
  import type { Snippet } from 'svelte';

  // Fixed-height rows; only the visible window (plus a margin) is in the DOM, and so is row `keep`
  // (the keyboard focus), so scrolling never drops the focused element.
  let {
    items,
    rowHeight,
    row,
    keep = -1,
  }: { items: T[]; rowHeight: number; row: Snippet<[T, number]>; keep?: number } = $props();

  const OVERSCAN = 8;
  /** Viewport height assumed until the list is measured (and in layout-less test DOMs). */
  const UNMEASURED = 800;

  let viewport: HTMLElement;
  let scrollTop = $state(0);
  let height = $state(0);

  const start = $derived(Math.max(0, Math.floor(scrollTop / rowHeight) - OVERSCAN));
  const end = $derived(Math.min(items.length, Math.ceil((scrollTop + (height || UNMEASURED)) / rowHeight) + OVERSCAN));
  /** Indices in the DOM: the window, plus `keep` when it lies outside. */
  const shown = $derived.by(() => {
    const out = Array.from({ length: end - start }, (_, i) => start + i);
    if (keep >= 0 && keep < items.length && (keep < start || keep >= end)) out.push(keep);
    return out;
  });

  /** Scrolls so that row `index` is visible. */
  export function scrollToIndex(index: number) {
    const top = index * rowHeight;
    const view = height || UNMEASURED;
    if (top < viewport.scrollTop) viewport.scrollTop = top;
    else if (top + rowHeight > viewport.scrollTop + view) viewport.scrollTop = top + rowHeight - view;
    scrollTop = viewport.scrollTop;
  }
</script>

<div
  class="viewport"
  bind:this={viewport}
  bind:clientHeight={height}
  onscroll={() => (scrollTop = viewport.scrollTop)}
>
  <div class="track" style:block-size="{items.length * rowHeight}px">
    {#each shown as index (index)}
      <div class="slot" style:inset-block-start="{index * rowHeight}px" style:block-size="{rowHeight}px">
        {@render row(items[index], index)}
      </div>
    {/each}
  </div>
</div>

<style>
  .viewport {
    block-size: 100%;
    overflow: auto;
    contain: strict;
  }
  .track {
    position: relative;
  }
  .slot {
    position: absolute;
    inset-inline: 0;
  }
</style>
