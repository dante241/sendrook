<script lang="ts">
  import { t } from '../../i18n';
  import { tabs } from '../../stores/tabs';
  import { findNode, workspace } from '../../stores/workspace';
  import Modal from './Modal.svelte';

  // Asks what to do with unsaved edits of the tab `tabs.requestClose` is closing.
  const closing = $derived($tabs.closing);
  const name = $derived(closing ? (findNode($workspace.tree, closing)?.name ?? closing) : '');
</script>

{#if closing}
  <Modal title={t('app-confirm-close-title', { name })} testid="confirm-dialog" onclose={() => tabs.resolveClose('cancel')}>
    <p>{t('app-confirm-close-body')}</p>
    {#snippet footer()}
      <button type="button" data-testid="confirm-cancel" onclick={() => tabs.resolveClose('cancel')}>
        {t('app-confirm-cancel')}
      </button>
      <button type="button" data-testid="confirm-discard" onclick={() => tabs.resolveClose('discard')}>
        {t('app-confirm-discard')}
      </button>
      <button type="button" class="primary" data-testid="confirm-save" onclick={() => tabs.resolveClose('save')}>
        {t('app-confirm-save')}
      </button>
    {/snippet}
  </Modal>
{/if}

<style>
  p {
    margin: 0;
    color: var(--color-text-muted);
  }
</style>
