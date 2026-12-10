<script lang="ts">
  // A grouped card (`.box`) of settings rows or other content; extra attributes go on the card. On a
  // sheet, `surface="window"` draws it in the window colour so it reads as a white card.
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';

  let {
    testid,
    surface = 'card',
    children,
    ...rest
  }: { testid?: string; surface?: 'card' | 'window'; children: Snippet } & Omit<HTMLAttributes<HTMLDivElement>, 'children'> = $props();
</script>

<div class={['box', surface === 'window' && 'win']} data-testid={testid} {...rest}>
  {@render children()}
</div>
