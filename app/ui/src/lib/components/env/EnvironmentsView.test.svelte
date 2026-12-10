<script lang="ts">
  // The parts of the environments view as the window lays them out (scopes in the sidebar, the
  // toolbar controls, the content area), mounted together for component tests.
  import EnvActions from './EnvActions.svelte';
  import EnvList from './EnvList.svelte';
  import ManageEnvironments from './ManageEnvironments.svelte';

  let { onclose }: { onclose: () => void } = $props();
</script>

<div data-testid="environments-window">
  <EnvList />
  <EnvActions />
  <ManageEnvironments {onclose} />
</div>
