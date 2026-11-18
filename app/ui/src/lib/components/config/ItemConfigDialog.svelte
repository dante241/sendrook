<script lang="ts">
  import type { KeyValue_Deserialize, KeyValue_Serialize, SecretScope, Variable_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { toasts } from '../../stores/toasts';
  import { findNode, workspace } from '../../stores/workspace';
  import Modal from '../common/Modal.svelte';
  import Segmented from '../common/Segmented.svelte';
  import KvTable from '../kv/KvTable.svelte';

  // Variables and headers of collection or folder `id`, edited together and saved with one
  // `item_config_set` against the revision they were read at. A stale save reloads what is on disk.
  let { id, onclose }: { id: string; onclose: () => void } = $props();

  type Section = 'variables' | 'headers';

  let section = $state<Section>('variables');
  let variables = $state<Variable_Serialize[]>([]);
  let headers = $state<KeyValue_Serialize[]>([]);
  let revision = $state<number | null>(null);
  let saving = $state(false);

  const node = $derived(findNode($workspace.tree, id));
  const name = $derived(node?.name ?? '');
  /** Where this item's secret variables live: its own collection or folder scope. */
  const secretScope = $derived<SecretScope>(node?.kind === 'Folder' ? { type: 'folder', id } : { type: 'collection', id });

  /** KvTable hands rows back with a cleared description as `null`; the shown rows leave it out. */
  function shown(rows: KeyValue_Deserialize[]): Variable_Serialize[] {
    return rows.map(({ description, ...row }) => (description == null ? row : { ...row, description }));
  }

  async function load() {
    try {
      const config = await ipc.call('item_config_get', { id });
      variables = config.variables;
      headers = config.headers;
      revision = config.revision;
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  $effect(() => {
    void id;
    void load();
  });

  async function save() {
    if (revision === null || saving) return;
    saving = true;
    try {
      await ipc.call('item_config_set', { id, variables, headers, expectedRevision: revision });
      onclose();
    } catch (e) {
      const error = errorInfo(e);
      toasts.error(error);
      if (error.code === 'vars.stale_revision') await load();
    } finally {
      saving = false;
    }
  }
</script>

<Modal title={t('config-title', { name })} testid="item-config-dialog" {onclose}>
  <div class="body">
    <Segmented
      label={t('config-sections')}
      value={section}
      options={[
        { value: 'variables', label: t('config-variables') },
        { value: 'headers', label: t('config-headers') },
      ]}
      onchange={(next) => (section = next)}
    />
    {#if section === 'variables'}
      <KvTable
        rows={variables}
        label={t('config-variables')}
        promptColumn
        secretColumn
        {secretScope}
        onchange={(rows) => void (variables = shown(rows))}
      />
    {:else}
      <KvTable rows={headers} label={t('config-headers')} onchange={(rows) => void (headers = shown(rows))} />
    {/if}
  </div>
  {#snippet footer()}
    <button type="button" data-testid="item-config-cancel" onclick={onclose}>{t('config-cancel')}</button>
    <button type="button" class="primary" data-testid="item-config-save" disabled={revision === null || saving} onclick={save}>
      {t('config-save')}
    </button>
  {/snippet}
</Modal>

<style>
  .body {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-4);
  }
  .body > :global([data-testid='kv-table']) {
    align-self: stretch;
  }
</style>
