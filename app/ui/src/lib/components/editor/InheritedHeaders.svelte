<script lang="ts">
  import type { InheritedHeader_Serialize, KeyValue_Deserialize, RequestDraft_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc, listenWindow } from '../../ipc';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import { originLabel } from '../sent/origin';

  // Headers request `requestId` inherits from its collection and folders (read-only), as a `<tbody>`
  // of the request's headers table: a box that turns the header off here, name, value (with why it is
  // not sent, or Override on hover), an empty Description cell when `describe`, and the From column,
  // the collection or folder name as the user wrote it. Override / turning off add a request header of
  // the same name through `request_edit`; `onedit` receives the engine's new draft.
  let {
    requestId,
    describe = false,
    onedit,
  }: { requestId: string; describe?: boolean; onedit?: (draft: RequestDraft_Serialize) => void } = $props();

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
        <td class="cc">
          <input
            type="checkbox"
            data-testid={h.state === 'active' ? 'inherited-disable' : undefined}
            checked={h.state === 'active'}
            disabled={h.state !== 'active'}
            aria-label={t('editor-inherited-disable-label', { name: h.name })}
            title={t('editor-inherited-disable-label', { name: h.name })}
            onclick={(e) => {
              e.preventDefault();
              void add(h, false);
            }}
          />
        </td>
        <td class="mono name" title={h.name}>{h.name}</td>
        <td class="mono value" title={h.value}>
          <span class="struck">{h.value}</span>
          {#if h.state === 'active'}
            <span class="override">
              <Button
                variant="link"
                size="sm"
                testid="inherited-override"
                aria-label={t('editor-inherited-override-label', { name: h.name })}
                onclick={() => add(h, true)}>{t('editor-inherited-override')}</Button
              >
            </span>
          {:else}
            <span class="state" data-testid="inherited-state">{t(`editor-inherited-state-${h.state}`)}</span>
          {/if}
        </td>
        {#if describe}<td></td>{/if}
        <td class="dim" data-testid="inherited-origin" title={originLabel(h.origin)}>{h.origin.name ?? originLabel(h.origin)}</td>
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
  tr:not([data-state='active']) .struck {
    text-decoration: line-through;
  }
  .state {
    margin-inline-start: var(--s2);
    font-family: var(--font);
  }
  input[type='checkbox'] {
    margin: 0;
  }
  /* Override shows over the end of the value cell while the row is pointed at or the link has focus. */
  .value {
    position: relative;
  }
  .override {
    position: absolute;
    inset-block: 0;
    inset-inline-end: 0;
    display: flex;
    align-items: center;
    padding-inline: var(--s2);
    background: inherit;
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  tr:hover .override,
  .override:focus-within {
    opacity: 1;
  }
  @media (hover: none) {
    .override {
      opacity: 1;
    }
  }
</style>
