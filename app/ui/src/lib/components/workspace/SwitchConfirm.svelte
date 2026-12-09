<script lang="ts">
  import { t } from '../../i18n';
  import Alert from '../../ui/Alert.svelte';
  import { answerSwitch, pendingSwitch } from './switching';

  // Asks what to do with unsaved drafts before this window moves to another workspace. Save, the
  // default answer, comes last.
</script>

{#if $pendingSwitch}
  <Alert
    titleKey="workspace-switch-title"
    message={t('workspace-switch-body', { count: $pendingSwitch.dirty.length })}
    testid="confirm-dialog"
    onclose={() => void answerSwitch('cancel')}
    actions={[
      { labelKey: 'workspace-switch-discard', variant: 'normal', testid: 'confirm-discard', run: () => void answerSwitch('discard') },
      { labelKey: 'workspace-switch-cancel', variant: 'normal', testid: 'confirm-cancel', run: () => void answerSwitch('cancel') },
      { labelKey: 'workspace-switch-save', variant: 'default', testid: 'confirm-save', run: () => void answerSwitch('save') },
    ]}
  />
{/if}
