<script lang="ts">
  import { untrack } from 'svelte';
  import type {
    Auth,
    KeyValue_Deserialize,
    KeyValue_Serialize,
    Scripts,
    SecretScope,
    Variable_Serialize,
  } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import { findNode, workspace } from '../../stores/workspace';
  import AuthEditor from '../auth/AuthEditor.svelte';
  import Button from '../../ui/Button.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import KvTable from '../kv/KvTable.svelte';
  import ScriptsPanel from '../scripts/ScriptsPanel.svelte';

  // Variables, headers, auth and scripts of collection or folder `id`, edited together and saved against
  // the revision they were read at: `item_config_set` unless only the scripts changed, then
  // `item_scripts_set` when the scripts changed. A stale save reloads what is on disk.
  type Config = { variables: Variable_Serialize[]; headers: KeyValue_Serialize[]; auth: Auth | null; scripts: Scripts };
  let {
    id,
    section: initial = 'variables',
    onclose,
  }: {
    id: string;
    /** The section shown first. */
    section?: Section;
    onclose: () => void;
  } = $props();

  type Section = 'variables' | 'headers' | 'auth' | 'scripts';

  let section = $state<Section>(untrack(() => initial));
  let variables = $state<Variable_Serialize[]>([]);
  let headers = $state<KeyValue_Serialize[]>([]);
  let auth = $state<Auth | null>(null);
  /** Auth as read from disk: the engine authorizes OAuth2 against this one, not the edited copy. */
  let savedAuth = $state<Auth | null>(null);
  let scripts = $state<Scripts>({});
  /** What was read from disk, to save only the parts that changed. */
  let saved: Config = { variables: [], headers: [], auth: null, scripts: {} };
  let revision = $state<number | null>(null);
  let saving = $state(false);

  const node = $derived(findNode($workspace.tree, id));
  const name = $derived(node?.name ?? '');
  /** A collection is the top of the inheritance chain: its auth cannot be Inherit; a folder's can. */
  const isFolder = $derived(node?.kind === 'Folder');
  /** Where this item's secret variables live: its own collection or folder scope. */
  const secretScope = $derived<SecretScope>(isFolder ? { type: 'folder', id } : { type: 'collection', id });
  /** A token can only be obtained for the saved OAuth2 config; unsaved edits would authorize a stale one. */
  const oauth2Saved = $derived(auth?.type === 'oauth2' && savedAuth !== null && canonical(auth) === canonical(savedAuth));

  /** Key-order-independent JSON, so an edit reverted to the saved value compares equal. */
  function canonical(value: unknown): string {
    return JSON.stringify(value, (_key, v: unknown) =>
      v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : 1))) : v,
    );
  }

  /** KvTable hands rows back with a cleared description as `null`; the shown rows leave it out. */
  function shown(rows: KeyValue_Deserialize[]): Variable_Serialize[] {
    return rows.map(({ description, ...row }) => (description == null ? row : { ...row, description }));
  }

  async function load() {
    try {
      const config = await ipc.call('item_config_get', { id });
      variables = config.variables;
      auth = config.auth;
      savedAuth = config.auth;
      headers = config.headers;
      scripts = config.scripts ?? {};
      saved = { variables, headers, auth, scripts };
      revision = config.revision;
    } catch (e) {
      notify.error(errorInfo(e));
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
      let expectedRevision = revision;
      const scriptsChanged = canonical(scripts) !== canonical(saved.scripts);
      const configChanged =
        canonical({ variables, headers, auth }) !==
        canonical({ variables: saved.variables, headers: saved.headers, auth: saved.auth });
      if (configChanged || !scriptsChanged) {
        const config = await ipc.call('item_config_set', { id, variables, headers, auth, expectedRevision });
        expectedRevision = config.revision;
      }
      if (scriptsChanged) await ipc.call('item_scripts_set', { id, scripts, expectedRevision });
      onclose();
    } catch (e) {
      const error = errorInfo(e);
      notify.error(error);
      if (error.code === 'vars.stale_revision') await load();
    } finally {
      saving = false;
    }
  }
</script>

<Sheet title={t('config-title', { name })} width="lg" testid="item-config-dialog" {onclose}>
  <div class="body">
    <Segmented
      label={t('config-sections')}
      bind:value={section}
      options={[
        { value: 'variables', labelKey: 'config-variables' },
        { value: 'headers', labelKey: 'config-headers' },
        { value: 'auth', labelKey: 'config-auth', testid: 'item-config-section-auth' },
        { value: 'scripts', labelKey: 'config-scripts', testid: 'item-config-section-scripts' },
      ]}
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
    {:else if section === 'scripts'}
      {#if revision !== null}
        {#key revision}<ScriptsPanel {scripts} onchange={(next) => (scripts = next)} />{/key}
      {/if}
    {:else if auth}
      <AuthEditor {auth} container={!isFolder} tokenOwner={oauth2Saved ? id : undefined} onchange={(next) => (auth = next)} />
      {#if !oauth2Saved && auth.type === 'oauth2'}
        <p class="hint cap" data-testid="item-config-oauth2-save-first">{t('config-auth-oauth2-save-first')}</p>
      {/if}
    {/if}
  </div>
  {#snippet footer()}
    <Button testid="item-config-cancel" onclick={onclose}>{t('config-cancel')}</Button>
    <Button variant="default" testid="item-config-save" disabled={revision === null || saving} onclick={save}>
      {t('config-save')}
    </Button>
  {/snippet}
</Sheet>

<style>
  .body {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--s2);
  }
  .body > :global([data-testid='kv-table']),
  .body > :global([data-testid='auth-editor']),
  .body > :global([data-testid='scripts-panel']),
  .body > :global(.oauth2) {
    align-self: stretch;
  }
  .hint {
    margin: 0;
  }
</style>
