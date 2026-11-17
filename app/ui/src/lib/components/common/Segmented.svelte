<script lang="ts" generics="T extends string">
  // The one mode switch of the app (Pretty/Raw/Hex, Edit/Preview, Table/Bulk): a group of toggle
  // buttons, exactly one pressed. Each option may carry its own test id.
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
</script>

<div class="segmented" role="group" aria-label={label}>
  {#each options as o (o.value)}
    <button type="button" data-testid={o.testid} aria-pressed={o.value === value} onclick={() => onchange(o.value)}>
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
