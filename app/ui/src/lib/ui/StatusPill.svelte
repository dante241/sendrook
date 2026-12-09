<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    tone,
    pill = false,
    testid,
    children,
  }: {
    tone: 'ok' | 'warn' | 'err';
    /** Filled capsule form (response status). */
    pill?: boolean;
    testid?: string;
    children: Snippet;
  } = $props();
</script>

<span class={['st', tone, pill && 'pill']} data-testid={testid}>{@render children()}</span>
