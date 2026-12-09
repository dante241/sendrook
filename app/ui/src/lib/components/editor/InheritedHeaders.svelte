<script lang="ts">
  import type { InheritedHeader_Serialize, KeyValue_Deserialize, RequestDraft_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc, listenWindow } from '../../ipc';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import { originLabel } from '../sent/origin';

  // Headers request `requestId` inherits from its collection and folders (read-only), as a `<tbody>`
  // of the request's headers table: name, value, Override / Turn off (or why it is not sent) and the
  // From column, the collection or folder name as the user wrote it. Override / Turn off add a request
  // header of the same name through `request_edit`; `onedit` receives the engine's new draft.
  let { requestId, onedit }: { requestId: string; onedit?: (draft: RequestDraft_Serialize) => void } = $props();

  let rows = $state<InheritedHeader_Serialize[]>([]);

  /** Re-reads the inherited headers (the owner calls it when the request's own headers change). */
  export async function reload() {
    const current = requestId;
    try {
      const next = await ipc.call('request_inherited_headers', { id: current });
      if (current === requestId) rows = next;
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  $effect(() => {
    void requestId;
    void reload();
    const unlisten = listenWindow('workspace://changed', () => void reload());
    return () => void unlisten.then((stop) => stop());
  });

  /** Appends a request header named like `h`: enabled with its value (override) or turned off. */
  async function add(h: InheritedHeader_Serialize, enabled: boolean) {
    const id = requestId;
    try {
      const { request } = await ipc.call('request_get', { id });
      const row: KeyValue_Deserialize = enabled ? { key: h.name, value: h.value, enabled } : { key: h.name, value: '', enabled };
      const draft = await ipc.call('request_edit', { id, edit: { Headers: [...(request.headers ?? []), row] } });
      onedit?.(draft);
      await reload();
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }
</script>

{#if rows.length > 0}
  <tbody class="inherited" data-testid="inherited-headers" aria-label={t('editor-inherited')}>
    {#each rows as h, i (i)}
      <tr data-testid="inherited-header-row" data-state={h.state} data-from={h.origin.kind}>
        <td></td>
        <td></td>
        <td class="mono name" title={h.name}>{h.name}</td>
        <td class="mono value" title={h.value}>{h.value}</td>
        <td>
          <span class="actions">
          {#if h.state === 'active'}
            <Button
              variant="link"
              size="sm"
              testid="inherited-override"
              aria-label={t('editor-inherited-override-label', { name: h.name })}
              onclick={() => add(h, true)}>{t('editor-inherited-override')}</Button
            >
            <Button
              variant="link"
              size="sm"
              testid="inherited-disable"
              aria-label={t('editor-inherited-disable-label', { name: h.name })}
              onclick={() => add(h, false)}>{t('editor-inherited-disable')}</Button
            >
          {:else}
            <span class="dim" data-testid="inherited-state">{t(`editor-inherited-state-${h.state}`)}</span>
          {/if}
          </span>
        </td>
        <td class="dim" data-testid="inherited-origin" title={originLabel(h.origin)}>{h.origin.name ?? originLabel(h.origin)}</td>
        <td></td>
      </tr>
    {/each}
  </tbody>
{/if}

<style>
  /* Inherited rows are read-only: their text is muted, and a header the request replaces or turns
     off is struck through, with the reason in words next to it. */
  .name,
  .value {
    overflow: hidden;
    color: var(--fg-2);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  tr:not([data-state='active']) .name,
  tr:not([data-state='active']) .value {
    text-decoration: line-through;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }
</style>
