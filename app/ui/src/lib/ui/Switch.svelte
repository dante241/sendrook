<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  interface Props extends Omit<HTMLInputAttributes, 'class' | 'type' | 'checked' | 'role'> {
    checked: boolean;
    /** Accessible name, already translated (the visible label sits in the row beside it). */
    label: string;
    testid?: string;
  }

  let { checked = $bindable(), label, testid, ...rest }: Props = $props();
</script>

<input {...rest} type="checkbox" class="switch" role="switch" bind:checked aria-label={label} data-testid={testid} />
