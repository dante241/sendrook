<script lang="ts">
  // The request pane of an MCP request.
  import { t } from '../../i18n';
  import type { ProtocolEditorProps } from './index';

  let { id, response }: ProtocolEditorProps = $props();
</script>

<section class="mcp" data-testid="mcp-editor" data-request-id={id} aria-label={t('request-kind-mcp')}>
  {@render response?.()}
</section>

<style>
  .mcp {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
</style>
