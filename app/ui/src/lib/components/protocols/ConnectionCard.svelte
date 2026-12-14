<script lang="ts">
  // The Connection card of a realtime request: the subprotocol the server agreed (read only, from
  // `open`), where the auth comes from, Ping every (seconds, empty = no ping) and Reconnect
  // automatically. Changes go out as the request's `realtime` settings. A Socket.IO request shows its
  // Path, the Namespace and session id the server reported (read only) and the Auth payload instead
  // of the subprotocol; the server drives its pings.
  import { t } from '../../i18n';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Switch from '../../ui/Switch.svelte';
  import TextField from '../../ui/TextField.svelte';

  interface Props {
    subprotocol: string | null;
    /** Auth kind and its owner, already translated; none while unknown. */
    authSource: string | null;
    pingIntervalS: number | null;
    reconnect: boolean;
    /** Whether the request pings at all (WebSocket); an SSE stream has no ping. */
    pings: boolean;
    onping: (seconds: number | null) => void;
    onreconnect: (on: boolean) => void;
    /** The Socket.IO fields; none on a WebSocket or SSE request. */
    sio?: {
      path: string;
      /** As the engine reported it on the last `open` row. */
      namespace: string;
      sid: string;
      auth: string;
      onpath: (path: string) => void;
      onauth: (auth: string) => void;
    } | null;
  }

  let { subprotocol, authSource, pingIntervalS, reconnect, pings, onping, onreconnect, sio = null }: Props = $props();

  const uid = $props.id();
  /** The engine's Engine.IO path when the request sets none: a path, not text to translate. */
  const SIO_DEFAULT_PATH = '/socket.io/';

  function changePing(value: string) {
    const trimmed = value.trim();
    const seconds = trimmed === '' ? null : Number.parseInt(trimmed, 10);
    if (seconds !== null && (!Number.isFinite(seconds) || seconds < 0)) return;
    onping(seconds);
  }
</script>

<section class="connection" data-testid="connection-card" aria-labelledby="{uid}-title">
  <h3 id="{uid}-title">{t('realtime-connection-title')}</h3>
  <Card>
    {#if sio}
      <FormRow label={t('sio-path')} id="{uid}-path">
        <TextField
          testid="sio-path"
          mono
          spellcheck="false"
          autocomplete="off"
          aria-labelledby="{uid}-path"
          placeholder={SIO_DEFAULT_PATH}
          value={sio.path}
          onchange={(e) => sio.onpath(e.currentTarget.value.trim())}
        />
      </FormRow>
      <FormRow label={t('sio-namespace')}>
        <span class="mono cut" data-testid="sio-namespace" title={sio.namespace}>{sio.namespace}</span>
      </FormRow>
      <FormRow label={t('sio-sid')}>
        <span class="mono cut" data-testid="sio-sid" title={sio.sid}>{sio.sid}</span>
      </FormRow>
      <FormRow label={t('sio-auth')} id="{uid}-auth">
        <textarea
          class="input mono auth"
          data-testid="sio-auth"
          spellcheck="false"
          aria-labelledby="{uid}-auth"
          value={sio.auth}
          onchange={(e) => sio.onauth(e.currentTarget.value)}
        ></textarea>
      </FormRow>
    {:else}
      <FormRow label={t('realtime-connection-subprotocol')}>
        <span class="mono">{subprotocol ?? ''}</span>
      </FormRow>
    {/if}
    <!-- The source wraps under the label when the aside is too narrow to hold both on one line. -->
    <FormRow label={t('realtime-connection-auth')}>
      {#if authSource}<span class="cap">{authSource}</span>{/if}
    </FormRow>
    {#if pings}
      <FormRow label={t('realtime-connection-ping')} id="{uid}-ping">
        <span class="ping">
          <span class="ping-field">
            <TextField
              type="number"
              min="0"
              step="1"
              testid="connection-ping"
              aria-labelledby="{uid}-ping"
              value={pingIntervalS === null ? '' : String(pingIntervalS)}
              onchange={(e) => changePing(e.currentTarget.value)}
            />
          </span>
          <span class="cap">{t('realtime-connection-ping-unit')}</span>
        </span>
      </FormRow>
    {/if}
    <FormRow label={t('realtime-connection-reconnect')}>
      <Switch
        checked={reconnect}
        label={t('realtime-connection-reconnect')}
        testid="connection-reconnect"
        onchange={(e) => onreconnect(e.currentTarget.checked)}
      />
    </FormRow>
  </Card>
</section>

<style>
  .connection {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    min-inline-size: 0;
  }
  h3 {
    margin: 0;
    font-size: var(--fs-note);
    font-weight: var(--fw-semibold);
  }
  .ping {
    display: inline-flex;
    gap: calc(var(--s1) * 2.5);
    align-items: center;
  }
  .ping-field {
    display: flex;
    inline-size: calc(var(--s1) * 12.5);
  }
  .ping-field > :global(input) {
    flex: 1;
    min-inline-size: 0;
  }
  .mono {
    font-family: var(--mono);
  }
  /* A long namespace or session id ends in `…`; its title holds it whole. */
  .cut {
    display: block;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .auth {
    inline-size: 100%;
    block-size: calc(var(--s1) * 14);
    font-size: var(--fs-mono);
    resize: vertical;
  }
</style>
