<script lang="ts">
  import type { ResponseView_Serialize } from '../../bindings';

  // Region entry: sent request, redirects, TLS and timing of `view`. Placeholder until built.
  let { view }: { view: ResponseView_Serialize } = $props();
</script>

<div class="sent" data-status={view.status}></div>
