<script lang="ts">
  import type { InheritedAuth_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc, listenWindow } from '../../ipc';
  import { toasts } from '../../stores/toasts';
  import { authTypeLabel } from './auth-fields';
  import OAuth2Panel from './OAuth2Panel.svelte';

  // The auth request `requestId` inherits (`request_inherited_auth`) and the folder or collection it
  // comes from; `onopen` opens that container's settings. Names stay as the user wrote them.
  let { requestId, onopen }: { requestId: string; onopen: (ownerId: string) => void } = $props();

  let inherited = $state<InheritedAuth_Serialize | null>(null);

  async function reload() {
    const current = requestId;
    try {
      const next = await ipc.call('request_inherited_auth', { id: current });
      if (current === requestId) inherited = next;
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

  const owner = $derived(inherited?.owner ?? null);
  const active = $derived(owner !== null && inherited !== null && inherited.auth.type !== 'none');
</script>

<div class="inherited" data-testid="auth-inherited" role="status">
  {#if inherited}
    {#if active && owner}
      <span>
        {t('auth-inherited-from', {
          type: authTypeLabel(inherited.auth.type),
          kind: t(owner.kind === 'folder' ? 'auth-owner-folder' : 'auth-owner-collection'),
          name: owner.name ?? '',
        })}
      </span>
    {:else}
      <span class="muted">{t('auth-inherited-none')}</span>
    {/if}
    {#if owner?.id}
      {@const id = owner.id}
      <button
        type="button"
        class="subtle"
        data-testid="auth-inherited-open"
        aria-label={t('auth-inherited-open-label', { name: owner.name ?? '' })}
        onclick={() => onopen(id)}>{t('auth-inherited-open')}</button
      >
    {/if}
  {/if}
</div>
{#if inherited?.auth.type === 'oauth2' && owner?.id}
  <!-- An inherited OAuth2 token belongs to the folder or collection that defines the auth. -->
  <OAuth2Panel ownerId={owner.id} />
{/if}

<style>
  .inherited {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-4);
    align-items: center;
    padding: var(--space-4) var(--space-5);
    border-radius: var(--radius-md);
    background: var(--color-surface-2);
    font-size: var(--font-size-chrome);
  }
  .muted {
    color: var(--color-text-muted);
  }
</style>
