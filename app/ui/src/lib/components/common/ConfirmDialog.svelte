<script lang="ts">
  import { t } from '../../i18n';
  import { tabs } from '../../stores/tabs';
  import { findNode, workspace } from '../../stores/workspace';
  import Alert from '../../ui/Alert.svelte';

  // Asks what to do with unsaved edits of the tab `tabs.requestClose` is closing. Save, the default
  // answer, comes last.
  const closing = $derived($tabs.closing);
  const name = $derived(closing ? (findNode($workspace.tree, closing)?.name ?? closing) : '');
</script>

{#if closing}
  <Alert
    titleKey="tabs-close-title"
    message={t('tabs-close-unsaved', { name })}
    testid="confirm-dialog"
    onclose={() => tabs.resolveClose('cancel')}
    actions={[
      { labelKey: 'app-confirm-discard', variant: 'normal', testid: 'confirm-discard', run: () => tabs.resolveClose('discard') },
      { labelKey: 'app-confirm-cancel', variant: 'normal', testid: 'confirm-cancel', cancel: true, run: () => tabs.resolveClose('cancel') },
      { labelKey: 'app-confirm-save', variant: 'default', testid: 'confirm-save', run: () => tabs.resolveClose('save') },
    ]}
  />
{/if}
