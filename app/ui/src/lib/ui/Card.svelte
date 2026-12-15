<script lang="ts">
  // A grouped card (`.box`) of settings rows or other content; extra attributes go on the card. On a
  // sheet, `surface="window"` draws it in the window colour so it reads as a white card. `attention`
  // makes it stand out (an accent edge in a focus ring) for something waiting on the user.
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';

  let {
    testid,
    surface = 'card',
    attention = false,
    children,
    ...rest
  }: { testid?: string; surface?: 'card' | 'window'; attention?: boolean; children: Snippet } & Omit<
    HTMLAttributes<HTMLDivElement>,
    'children'
  > = $props();
</script>

<div class={['box', surface === 'window' && 'win']} data-testid={testid} data-attention={attention ? 'true' : undefined} {...rest}>
  {@render children()}
</div>

<style>
  .box[data-attention='true'] {
    box-shadow:
      inset 0 0 0 var(--s05) var(--accent),
      0 0 0 var(--ring) var(--focus);
  }
</style>
