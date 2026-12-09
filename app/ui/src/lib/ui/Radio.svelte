<script lang="ts" generics="T extends string">
  import type { Snippet } from 'svelte';
  import type { HTMLInputAttributes } from 'svelte/elements';

  interface Props extends Omit<HTMLInputAttributes, 'class' | 'type' | 'value' | 'children'> {
    /** The value chosen in the radio group this button belongs to. */
    group: T;
    value: T;
    /** Accessible name when there is no visible label. */
    label?: string;
    testid?: string;
    /** Visible label beside the button. */
    children?: Snippet;
  }

  let { group = $bindable(), value, label, testid, children, ...rest }: Props = $props();
</script>

{#snippet button()}
  <input {...rest} type="radio" bind:group {value} aria-label={label} data-testid={testid} />
{/snippet}

{#if children}
  <label class="check">{@render button()}{@render children()}</label>
{:else}
  {@render button()}
{/if}
