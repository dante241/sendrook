<script lang="ts">
  // Count after a tab label: the bare number, muted; nothing for zero.
  let { count, testid }: { count: number; testid?: string } = $props();
</script>

{#if count > 0}<span class="n" data-testid={testid}>{count}</span>{/if}
