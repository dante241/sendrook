<script lang="ts">
  import { untrack } from 'svelte';
  import type { OAuth2Flow_Serialize } from '../../bindings';
  import { currentLang, t } from '../../i18n';
  import { oauth2 } from '../../stores/oauth2';
  import DeviceCodeDialog from './DeviceCodeDialog.svelte';

  // OAuth2 token of auth owner `ownerId`: when it expires and whether a refresh token is kept (never
  // the token itself), Get new token (the engine opens the browser, or a device code dialog), Clear.
  let { ownerId }: { ownerId: string } = $props();

  const token = $derived($oauth2[ownerId] ?? null);
  /** The sign-in this panel started, while it runs, and its last `auth://` status. */
  let flow = $state<OAuth2Flow_Serialize | null>(null);
  let progress = $state<string | null>(null);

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

<section class="oauth2" aria-label={t('auth-oauth2-section')}>
  <div class="status" data-testid="oauth2-token-status" data-progress={flow ? progress : undefined} role="status">
    {#if flow}
      <span class="muted">{t('auth-oauth2-waiting')}</span>
    {:else if token}
      {#if token.expires_at}
        <time datetime={token.expires_at}>{t('auth-oauth2-token-expires', { type: token.token_type, date: expiry(token.expires_at) })}</time>
      {:else}
        <span>{t('auth-oauth2-token-no-expiry', { type: token.token_type })}</span>
      {/if}
      <span class="muted" data-refresh={token.has_refresh}>{t(token.has_refresh ? 'auth-oauth2-refresh-yes' : 'auth-oauth2-refresh-no')}</span>
    {:else}
      <span class="muted">{t('auth-oauth2-no-token')}</span>
    {/if}
  </div>
  <div class="actions">
    {#if flow}
      <button type="button" data-testid="oauth2-cancel" onclick={cancel}>{t('auth-oauth2-cancel')}</button>
    {:else}
      <button type="button" class="primary" data-testid="oauth2-get-token" onclick={getToken}>
        {t('auth-oauth2-get-token')}
      </button>
    {/if}
    {#if token && !flow}
      <button type="button" class="subtle" data-testid="oauth2-token-clear" onclick={() => oauth2.clear(ownerId)}>{t('auth-oauth2-clear')}</button>
    {/if}
  </div>
</section>

{#if flow?.user_code}
  <DeviceCodeDialog {flow} oncancel={cancel} />
{/if}

<style>
  .oauth2 {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-4);
    align-items: center;
    justify-content: space-between;
    padding: var(--space-4) var(--space-5);
    border: var(--border-width) solid var(--color-border);
    border-radius: var(--radius-md);
  }
  .status {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    font-size: var(--font-size-chrome);
  }
  .muted {
    color: var(--color-text-muted);
  }
  .actions {
    display: flex;
    gap: var(--space-3);
  }
</style>
