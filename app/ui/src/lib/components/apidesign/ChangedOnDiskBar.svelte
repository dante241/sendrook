<script lang="ts">
  // Asks what to do when the open spec changed on disk while it had edits not yet written (Reload drops
  // them, Keep Mine writes them over the file) or was removed (Save Again writes it anew, Close drops
  // it). The safe answer, the one that keeps the edits, starts focused and is what Esc does.
  import { t } from '../../i18n';
  import { bar, closeDeleted, keepMine, reloadFromDisk, saveAgain } from '../../stores/spec-editor';
  import Alert from '../../ui/Alert.svelte';

  let { name }: { name: string } = $props();
</script>

{#if $bar?.kind === 'changed'}
  <Alert
    titleKey="apidesign-changed-title"
    message={t('apidesign-changed-body', { name })}
    testid="spec-changed-bar"
    actions={[
      { labelKey: 'apidesign-changed-keep', variant: 'default', testid: 'spec-changed-keep', cancel: true, run: keepMine },
      { labelKey: 'apidesign-changed-reload', variant: 'normal', testid: 'spec-changed-reload', run: reloadFromDisk },
    ]}
    onclose={keepMine}
  />
{:else if $bar?.kind === 'deleted'}
  <Alert
    titleKey="apidesign-deleted-title"
    message={t('apidesign-deleted-body', { name })}
    testid="spec-deleted-bar"
    actions={[
      { labelKey: 'apidesign-deleted-save', variant: 'default', testid: 'spec-deleted-save', cancel: true, run: saveAgain },
      { labelKey: 'apidesign-deleted-close', variant: 'normal', testid: 'spec-deleted-close', run: closeDeleted },
    ]}
    onclose={saveAgain}
  />
{/if}
