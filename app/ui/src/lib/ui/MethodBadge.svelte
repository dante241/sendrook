<script lang="ts">
  // HTTP method in its colour. DELETE and OPTIONS are shortened to fit the fixed badge width; the full
  // name stays in the tooltip.
  let { method, testid }: { method: string; testid?: string } = $props();

  const KNOWN: Record<string, [cls: string, text: string]> = {
    GET: ['m-get', 'GET'],
    POST: ['m-post', 'POST'],
    PUT: ['m-put', 'PUT'],
    PATCH: ['m-patch', 'PATCH'],
    DELETE: ['m-del', 'DEL'],
    HEAD: ['m-head', 'HEAD'],
    OPTIONS: ['m-options', 'OPT'],
  };

  const [cls, text] = $derived(KNOWN[method.toUpperCase()] ?? ['m-other', method]);
</script>

<span class={['meth', cls]} title={method} data-testid={testid}>{text}</span>
