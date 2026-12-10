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
  // expires (in minutes or hours while that is under a day, else the date) and what happens then
  // (never the token itself), Clear, and Get new token (the engine opens the browser, or a device
  // code sheet) which turns into Cancel while signing in. It stays the same button, so closing the
  // device code sheet gives focus back to it. `autoRefresh` is the auth's own setting.
  let { ownerId, autoRefresh = false }: { ownerId: string; autoRefresh?: boolean } = $props();

  /** The engine refreshes a token this many seconds before it expires (`REFRESH_MARGIN`). */
  const REFRESH_MARGIN_S = 60;
  const MINUTE = 60_000;
  const HOUR = 60 * MINUTE;
  const DAY = 24 * HOUR;

  const token = $derived($oauth2[ownerId] ?? null);
  /** The sign-in this panel started, while it runs, and its last `auth://` status. */
  let flow = $state<OAuth2Flow_Serialize | null>(null);
  let progress = $state<string | null>(null);

  /** The clock the expiry is read against, a minute at a time. */
  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), MINUTE);
    return () => clearInterval(timer);
  });

  const expired = $derived(token?.expires_at ? new Date(token.expires_at).getTime() <= now : false);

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

  /** When the token expires: a duration under a day, else the date (or the raw value). */
  function expiry(at: string): string {
    const date = new Date(at);
    const left = date.getTime() - now;
    if (Number.isNaN(left)) return at;
    if (left <= 0 || left >= DAY) {
      const when = new Intl.DateTimeFormat(currentLang(), { dateStyle: 'medium', timeStyle: 'short' }).format(date);
      return t(left <= 0 ? 'auth-oauth2-token-expired-at' : 'auth-oauth2-token-expires', { date: when });
    }
    const [value, unit] = left < HOUR ? [Math.max(1, Math.round(left / MINUTE)), 'minute'] : [Math.round(left / HOUR), 'hour'];
    const time = new Intl.NumberFormat(currentLang(), { style: 'unit', unit, unitDisplay: 'short' }).format(value);
    return t('auth-oauth2-token-expires-in', { time });
  }

  /** What happens to the token at expiry. */
  function renewal(hasRefresh: boolean): string {
    if (!hasRefresh) return t('auth-oauth2-refresh-no');
    return autoRefresh ? t('auth-oauth2-refresh-auto', { seconds: REFRESH_MARGIN_S }) : t('auth-oauth2-refresh-yes');
  }
</script>

<Card role="group" aria-label={t('auth-oauth2-section')}>
  <div class="frow">
    <span class="l" data-testid="oauth2-token-status" data-progress={flow ? progress : undefined} role="status">
      {#if flow}
        <StatusPill tone="warn">{t('auth-oauth2-waiting')}</StatusPill>
      {:else if token}
        <StatusPill tone={expired ? 'err' : 'ok'}>{t(expired ? 'auth-oauth2-token-expired' : 'auth-oauth2-token-valid')}</StatusPill>
        <small data-refresh={token.has_refresh}
          >{#if token.expires_at}<time datetime={token.expires_at}>{expiry(token.expires_at)}</time
            >{:else}{t('auth-oauth2-token-no-expiry', { type: token.token_type })}{/if} · {renewal(token.has_refresh)}</small
        >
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
