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
    onrange,
  }: {
    total: number;
    row: Snippet<[number]>;
    wrap?: boolean;
    numbers?: boolean;
    /** Rows `start..end` are about to be shown (load them). */
    onrange?: (start: number, end: number) => void;
  } = $props();

  /** Row height in px; must equal `--size-row-line` in tokens.css, which sizes each rendered line. */
  const ROW = 20;
  const OVERSCAN = 20;
  /** Viewport height assumed until measured (and in layout-less test DOMs). */
  const UNMEASURED = 800;
  /** Tallest scroll track; browsers clamp taller elements around 16–33 million px. */
  const MAX_TRACK = 8_000_000;

  let viewport: HTMLElement;
  let scrollTop = $state(0);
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
  const gutter = $derived(`${String(total).length}ch`);

  $effect(() => onrange?.(start, end));

  /** Scrolls so that row `index` is in view, a third from the top. */
  export function scrollTo(index: number) {
    const target = Math.max(0, index * ROW - view / 3);
    viewport.scrollTop = maxVirtual > 0 ? (Math.min(target, maxVirtual) / maxVirtual) * maxScroll : 0;
    scrollTop = viewport.scrollTop;
  }
</script>

<div class="viewport" class:wrap bind:this={viewport} bind:clientHeight={height} onscroll={() => (scrollTop = viewport.scrollTop)}>
  <div class="track" style:padding-block-start="{padTop}px" style:padding-block-end="{padBottom}px" style:--gutter={gutter}>
    {#each rows as i (i)}
      <div class="line" data-testid="virtual-row">
        {#if numbers}<span class="num">{i + 1}</span>{/if}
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
    font-size: var(--font-size-chrome);
  }
  .track {
    min-inline-size: max-content;
  }
  .wrap .track {
    min-inline-size: 0;
  }
  .line {
    display: flex;
    min-block-size: var(--size-row-line);
    line-height: var(--size-row-line);
    white-space: pre;
  }
  .wrap .line {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .num {
    position: sticky;
    inset-inline-start: 0;
    flex-shrink: 0;
    min-inline-size: var(--gutter);
    padding-inline: var(--space-5) var(--space-4);
    background: var(--color-bg);
    color: var(--color-text-muted);
    text-align: end;
    user-select: none;
    -webkit-user-select: none;
    font-variant-numeric: tabular-nums;
    opacity: 0.7;
  }
  .text {
    flex: 1;
    min-inline-size: 0;
    padding-inline-end: var(--space-6);
  }
</style>
