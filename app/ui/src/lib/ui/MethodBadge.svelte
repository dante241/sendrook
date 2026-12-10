<script lang="ts">
  // HTTP method in its colour. DELETE and OPTIONS are shortened to fit the fixed badge width; the full
  // name stays in the tooltip.
  // `inline`: sized like the text around it, as in a request line.
  // `fit`: as wide as its text (a short source label rather than a method).
  let { method, testid, inline = false, fit = false }: { method: string; testid?: string; inline?: boolean; fit?: boolean } = $props();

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

<span class={['meth', cls, inline && 'inline', fit && 'fit']} title={method} data-testid={testid}>{text}</span>
