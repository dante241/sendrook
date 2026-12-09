<script lang="ts">
  // A sheet: drops from under the toolbar over a dimmed window, title in the head, the content in the
  // body, actions (the default one last) in the foot. Modal while open (see `modal.ts`).
  import { onMount, type Snippet } from 'svelte';
  import { t } from '../i18n';
  import { holdModal } from './modal';

  interface Props {
    /** Title already translated; `titleKey` translates one instead. */
    title?: string;
    titleKey?: string;
    width?: 'sm' | 'md' | 'lg';
    onclose: () => void;
    testid?: string;
    children: Snippet;
    footer?: Snippet;
  }

  let { title, titleKey, width = 'md', onclose, testid, children, footer }: Props = $props();

  const uid = $props.id();
  let layer: HTMLElement;
  let box: HTMLElement;

  onMount(() => holdModal(layer, box, () => onclose()));
</script>

<div class="dim-win" bind:this={layer}>
  <div
    class={['sheet', width]}
    role="dialog"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    data-testid={testid}
    tabindex="-1"
    bind:this={box}
  >
    <header class="sheet-head"><h2 id="{uid}-title">{titleKey ? t(titleKey) : title}</h2></header>
    <div class="sheet-body">{@render children()}</div>
    {#if footer}<footer class="sheet-foot">{@render footer()}</footer>{/if}
  </div>
</div>

<style>
  /* Covers the window whatever the sheet is mounted in. */
  .dim-win {
    position: fixed;
    z-index: var(--z-sheet);
  }
  .sheet {
    top: var(--h-pane);
    max-height: calc(100% - var(--h-pane) - var(--s8));
  }
  .sheet.sm {
    width: calc(var(--s1) * 115);
  }
  .sheet.md {
    width: calc(var(--s1) * 160);
  }
  .sheet.lg {
    width: calc(var(--s1) * 220);
  }
  h2 {
    margin: 0;
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  .sheet-body {
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
</style>
