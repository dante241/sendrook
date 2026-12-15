<script lang="ts" generics="T">
  import { untrack, type Snippet } from 'svelte';

  // Rows of a fixed height, or of a height per item (e.g. group headers shorter than rows); only the
  // visible window (plus a margin) is in the DOM, and so is row `keep` (the keyboard focus), so
  // scrolling never drops the focused element. `onscroll` hears after every scroll and every re-measure
  // whether the viewport reaches the end of the track (a log following its tail).
  let {
    items,
    rowHeight,
    row,
    keep = -1,
    onscroll,
    edge = false,
  }: {
    items: T[];
    rowHeight: number | ((item: T, index: number) => number);
    row: Snippet<[T, number]>;
    keep?: number;
    onscroll?: (atEnd: boolean) => void;
    /** A side list: the list's end padding (the standard side-list inset) lives inside the scroller,
     *  so its scroll bar sits on the panel's edge outside it; the owner pads only the start. */
    edge?: boolean;
  } = $props();

  const OVERSCAN = 8;
  /** Viewport height assumed until the list is measured (and in layout-less test DOMs). */
  const UNMEASURED = 800;

  let viewport: HTMLElement;
  let scrollTop = $state(0);
  let height = $state(0);

  /** `offsets[i]` = top of row `i`; `offsets[items.length]` = height of the track. */
  const offsets = $derived.by(() => {
    // Props are read once: each read inside the loop is a reactive lookup.
    const list = items;
    const h = rowHeight;
    const out = new Float64Array(list.length + 1);
    for (let i = 0; i < list.length; i++) {
      out[i + 1] = out[i] + (typeof h === 'number' ? h : h(list[i], i));
    }
    return out;
  });

  /** First `k` in `0..=items.length` with `pred(offsets[k])`, for a predicate monotone in the offset. */
  function first(pred: (offset: number) => boolean): number {
    let lo = 0;
    let hi = items.length + 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (pred(offsets[mid])) hi = mid;
      else lo = mid + 1;
    }
    return lo;
  }

  /** Rows ending at or above the scroll position are skipped, less the overscan. */
  const start = $derived(Math.max(0, first((o) => o > scrollTop) - 1 - OVERSCAN));
  /** Rows starting above the viewport's bottom edge are shown, plus the overscan. */
  const end = $derived.by(() => {
    const bottom = scrollTop + (height || UNMEASURED);
    return Math.min(items.length, first((o) => o >= bottom) + OVERSCAN);
  });
  /** Indices in the DOM: the window, plus `keep` when it lies outside. */
  const shown = $derived.by(() => {
    const out = Array.from({ length: end - start }, (_, i) => start + i);
    if (keep >= 0 && keep < items.length && (keep < start || keep >= end)) out.push(keep);
    return out;
  });

  /** Whether a viewport of height `view` at the current scroll position reaches the end of the track. */
  const atEnd = (view: number) => viewport.scrollTop + view >= offsets[items.length] - 1;

  function scrolled() {
    scrollTop = viewport.scrollTop;
    onscroll?.(atEnd(height || UNMEASURED));
  }

  // Re-measure: a list that was at its end stays there, then the owner hears where it is.
  let measured = UNMEASURED;
  $effect(() => {
    const view = height || UNMEASURED;
    if (view === measured) return;
    untrack(() => {
      if (atEnd(measured)) viewport.scrollTop = Math.max(0, offsets[items.length] - view);
      measured = view;
      scrolled();
    });
  });

  /** Scrolls so that row `index` is visible. */
  export function scrollToIndex(index: number) {
    const top = offsets[index];
    const bottom = offsets[index + 1];
    const view = height || UNMEASURED;
    if (top < viewport.scrollTop) viewport.scrollTop = top;
    else if (bottom > viewport.scrollTop + view) viewport.scrollTop = bottom - view;
    scrollTop = viewport.scrollTop;
  }
</script>

<div
  class={['viewport', edge && 'edge edge-scroll']}
  bind:this={viewport}
  bind:clientHeight={height}
  onscroll={scrolled}
>
  <div class="track" style:block-size="{offsets[items.length]}px">
    {#each shown as index (index)}
      <div class="slot" style:inset-block-start="{offsets[index]}px" style:block-size="{offsets[index + 1] - offsets[index]}px">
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
  .edge {
    padding-inline-end: calc(var(--s1) * 2.5);
  }
  .slot {
    position: absolute;
    inset-inline: 0;
  }
</style>
