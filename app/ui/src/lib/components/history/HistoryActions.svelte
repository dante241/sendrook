<script lang="ts">
  import { t } from '../../i18n';
  import { errorInfo, ipc, newTabId } from '../../ipc';
  import { historyMode, historySelected } from '../../stores/history-view';
  import { notify } from '../../stores/notify';
  import { responses } from '../../stores/responses';
  import { tabs } from '../../stores/tabs';
  import { workspace } from '../../stores/workspace';
  import Button from '../../ui/Button.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import SaveToCollectionSheet from './SaveToCollectionSheet.svelte';

  // Toolbar of the History view: Request / Response / Compare (a failed send has only its request),
  // Save to Collection… and Open, the default action: the send comes back as an unsaved request in a
  // new tab, its stored response already in the viewer.

  const entry = $derived($historySelected);
  const failed = $derived(entry?.outcome === 'failed');
  let saving = $state(false);

  /** Collection or folder holding the send's request, if it is still in the workspace. */
  function parentOf(requestId: string): string | null {
    const ref = workspace.parentFor(requestId);
    if (!ref || ref === 'Workspace') return null;
    return 'Collection' in ref ? ref.Collection! : ref.Folder!;
  }

  async function open() {
    const picked = entry;
    if (!picked) return;
    const viewId = newTabId();
    try {
      const opened = await ipc.call('history_open', { viewId, id: picked.id });
      if (opened.view) responses.adopt(viewId, opened.view);
      const { id, name } = opened.draft.request;
      tabs.openUnsaved(viewId, id, name, opened.parent_id ?? null);
      if (opened.warnings.length > 0) notify.status('history-opened', { name }, { warnings: opened.warnings });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function save(parent: string, name: string): Promise<boolean> {
    if (!entry) return false;
    try {
      const saved = await ipc.call('history_save', { id: entry.id, parent, name: name || null });
      notify.status('history-saved', { name: name || entry.request_name }, { warnings: saved.warnings });
      return true;
    } catch (e) {
      notify.error(errorInfo(e));
      return false;
    }
  }
</script>

{#if entry}
  <Segmented
    testid="history-mode"
    label={t('history-mode')}
    options={[
      { value: 'request', labelKey: 'history-mode-request', testid: 'history-mode-request' },
      { value: 'response', labelKey: 'history-mode-response', testid: 'history-mode-response', disabled: failed },
      { value: 'compare', labelKey: 'history-mode-compare', testid: 'history-mode-compare', disabled: failed },
    ]}
    value={failed ? 'request' : $historyMode}
    onchange={(mode) => historyMode.set(mode)}
  />
  <span class="vsep" aria-hidden="true"></span>
  <Button testid="history-save" onclick={() => (saving = true)}>{t('history-save')}</Button>
  <Button variant="default" testid="history-open" title={t('history-open-hint')} onclick={() => void open()}>{t('history-open')}</Button>
  {#if saving}
    <SaveToCollectionSheet
      name={entry.request_name}
      parent={parentOf(entry.request_id)}
      onsave={save}
      onclose={() => (saving = false)}
    />
  {/if}
{/if}
