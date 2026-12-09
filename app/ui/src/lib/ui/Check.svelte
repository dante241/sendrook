<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLInputAttributes } from 'svelte/elements';

  interface Props extends Omit<HTMLInputAttributes, 'class' | 'type' | 'checked' | 'children'> {
    checked: boolean;
    /** Some but not all of what it stands for is on (drawn as a dash). */
    mixed?: boolean;
    /** Accessible name when there is no visible label. */
    label?: string;
    testid?: string;
    /** Visible label beside the box. */
    children?: Snippet;
  }

  let { checked = $bindable(), mixed = false, label, testid, children, ...rest }: Props = $props();
</script>

{#snippet box()}
  <input
    {...rest}
    type="checkbox"
    class="check"
    bind:checked
    indeterminate={mixed}
    aria-label={label}
    data-testid={testid}
  />
{/snippet}

{#if children}
  <label class="check">{@render box()}{@render children()}</label>
{:else}
  {@render box()}
{/if}
