<script lang="ts">
  // The request pane of a WebSocket or Server-Sent Events request: connection, message log and composer.
  import { t } from '../../i18n';
  import type { ProtocolEditorProps } from './index';

  let { id }: ProtocolEditorProps = $props();
</script>

<section class="realtime" data-testid="realtime-editor" data-request-id={id} aria-label={t('request-kind-websocket')}></section>
