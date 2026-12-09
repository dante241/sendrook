<script lang="ts">
  import type { ConflictKind } from '../../bindings';
  import { t } from '../../i18n';
  import { findNode, workspace } from '../../stores/workspace';
  import Alert from '../../ui/Alert.svelte';

  // Asks which version wins when an open request changed on disk while it had unsaved edits.
  let { id, kind, onclose }: { id: string; kind: ConflictKind; onclose: () => void } = $props();

  const name = $derived(findNode($workspace.tree, id)?.name ?? id);
  const deleted = $derived(kind === 'DeletedOnDisk');
</script>

<Alert
  titleKey={deleted ? 'tabs-conflict-title-deleted' : 'tabs-conflict-title'}
  message={t(deleted ? 'tabs-conflict-deleted' : 'tabs-conflict-changed', { name })}
  testid="conflict-alert"
  {onclose}
  actions={[
    { labelKey: 'tabs-conflict-keep-mine', variant: 'default', testid: 'conflict-keep-mine', run: () => workspace.resolveConflict(id, 'KeepMine') },
    {
      labelKey: deleted ? 'tabs-conflict-take-deleted' : 'tabs-conflict-take-disk',
      variant: 'normal',
      testid: 'conflict-take-disk',
      run: () => workspace.resolveConflict(id, 'TakeDisk'),
    },
  ]}
/>
