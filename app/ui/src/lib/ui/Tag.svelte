<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    tone,
    filled = false,
    testid,
    children,
  }: {
    tone?: 'accent' | 'ok' | 'warn' | 'err';
    /** Solid accent (the one marked among several tags). */
    filled?: boolean;
    testid?: string;
    children: Snippet;
  } = $props();
</script>

<span class={['tag', tone, filled && 'fill']} data-testid={testid}>{@render children()}</span>
