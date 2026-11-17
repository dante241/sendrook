<script lang="ts" generics="T extends string">
  // The one mode switch of the app (Pretty/Raw/Hex, Edit/Preview, Table/Bulk): a group of toggle
  // buttons, exactly one pressed. Each option may carry its own test id. One Tab stop (the pressed
  // option); arrows pick the previous / next option with wrap, Home / End the first / last, and focus follows.
  import { tick } from 'svelte';

  let {
    options,
    value,
    label,
    onchange,
  }: {
    options: readonly { value: T; label: string; testid?: string }[];
    value: T;
    /** Accessible name of the group. */
    label: string;
    onchange: (value: T) => void;
  } = $props();

  let group: HTMLDivElement;

  const STEP: Record<string, number> = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 };

  async function onkeydown(e: KeyboardEvent, at: number) {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const n = options.length;
    const to =
      e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : e.key in STEP ? (at + STEP[e.key] + n) % n : null;
    if (to === null) return;
    e.preventDefault();
    if (options[to].value !== value) onchange(options[to].value);
    await tick();
    group.querySelectorAll('button')[to]?.focus();
  }
</script>

<div class="segmented" role="group" aria-label={label} bind:this={group}>
  {#each options as o, i (o.value)}
    <button
      type="button"
      data-testid={o.testid}
      aria-pressed={o.value === value}
      tabindex={o.value === value || (i === 0 && !options.some((x) => x.value === value)) ? 0 : -1}
      onclick={() => onchange(o.value)}
      onkeydown={(e) => onkeydown(e, i)}
    >
      {o.label}
    </button>
  {/each}
</div>

<style>
  .segmented {
    display: inline-flex;
    flex: none;
    gap: var(--space-1);
    padding: var(--space-1);
    border-radius: var(--radius-md);
    background: var(--color-surface-2);
  }
  .segmented button {
    padding: var(--space-1) var(--space-4);
    border-color: transparent;
    background: transparent;
    color: var(--color-text-muted);
    font-size: var(--font-size-chrome);
  }
  .segmented button:hover {
    background: transparent;
    color: var(--color-text);
  }
  .segmented button[aria-pressed='true'] {
    background: var(--color-bg);
    color: var(--color-text);
    box-shadow: 0 0 0 var(--border-width) var(--color-border);
  }
</style>
