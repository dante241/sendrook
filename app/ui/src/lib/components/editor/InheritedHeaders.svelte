<script lang="ts">
  import type { InheritedHeader_Serialize, KeyValue_Deserialize, RequestDraft_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc, listenWindow } from '../../ipc';
  import { toasts } from '../../stores/toasts';
  import { originLabel } from '../sent/origin';

  // Headers request `requestId` inherits from its collection and folders (read-only), each with where
  // it comes from and whether the request replaces or turns it off. Override / Turn off add a request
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
      toasts.error(errorInfo(e));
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
      toasts.error(errorInfo(e));
    }
  }
</script>

{#if rows.length > 0}
  <section class="inherited" data-testid="inherited-headers" aria-labelledby="inherited-{requestId}">
    <h3 id="inherited-{requestId}">{t('editor-inherited')}</h3>
    <div role="list">
      {#each rows as h, i (i)}
        <div class="row" role="listitem" data-testid="inherited-header-row" data-state={h.state}>
          <span class="name" title={h.name}>{h.name}</span>
          <span class="value" title={h.value}>{h.value}</span>
          <span class="origin-badge" data-testid="inherited-origin">{originLabel(h.origin)}</span>
          <span class="state" data-testid="inherited-state">{t(`editor-inherited-state-${h.state}`)}</span>
          <span class="actions">
            {#if h.state === 'active'}
              <button
                type="button"
                class="subtle"
                data-testid="inherited-override"
                aria-label={t('editor-inherited-override-label', { name: h.name })}
                onclick={() => add(h, true)}>{t('editor-inherited-override')}</button
              >
              <button
                type="button"
                class="subtle"
                data-testid="inherited-disable"
                aria-label={t('editor-inherited-disable-label', { name: h.name })}
                onclick={() => add(h, false)}>{t('editor-inherited-disable')}</button
              >
            {/if}
          </span>
        </div>
      {/each}
    </div>
  </section>
{/if}

<style>
  .inherited {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  h3 {
    margin: 0;
    font-size: var(--font-size-chrome);
    font-weight: var(--font-weight-semibold);
    color: var(--color-text-muted);
  }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 2fr) max-content max-content max-content;
    align-items: center;
    gap: var(--space-3);
    min-block-size: var(--size-field);
    font-size: var(--font-size-chrome);
  }
  .name,
  .value {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--editor-font);
  }
  /* A header the request replaces or turns off is not sent: struck through, and named so in `.state`. */
  .row:not([data-state='active']) .name,
  .row:not([data-state='active']) .value {
    text-decoration: line-through;
    color: var(--color-text-muted);
  }
  .state {
    color: var(--color-text-muted);
    white-space: nowrap;
  }
  .actions {
    display: flex;
    gap: var(--space-1);
  }
</style>
