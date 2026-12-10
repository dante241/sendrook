<script lang="ts">
  import type { InheritedAuth_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc, listenWindow } from '../../ipc';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import { authTypeLabel } from './auth-fields';
  import OAuth2Panel from './OAuth2Panel.svelte';

  // The Inherit row: the auth request `requestId` inherits (`request_inherited_auth`), its kind and
  // the folder or collection it comes from; `onopen` opens that container's settings. Names stay as
  // the user wrote them.
  let { requestId, onopen }: { requestId: string; onopen: (ownerId: string) => void } = $props();

  let inherited = $state<InheritedAuth_Serialize | null>(null);

  async function reload() {
    const current = requestId;
    try {
      const next = await ipc.call('request_inherited_auth', { id: current });
      if (current === requestId) inherited = next;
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

  const owner = $derived(inherited?.owner ?? null);
  const active = $derived(owner !== null && inherited !== null && inherited.auth.type !== 'none');
  const line = $derived(
    inherited && active && owner
      ? t('auth-inherited-from', {
          type: authTypeLabel(inherited.auth.type),
          kind: t(owner.kind === 'folder' ? 'auth-owner-folder' : 'auth-owner-collection'),
          name: owner.name ?? '',
        })
      : t('auth-inherited-none'),
  );
</script>

<Card testid="auth-inherited" role="status">
  {#if inherited}
    <FormRow label={line}>
      {#if owner?.id}
        {@const id = owner.id}
        <Button
          variant="link"
          testid="auth-inherited-open"
          aria-label={t('auth-inherited-open-label', { name: owner.name ?? '' })}
          onclick={() => onopen(id)}>{t('auth-inherited-open')}</Button
        >
      {/if}
    </FormRow>
  {/if}
</Card>
{#if inherited?.auth.type === 'oauth2' && owner?.id}
  <!-- An inherited OAuth2 token belongs to the folder or collection that defines the auth. -->
  <OAuth2Panel ownerId={owner.id} autoRefresh={inherited.auth.auto_refresh} />
{/if}
