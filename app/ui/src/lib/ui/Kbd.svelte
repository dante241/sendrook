<script lang="ts">
  import type { Snippet } from 'svelte';

  /** `large`: the bigger key of a call to action (the onboarding panel's send keys). */
  let { large = false, children }: { large?: boolean; children: Snippet } = $props();
</script>

<kbd class={['kbd', large && 'lg']}>{@render children()}</kbd>
