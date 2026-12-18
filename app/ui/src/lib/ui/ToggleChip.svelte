<script lang="ts">
  // A lone pressable chip (a filter pill such as a Socket.IO listener): pressed shows the selected tint and its ring.
  import type { Snippet } from 'svelte';

  let {
    pressed,
    disabled = false,
    onclick,
    testid,
    title,
    children,
  }: {
    pressed: boolean;
    /** Not pressable now (the state it shows cannot change yet). */
    disabled?: boolean;
    onclick: () => void;
    testid?: string;
    /** The whole label, shown when the chip ends in `…`. */
    title?: string;
    children: Snippet;
  } = $props();
</script>

<button type="button" class="chip" data-testid={testid} aria-pressed={pressed} {title} {disabled} {onclick}>{@render children()}</button>

<style>
  .chip {
    flex: 0 1 auto;
    min-inline-size: 0;
    max-inline-size: calc(var(--s5) * 8);
    padding: 0 calc(var(--s1) * 1.25);
    border: 0;
    border-radius: var(--r-xs);
    overflow: hidden;
    background: var(--badge-bg);
    color: var(--badge-fg);
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--mono);
    font-size: var(--fs-small);
    line-height: var(--lh-tag);
    cursor: default;
  }
  /* Pressed: the selected tint with its --sel-mark ring, so the filter reads without the faint tint. */
  .chip[aria-pressed='true'] {
    background: var(--sel-bg);
    color: var(--sel-fg);
    box-shadow: var(--sh-sel-mark);
  }
  /* Disabled drops its fill and shows a not-allowed cursor; the text colour and the pressed ring stay, so it still reads. */
  .chip:disabled {
    background: none;
    cursor: not-allowed;
  }
</style>
