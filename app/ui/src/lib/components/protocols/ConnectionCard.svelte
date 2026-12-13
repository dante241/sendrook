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

<section class="connection" data-testid="connection-card" aria-labelledby="{uid}-title">
  <h3 id="{uid}-title">{t('realtime-connection-title')}</h3>
  <Card>
    <FormRow label={t('realtime-connection-subprotocol')}>
      <span class="mono">{subprotocol ?? ''}</span>
    </FormRow>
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
</style>
