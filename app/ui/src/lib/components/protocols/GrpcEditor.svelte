<script lang="ts">
  // The request pane of a gRPC request.
  import { t } from '../../i18n';
  import type { ProtocolEditorProps } from './index';

  let { id, response }: ProtocolEditorProps = $props();
</script>

<section class="grpc" data-testid="grpc-editor" data-request-id={id} aria-label={t('request-kind-grpc')}>
  {@render response?.()}
</section>

<style>
  .grpc {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
</style>
