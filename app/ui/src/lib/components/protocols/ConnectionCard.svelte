<script lang="ts">
  // The Connection card of a realtime request: the subprotocol the server agreed (read only, from
  // `open`), where the auth comes from, Ping every (seconds, empty = no ping) and Reconnect
  // automatically. Changes go out as the request's `realtime` settings.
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
  }

  let { subprotocol, authSource, pingIntervalS, reconnect, pings, onping, onreconnect }: Props = $props();

  const uid = $props.id();

  function changePing(value: string) {
    const trimmed = value.trim();
    const seconds = trimmed === '' ? null : Number.parseInt(trimmed, 10);
    if (seconds !== null && (!Number.isFinite(seconds) || seconds < 0)) return;
    onping(seconds);
  }
</script>

<Card testid="connection-card" aria-labelledby="{uid}-title">
  <FormRow label={t('realtime-connection-title')} id="{uid}-title" heading />
  <FormRow label={t('realtime-connection-subprotocol')} compact>
    <span class="mono">{subprotocol ?? ''}</span>
  </FormRow>
  <FormRow label={t('realtime-connection-auth')} compact>
    <span>{authSource ?? ''}</span>
  </FormRow>
  {#if pings}
    <FormRow label={t('realtime-connection-ping')} id="{uid}-ping" compact>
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
        <span>{t('realtime-connection-ping-unit')}</span>
      </span>
    </FormRow>
  {/if}
  <FormRow label={t('realtime-connection-reconnect')} compact>
    <Switch
      checked={reconnect}
      label={t('realtime-connection-reconnect')}
      testid="connection-reconnect"
      onchange={(e) => onreconnect(e.currentTarget.checked)}
    />
  </FormRow>
</Card>

<style>
  .ping {
    display: inline-flex;
    gap: var(--s1);
    align-items: center;
  }
  .ping-field {
    display: flex;
    inline-size: calc(var(--s5) * 3);
  }
  .ping-field > :global(input) {
    flex: 1;
    min-inline-size: 0;
  }
  .mono {
    font-family: var(--mono);
  }
</style>
