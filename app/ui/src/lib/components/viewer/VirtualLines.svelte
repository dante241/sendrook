<script lang="ts">
  import type { Snippet } from 'svelte';

  // Windowed lines: only rows near the viewport are in the DOM, laid out in normal flow between two
  // spacers so wrapped (taller) lines still stack correctly. Very long bodies scale the scroll track
  // to stay under the browsers' element-height ceiling.
  let {
    total,
    row,
    wrap = false,
    numbers = true,
    hscroll = false,
    scrollTop = $bindable(0),
    onrange,
  }: {
    total: number;
    row: Snippet<[number]>;
    wrap?: boolean;
    numbers?: boolean;
    /** Marks the viewport as a sideways scroller of its own (side-by-side columns). */
    hscroll?: boolean;
    /** Vertical scroll offset; bind two lists to the same value to scroll them together. */
    scrollTop?: number;
    /** Rows `start..end` are about to be shown (load them). */
    onrange?: (start: number, end: number) => void;
  } = $props();

  /** Row height in px; must equal `--row-line` in tokens.css, which sizes each rendered line. */
  const ROW = 19;
  const OVERSCAN = 20;
  /** Viewport height assumed until measured (and in layout-less test DOMs). */
  const UNMEASURED = 800;
  /** Tallest scroll track; browsers clamp taller elements around 16–33 million px. */
  const MAX_TRACK = 8_000_000;

  let viewport: HTMLElement;
  let height = $state(0);

  const view = $derived(height || UNMEASURED);
  const fullHeight = $derived(total * ROW);
  const track = $derived(Math.min(fullHeight, MAX_TRACK));
  const maxScroll = $derived(Math.max(0, track - view));
  const maxVirtual = $derived(Math.max(0, fullHeight - view));
  /** Unscaled offset of the viewport top. */
  const offset = $derived(maxScroll > 0 ? (Math.min(scrollTop, maxScroll) / maxScroll) * maxVirtual : 0);
  const first = $derived(Math.min(total, Math.floor(offset / ROW)));
  const start = $derived(Math.max(0, first - OVERSCAN));
  const end = $derived(Math.min(total, Math.ceil((offset + view) / ROW) + OVERSCAN));
  const padTop = $derived(Math.max(0, Math.min(scrollTop, maxScroll) - (offset - first * ROW) - (first - start) * ROW));
  const padBottom = $derived(Math.max(0, track - padTop - (end - start) * ROW));
  const rows = $derived(Array.from({ length: end - start }, (_, i) => start + i));
  /** Wide enough for the longest line number plus the gutter's end padding. */
  const gutter = $derived(`calc(${String(total).length}ch + var(--s1) * 3.5)`);

  $effect(() => onrange?.(start, end));
  // An offset set from outside (a bound partner list) moves this viewport too.
  $effect(() => {
    if (viewport && viewport.scrollTop !== scrollTop) viewport.scrollTop = scrollTop;
  });

  /** Scrolls so that row `index` is in view, a third from the top. */
  export function scrollTo(index: number) {
    const target = Math.max(0, index * ROW - view / 3);
    viewport.scrollTop = maxVirtual > 0 ? (Math.min(target, maxVirtual) / maxVirtual) * maxScroll : 0;
    scrollTop = viewport.scrollTop;
  }
</script>

<div
  class="viewport code"
  class:wrap
  data-hscroll={hscroll || undefined}
  bind:this={viewport}
  bind:clientHeight={height}
  onscroll={() => (scrollTop = viewport.scrollTop)}
>
  <div class="track" style:padding-block-start="{padTop}px" style:padding-block-end="{padBottom}px">
    {#each rows as i (i)}
      <div class="cl" data-testid="virtual-row">
        {#if numbers}<span class="no" style:min-inline-size={gutter}>{i + 1}</span>{/if}
        <span class="text">{@render row(i)}</span>
      </div>
    {/each}
  </div>
</div>

<style>
  .viewport {
    block-size: 100%;
    overflow: auto;
    font-family: var(--editor-font);
  }
  .track {
    min-inline-size: max-content;
  }
  .wrap .track {
    min-inline-size: 0;
  }
  .cl {
    min-block-size: var(--row-line);
  }
  .wrap .cl {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  /* The numbers stay in view while the lines scroll sideways. */
  .no {
    position: sticky;
    inset-inline-start: 0;
    background: var(--bg);
    font-variant-numeric: tabular-nums;
  }
  .text {
    flex: 1;
    min-inline-size: 0;
    padding-inline-end: var(--s4);
  }
</style>
