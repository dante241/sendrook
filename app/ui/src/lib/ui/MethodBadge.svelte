<script lang="ts">
  // HTTP method in its colour, labelled by the one badge rule of `methodLook` (DEL, OPT); the full name
  // stays in the tooltip. A request of another `kind` (GraphQL, WebSocket, SSE) reads its kind instead,
  // with the kind's full name in the tooltip.
  // `inline`: sized like the text around it, as in a request line, where the verb is spelled out.
  // `fit`: as wide as its text (a short source label rather than a method).
  import type { RequestKind } from '../bindings';
  import { t } from '../i18n';
  import { kindLook } from './method';

  let {
    method,
    kind = 'http',
    testid,
    inline = false,
    fit = false,
  }: { method: string; kind?: RequestKind; testid?: string; inline?: boolean; fit?: boolean } = $props();

  const look = $derived(kindLook(kind, method));
</script>

<span class={['meth', look.cls, inline && 'inline', fit && 'fit']} title={kind === 'http' ? method : t(`request-kind-${kind}`)} data-testid={testid}
  >{inline && kind === 'http' ? method : look.short}</span
>
