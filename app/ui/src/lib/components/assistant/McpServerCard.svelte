<script lang="ts">
  // The MCP server card under the Assistant panel, shown whatever the provider: the address with the
  // on/off switch (`mcp_server.enabled` in the settings), then what the server is doing and the activity
  // sheet (mounted by the window: the panel's backdrop filter would hold a fixed sheet inside it). A server
  // error reads in the card itself; without a keychain the switch cannot be used.
  import { t, tCode } from '../../i18n';
  import { mcpActivityOpen, mcpStatus } from '../../stores/mcp-server';
  import { settings } from '../../stores/settings';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import Switch from '../../ui/Switch.svelte';

  const status = $derived($mcpStatus);
  const enabled = $derived($settings?.mcp_server?.enabled ?? false);
  const port = $derived($settings?.mcp_server?.port ?? status?.port ?? null);
  const blocked = $derived(status?.state === 'error' && status.error?.code === 'mcp_server.token_unavailable');

  /** The state line and its hint; an error has no hint. */
  const lines = $derived.by((): { state: string; hint: string | null; error: boolean } | null => {
    if (!status) return null;
    if (status.state === 'error') {
      const e = status.error;
      return { state: e ? tCode(e.code, e.args ?? {}) : t('assistant-mcp-off'), hint: null, error: true };
    }
    if (status.state === 'off') return { state: t('assistant-mcp-off'), hint: t('assistant-mcp-off-hint'), error: false };
    return {
      state: status.client ? t('assistant-mcp-connected', { client: status.client }) : t('assistant-mcp-idle'),
      hint: t('assistant-mcp-hint'),
      error: false,
    };
  });

  function toggle() {
    if (blocked || port === null) return;
    const on = !enabled;
    void settings.update((s) => ({ ...s, mcp_server: { ...(s.mcp_server ?? { port }), enabled: on } }));
  }
</script>

<Card testid="mcp-server-card">
  <div class="frow">
    <span class="l">
      <span>{t('assistant-mcp-title')}</span>
      {#if port !== null}
        <small class="mono" data-testid="mcp-server-address">{t('assistant-mcp-address', { port: String(port) })}</small>
      {/if}
    </span>
    <Switch
      checked={enabled}
      aria-checked={enabled}
      label={t('assistant-mcp-title')}
      testid="mcp-server-switch"
      disabled={blocked || port === null}
      onchange={toggle}
    />
  </div>
  <div class="frow">
    <span class="l">
      {#if lines}
        <span class={{ error: lines.error }} data-testid="mcp-server-state">{lines.state}</span>
        {#if lines.hint}<small data-testid="mcp-server-hint">{lines.hint}</small>{/if}
      {/if}
    </span>
    <Button testid="mcp-server-activity" onclick={() => mcpActivityOpen.set(true)}>{t('assistant-mcp-activity')}</Button>
  </div>
</Card>

<style>
  .l > * {
    overflow-wrap: anywhere;
  }
  .error {
    color: var(--err);
  }
</style>
