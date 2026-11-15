<script lang="ts">
  // Region entry: inherited request settings of `id`. Placeholder until the settings tab is built.
  let { id }: { id: string } = $props();
</script>

<div class="request-settings" data-id={id}></div>
