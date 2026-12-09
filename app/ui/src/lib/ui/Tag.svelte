<script lang="ts">
  import type { Snippet } from 'svelte';

  let { tone, testid, children }: { tone?: 'accent' | 'ok' | 'warn' | 'err'; testid?: string; children: Snippet } = $props();
</script>

<span class={['tag', tone]} data-testid={testid}>{@render children()}</span>
