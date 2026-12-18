<script lang="ts">
  // The MCP server's question before it sends a request: which app asks, in which workspace, which request
  // (its method, environment and whether it has unsaved changes) and the masked request as it would go out.
  // Deny starts focused and is what Esc answers; Allow sends. This window's own assistant is named in the
  // app's language; another app keeps the name it gave.
  import { t } from '../../i18n';
  import { answerMcpAsk, type McpAsk } from '../../stores/mcp-server';
  import Alert from '../../ui/Alert.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import Tag from '../../ui/Tag.svelte';

  let { ask }: { ask: McpAsk } = $props();
</script>

<Alert
  titleKey="assistant-mcp-ask-title"
  title={t('assistant-mcp-ask-title', { client: ask.in_app ? t('assistant-agent-client') : ask.client })}
  testid="mcp-ask-alert"
  wide
  onclose={() => void answerMcpAsk(false)}
  actions={[
    { labelKey: 'assistant-mcp-ask-allow', variant: 'default', testid: 'mcp-ask-allow', run: () => void answerMcpAsk(true) },
    { labelKey: 'assistant-mcp-ask-deny', variant: 'normal', testid: 'mcp-ask-deny', cancel: true, run: () => void answerMcpAsk(false) },
  ]}
>
  <div class="body">
    <span class="req">
      {#if ask.method || ask.kind !== 'http'}<MethodBadge method={ask.method ?? ''} kind={ask.kind} />{/if}
      <b class="name" title={ask.request_name}>{ask.request_name}</b>
      {#if ask.unsaved}<Tag tone="warn" testid="mcp-ask-unsaved">{t('assistant-mcp-ask-unsaved')}</Tag>{/if}
    </span>
    <span class="meta">{t('assistant-mcp-ask-workspace', { workspace: ask.workspace })}</span>
    {#if ask.environment}<span class="meta">{t('assistant-mcp-ask-environment', { environment: ask.environment })}</span>{/if}
    <pre class="code snippet" data-testid="mcp-ask-snippet" data-selectable>{ask.snippet}</pre>
  </div>
</Alert>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
    inline-size: 100%;
    min-inline-size: 0;
    font-size: var(--fs-small);
  }
  .req {
    display: flex;
    align-items: center;
    gap: var(--s2);
    min-inline-size: 0;
  }
  .name {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    overflow-wrap: anywhere;
  }
  .snippet {
    margin: var(--s1) 0 0;
    padding: var(--s2);
    max-block-size: calc(var(--s1) * 40);
    overflow: auto;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    text-align: start;
  }
</style>
