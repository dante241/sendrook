<script lang="ts">
  import { untrack } from 'svelte';
  import type { OAuth2Flow_Serialize } from '../../bindings';
  import { currentLang, t } from '../../i18n';
  import { oauth2 } from '../../stores/oauth2';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import StatusPill from '../../ui/StatusPill.svelte';
  import DeviceCodeDialog from './DeviceCodeDialog.svelte';

  // OAuth2 token card of auth owner `ownerId`: whether a token is held and still valid, when it
  // expires and whether a refresh token is kept (never the token itself), Clear, and Get new token
  // (the engine opens the browser, or a device code sheet) which turns into Cancel while signing in.
  // It stays the same button, so closing the device code sheet gives focus back to it.
  let { ownerId }: { ownerId: string } = $props();

  const token = $derived($oauth2[ownerId] ?? null);
  /** The sign-in this panel started, while it runs, and its last `auth://` status. */
  let flow = $state<OAuth2Flow_Serialize | null>(null);
  let progress = $state<string | null>(null);

  const expired = $derived(token?.expires_at ? new Date(token.expires_at).getTime() <= Date.now() : false);

  function getToken() {
    progress = null;
    void oauth2.authorize(ownerId, { onflow: (f) => (flow = f), onprogress: (s) => (progress = s) });
  }

  function cancel() {
    if (flow) void oauth2.cancel(flow.flow_id);
    flow = null;
  }

  $effect(() => {
    const id = ownerId;
    untrack(() => void oauth2.load(id));
  });

  function expiry(at: string): string {
    const date = new Date(at);
    if (Number.isNaN(date.getTime())) return at;
    return new Intl.DateTimeFormat(currentLang(), { dateStyle: 'medium', timeStyle: 'short' }).format(date);
  }
</script>

<Card role="group" aria-label={t('auth-oauth2-section')}>
  <div class="frow">
    <span class="l" data-testid="oauth2-token-status" data-progress={flow ? progress : undefined} role="status">
      {#if flow}
        <StatusPill tone="warn">{t('auth-oauth2-waiting')}</StatusPill>
      {:else if token}
        <StatusPill tone={expired ? 'err' : 'ok'}>{t(expired ? 'auth-oauth2-token-expired' : 'auth-oauth2-token-valid')}</StatusPill>
        {#if token.expires_at}
          <small
            ><time datetime={token.expires_at}>{t('auth-oauth2-token-expires', { type: token.token_type, date: expiry(token.expires_at) })}</time
            ></small
          >
        {:else}
          <small>{t('auth-oauth2-token-no-expiry', { type: token.token_type })}</small>
        {/if}
        <small data-refresh={token.has_refresh}>{t(token.has_refresh ? 'auth-oauth2-refresh-yes' : 'auth-oauth2-refresh-no')}</small>
      {:else}
        <small>{t('auth-oauth2-no-token')}</small>
      {/if}
    </span>
    {#if token && !flow}
      <Button testid="oauth2-token-clear" onclick={() => oauth2.clear(ownerId)}>{t('auth-oauth2-clear')}</Button>
    {/if}
    <Button variant={flow ? 'normal' : 'default'} testid={flow ? 'oauth2-cancel' : 'oauth2-get-token'} onclick={() => (flow ? cancel() : getToken())}>
      {t(flow ? 'auth-oauth2-cancel' : 'auth-oauth2-get-token')}
    </Button>
  </div>
</Card>

{#if flow?.user_code}
  <DeviceCodeDialog {flow} oncancel={cancel} />
{/if}
