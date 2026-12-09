<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';

  // The one empty / waiting / failed message of the app: centred, muted (danger for errors), with an
  // optional action below. Extra attributes (test id, aria-busy, role, data-*) go on the container element.
  let {
    message,
    tone = 'muted',
    action,
    ...rest
  }: {
    message: string;
    tone?: 'muted' | 'error';
    /** Button or link that resolves the state (e.g. "Create request"). */
    action?: Snippet;
  } & HTMLAttributes<HTMLDivElement> = $props();
</script>

<div class="empty-state" class:error={tone === 'error'} {...rest}>
  <p>{message}</p>{#if action}{@render action()}{/if}
</div>

<style>
  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--s2);
    margin: var(--s8) auto;
    padding-inline: var(--s3);
    max-inline-size: calc(var(--s8) * 12);
    text-align: center;
    color: var(--fg-2);
  }
  .empty-state p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .error {
    color: var(--err);
  }
</style>
