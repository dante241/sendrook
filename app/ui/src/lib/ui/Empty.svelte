<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';

  // The empty / waiting / failed message of a pane (`side` for the sidebar's narrower form): centred,
  // muted (danger for errors), with an optional action below. Extra attributes (test id, aria-busy,
  // data-*) go on the container.
  let {
    tone = 'normal',
    side = false,
    children,
    action,
    ...rest
  }: {
    tone?: 'normal' | 'error';
    side?: boolean;
    children: Snippet;
    /** Button or link that resolves the state (e.g. "Create request"). */
    action?: Snippet;
  } & Omit<HTMLAttributes<HTMLDivElement>, 'children'> = $props();
</script>

<div class={[side ? 'side-empty' : 'empty', tone === 'error' && 'error']} {...rest}>
  {@render children()}{#if action}{@render action()}{/if}
</div>

<style>
  .error {
    color: var(--err);
  }
</style>
