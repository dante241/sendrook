<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Orientation } from '../../bindings';
  import { t } from '../../i18n';
  import { clampRatio, MAX_RATIO, MIN_RATIO } from '../../stores/layout';

  // Two panes and a draggable splitter. The first pane's share is a ratio, so resizing the
  // window keeps the proportion; `oncommit` receives the new ratio when a drag or key press ends.
  let {
    orientation,
    ratio,
    oncommit,
    first,
    second,
  }: { orientation: Orientation; ratio: number; oncommit: (ratio: number) => void; first: Snippet; second: Snippet } =
    $props();

  let pane: HTMLElement;
  let dragging = $state<number | null>(null);

  const side = $derived(orientation === 'Vertical');
  const share = $derived(dragging ?? clampRatio(ratio));

  function ratioAt(e: PointerEvent): number | null {
    const box = pane.getBoundingClientRect();
    const size = side ? box.width : box.height;
    if (!size) return null;
    return clampRatio((side ? e.clientX - box.left : e.clientY - box.top) / size);
  }

  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    dragging = share;
  }

  function move(e: PointerEvent) {
    if (dragging === null) return;
    dragging = ratioAt(e) ?? dragging;
  }

  function up(e: PointerEvent) {
    if (dragging === null) return;
    const next = ratioAt(e) ?? dragging;
    dragging = null;
    if (next !== ratio) oncommit(next);
  }

  function key(e: KeyboardEvent) {
    const step = e.shiftKey ? 0.1 : 0.02;
    const next: Record<string, number> = side
      ? { ArrowLeft: share - step, ArrowRight: share + step }
      : { ArrowUp: share - step, ArrowDown: share + step };
    next.Home = MIN_RATIO;
    next.End = MAX_RATIO;
    if (!(e.key in next)) return;
    e.preventDefault();
    oncommit(clampRatio(next[e.key]));
  }
</script>

<div class="split" class:beside={side} data-testid="split-pane" data-orientation={side ? 'vertical' : 'horizontal'} bind:this={pane}>
  <div class="pane" style:flex-basis="{share * 100}%">{@render first()}</div>
  <!-- A focusable separator is the WAI-ARIA window splitter: it takes pointer and arrow-key input. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="splitter"
    class:dragging={dragging !== null}
    data-testid="splitter"
    role="separator"
    tabindex="0"
    aria-orientation={side ? 'vertical' : 'horizontal'}
    aria-valuemin={MIN_RATIO * 100}
    aria-valuemax={MAX_RATIO * 100}
    aria-valuenow={Math.round(share * 100)}
    aria-label={t('app-splitter-label')}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={() => (dragging = null)}
    onkeydown={key}
  ></div>
  <div class="pane rest">{@render second()}</div>
</div>

<style>
  .split {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
    min-inline-size: 0;
  }
  .split.beside {
    flex-direction: row;
  }
  .pane {
    display: flex;
    flex-direction: column;
    flex-grow: 0;
    flex-shrink: 0;
    min-block-size: 0;
    min-inline-size: 0;
    /* Clip, not hidden: focus inside never scrolls the pane itself, only its scroller. */
    overflow: clip;
  }
  .pane.rest {
    flex: 1 1 0;
  }
  .splitter {
    position: relative;
    flex: 0 0 calc(var(--hairline) * 2);
    background: var(--sep);
    cursor: row-resize;
    touch-action: none;
  }
  .beside > .splitter {
    cursor: col-resize;
  }
  /* A wider invisible grab area around the 1px line. */
  .splitter::before {
    content: '';
    position: absolute;
    inset: calc(var(--s1) * -1) 0;
  }
  .beside > .splitter::before {
    inset: 0 calc(var(--s1) * -1);
  }
  .splitter:hover,
  .splitter.dragging,
  .splitter:focus-visible {
    background: var(--accent);
  }
  .splitter:focus-visible {
    outline-color: var(--focus);
  }
</style>
