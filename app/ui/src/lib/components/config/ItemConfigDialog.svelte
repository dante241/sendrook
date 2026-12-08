<script lang="ts">
  import type { Auth, KeyValue_Deserialize, KeyValue_Serialize, SecretScope, Variable_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { toasts } from '../../stores/toasts';
  import { findNode, workspace } from '../../stores/workspace';
  import AuthEditor from '../auth/AuthEditor.svelte';
  import OAuth2Panel from '../auth/OAuth2Panel.svelte';
  import Modal from '../common/Modal.svelte';
  import Segmented from '../common/Segmented.svelte';
  import KvTable from '../kv/KvTable.svelte';

  // Variables, headers and auth of collection or folder `id`, edited together and saved with one
  // `item_config_set` against the revision they were read at. A stale save reloads what is on disk.
  let { id, onclose }: { id: string; onclose: () => void } = $props();

  type Section = 'variables' | 'headers' | 'auth';

  let section = $state<Section>('variables');
  let variables = $state<Variable_Serialize[]>([]);
  let headers = $state<KeyValue_Serialize[]>([]);
  let auth = $state<Auth | null>(null);
  let revision = $state<number | null>(null);
  let saving = $state(false);

  const node = $derived(findNode($workspace.tree, id));
  const name = $derived(node?.name ?? '');
  /** A collection is the top of the inheritance chain: its auth cannot be Inherit; a folder's can. */
  const isFolder = $derived(node?.kind === 'Folder');
  /** Where this item's secret variables live: its own collection or folder scope. */
  const secretScope = $derived<SecretScope>(isFolder ? { type: 'folder', id } : { type: 'collection', id });

  /** KvTable hands rows back with a cleared description as `null`; the shown rows leave it out. */
  function shown(rows: KeyValue_Deserialize[]): Variable_Serialize[] {
    return rows.map(({ description, ...row }) => (description == null ? row : { ...row, description }));
  }

  async function load() {
    try {
      const config = await ipc.call('item_config_get', { id });
      variables = config.variables;
      auth = config.auth;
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
    if (revision === null || auth === null || saving) return;
    saving = true;
    try {
      await ipc.call('item_config_set', { id, variables, headers, auth, expectedRevision: revision });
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
        { value: 'auth', label: t('config-auth'), testid: 'item-config-section-auth' },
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
    {:else if section === 'headers'}
      <KvTable rows={headers} label={t('config-headers')} onchange={(rows) => void (headers = shown(rows))} />
    {:else if auth}
      <AuthEditor {auth} container={!isFolder} onchange={(next) => (auth = next)} />
      {#if auth.type === 'oauth2'}
        <OAuth2Panel ownerId={id} />
      {/if}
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
  .body > :global([data-testid='kv-table']),
  .body > :global([data-testid='auth-editor']),
  .body > :global(.oauth2) {
    align-self: stretch;
  }
</style>
