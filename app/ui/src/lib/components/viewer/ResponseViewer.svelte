<script lang="ts">
  import { t, tCode } from '../../i18n';
  import { formatDuration, formatSize } from '../../i18n/format';
  import { responses } from '../../stores/responses';
  import SentPanel from '../sent/SentPanel.svelte';

  // Region entry: response of tab `tabId`. Minimal summary until the full viewer is built.
  let { tabId }: { tabId: string } = $props();

  const response = $derived($responses[tabId]);
</script>

<div class="viewer">
  {#if !response}
    <p class="note" data-testid="resp-empty">{t('app-response-empty')}</p>
  {:else if response.state === 'sending'}
    <p class="note" aria-busy="true">{t('app-response-sending')}</p>
  {:else if response.state === 'cancelled'}
    <p class="note" data-testid="resp-cancelled">{t('app-response-cancelled')}</p>
  {:else if response.state === 'failed'}
    <p class="note error" data-code={response.error.code}>{tCode(response.error.code, response.error.detail)}</p>
  {:else}
    {@const view = response.view}
    <p class="summary">
      <span data-testid="status-badge" data-class="{Math.floor(view.status / 100)}xx">{view.status} {view.reason}</span>
      <span data-testid="resp-time">{formatDuration(view.timing.total / 1000)}</span>
      <span data-testid="resp-size">{formatSize(view.size.body)}</span>
    </p>
    <SentPanel {view} />
  {/if}
</div>

<style>
  .viewer {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
    padding: 0.75rem;
  }
  .note {
    margin: 2rem auto;
    max-inline-size: 40ch;
    text-align: center;
    color: var(--text-muted);
  }
  .error {
    color: var(--danger);
  }
  .summary {
    display: flex;
    gap: 1rem;
    margin: 0;
    font-variant-numeric: tabular-nums;
  }
</style>
