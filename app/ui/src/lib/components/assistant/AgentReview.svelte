<script lang="ts">
  // The next agent round waiting for the user: what it adds to the conversation (the tool results) and the
  // request details of what Continue would send. Nothing goes before Continue; Stop drops the round and
  // keeps the conversation.
  import type { Snippet } from 'svelte';
  import type { AiPreview } from '../../bindings';
  import { t } from '../../i18n';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';

  let {
    preview,
    provider,
    details,
    oncontinue,
    onstop,
  }: {
    preview: AiPreview;
    /** The provider's display name, as the first preview names it. */
    provider: string;
    /** The request details of `preview`. */
    details: Snippet;
    oncontinue: () => void;
    onstop: () => void;
  } = $props();
</script>

<Card testid="assistant-agent-review" attention>
  <div class="review">
    <b class="title">{t('assistant-agent-review-title', { provider })}</b>
    <pre class="appended" data-testid="assistant-agent-review-text" data-selectable>{preview.appended_text}</pre>
    {@render details()}
    <div class="actions">
      <Button testid="assistant-stop" onclick={onstop}>{t('assistant-stop')}</Button>
      <Button variant="default" testid="assistant-agent-continue" onclick={oncontinue}>{t('assistant-agent-continue')}</Button>
    </div>
  </div>
</Card>

<style>
  .review {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    min-inline-size: 0;
    padding: var(--s2) calc(var(--s1) * 2.5);
  }
  .title {
    overflow-wrap: anywhere;
  }
  .appended {
    margin: 0;
    max-block-size: calc(var(--s1) * 50);
    overflow: auto;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: var(--fs-small);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--s2);
  }
</style>
