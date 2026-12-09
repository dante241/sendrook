<script lang="ts">
  // A settings row: label (and hint) on the left, the control on the right. `id` names the label so
  // the control can point at it with `aria-labelledby`.
  import type { Snippet } from 'svelte';

  interface Props {
    /** Label and hint, already translated. */
    label?: string;
    hint?: string;
    id?: string;
    testid?: string;
    children: Snippet;
  }

  let { label, hint, id, testid, children }: Props = $props();
</script>

<div class="frow" data-testid={testid}>
  <span class="l"><span {id}>{label}</span>{#if hint}<small>{hint}</small>{/if}</span>
  {@render children()}
</div>
