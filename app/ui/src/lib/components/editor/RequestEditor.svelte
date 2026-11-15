<script lang="ts">
  import type { Request_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { tabs } from '../../stores/tabs';
  import { toasts } from '../../stores/toasts';
  import BodyEditor from '../body/BodyEditor.svelte';
  import RequestSettings from '../request-settings/RequestSettings.svelte';

  // Region entry: editor of request `id`. Minimal method + URL until the full editor is built.
  let { id }: { id: string } = $props();

  let request = $state<Request_Serialize | null>(null);

  $effect(() => {
    const current = id;
    ipc
      .call('request_get', { id: current })
      .then((draft) => {
        if (current !== id) return;
        request = draft.request;
        tabs.markDirty(current, draft.dirty);
      })
      .catch((e) => toasts.error(errorInfo(e)));
  });

  async function setUrl(url: string) {
    try {
      const draft = await ipc.call('request_edit', { id, edit: { Url: url } });
      request = draft.request;
      tabs.markDirty(id, draft.dirty);
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }
</script>

<div class="editor">
  <div class="bar">
    <span class="method" data-method={request?.method}>{request?.method ?? ''}</span>
    <input
      data-testid="url-input"
      aria-label={t('app-request-url')}
      spellcheck="false"
      autocomplete="off"
      value={request?.url ?? ''}
      onchange={(e) => setUrl(e.currentTarget.value)}
    />
  </div>
  <BodyEditor {id} />
  <RequestSettings {id} />
</div>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  .bar {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    padding: 0.625rem 0.75rem;
  }
  .method {
    font-weight: 600;
    font-size: 0.8125rem;
    color: var(--accent);
  }
  input {
    flex: 1;
    font-family: var(--editor-font);
  }
</style>
