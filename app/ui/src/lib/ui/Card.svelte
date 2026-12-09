<script lang="ts">
  // A grouped card (`.box`) of settings rows or other content; extra attributes go on the card.
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';

  let { testid, children, ...rest }: { testid?: string; children: Snippet } & Omit<HTMLAttributes<HTMLDivElement>, 'children'> = $props();
</script>

<div class="box" data-testid={testid} {...rest}>
  {@render children()}
</div>
