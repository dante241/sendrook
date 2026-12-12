<script lang="ts">
  // HTTP method in its colour, labelled by the one badge rule of `methodLook` (DEL, OPT); the full name
  // stays in the tooltip.
  // `inline`: sized like the text around it, as in a request line, where the verb is spelled out.
  // `fit`: as wide as its text (a short source label rather than a method).
  import { methodLook } from './method';

  let { method, testid, inline = false, fit = false }: { method: string; testid?: string; inline?: boolean; fit?: boolean } = $props();

  const look = $derived(methodLook(method));
</script>

<span class={['meth', look.cls, inline && 'inline', fit && 'fit']} title={method} data-testid={testid}>{inline ? method : look.short}</span>
