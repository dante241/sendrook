<script lang="ts">
  import type { ConflictKind } from '../../bindings';
  import { t } from '../../i18n';
  import { findNode, workspace } from '../../stores/workspace';
  import Modal from '../common/Modal.svelte';

  // Asks which version wins when an open request changed on disk while it had unsaved edits.
  let { id, kind, onclose }: { id: string; kind: ConflictKind; onclose: () => void } = $props();

  const name = $derived(findNode($workspace.tree, id)?.name ?? id);
</script>

<Modal title={t('tabs-conflict-title', { name })} testid="conflict-dialog" {onclose}>
  <p>{t(kind === 'DeletedOnDisk' ? 'tabs-conflict-deleted' : 'tabs-conflict-changed', { name })}</p>
  {#snippet footer()}
    <button type="button" data-testid="conflict-take-disk" onclick={() => workspace.resolveConflict(id, 'TakeDisk')}>
      {t(kind === 'DeletedOnDisk' ? 'tabs-conflict-take-deleted' : 'tabs-conflict-take-disk')}
    </button>
    <button type="button" class="primary" data-testid="conflict-keep-mine" onclick={() => workspace.resolveConflict(id, 'KeepMine')}>
      {t('tabs-conflict-keep-mine')}
    </button>
  {/snippet}
</Modal>

<style>
  p {
    margin: 0;
    max-inline-size: calc(var(--space-8) * 13);
    color: var(--color-text-muted);
  }
</style>
