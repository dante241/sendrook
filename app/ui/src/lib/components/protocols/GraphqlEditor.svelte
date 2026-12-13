<script lang="ts">
  // The request pane of a GraphQL request: query, variables, schema docs and the response.
  import { t } from '../../i18n';
  import type { ProtocolEditorProps } from './index';

  let { id, response }: ProtocolEditorProps = $props();
</script>

<section class="graphql" data-testid="graphql-editor" data-request-id={id} aria-label={t('request-kind-graphql')}>
  {@render response?.()}
</section>
