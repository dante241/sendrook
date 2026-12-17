<script lang="ts">
  // Settings › Assistant › MCP server: the switch and port (`mcp_server` in the settings), why the server
  // is not running, the access token (copied or reset, never shown) and what to paste into Claude Code and
  // Claude Desktop. The HTTP snippet hides the token on screen; its Copy puts the real one on the clipboard.
  // This window boots without `App.svelte`, so the server status is followed from here.
  import type { McpServerSettings_Serialize } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { mcpStatus, startMcpServerStore } from '../../stores/mcp-server';
  import { notify } from '../../stores/notify';
  import { settings } from '../../stores/settings';
  import Alert from '../../ui/Alert.svelte';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Switch from '../../ui/Switch.svelte';
  import TextField from '../../ui/TextField.svelte';

  startMcpServerStore();

  const uid = $props.id();
  const PORT_MIN = 1024;
  const PORT_MAX = 65535;
  const HIDDEN = '••••';
  /** The server's port until the settings name one (`MCP_SERVER_DEFAULT_PORT`). */
  const DEFAULT_PORT = 7731;

  const status = $derived($mcpStatus);
  const mcp = $derived<McpServerSettings_Serialize>({ enabled: false, port: status?.port ?? DEFAULT_PORT, ...$settings?.mcp_server });

  function save(next: McpServerSettings_Serialize) {
    void settings.update((s) => ({ ...s, mcp_server: next }));
  }
  const serverError = $derived(status?.state === 'error' ? status.error : null);
  const blocked = $derived(serverError?.code === 'mcp_server.token_unavailable');

  const httpSnippet = (port: number, token: string) =>
    `claude mcp add --transport http sendrook http://127.0.0.1:${port}/mcp --header "Authorization: Bearer ${token}"`;
  const desktopSnippet = $derived(JSON.stringify({ mcpServers: { sendrook: { command: t('settings-assistant-mcp-cli-path'), args: ['mcp'] } } }));

  /** The refused port's sentence, shown under the field; nothing is saved. */
  let portError = $state<string | null>(null);

  function setPort(raw: string) {
    const value = raw.trim();
    const port = Number(value);
    if (value === '' || !Number.isInteger(port) || port < PORT_MIN || port > PORT_MAX) {
      portError = tCode('mcp_server.port_invalid', { port: value });
      return;
    }
    portError = null;
    if (port !== mcp.port) save({ ...mcp, port });
  }

  async function copy(text: () => Promise<string> | string) {
    try {
      await navigator.clipboard.writeText(await text());
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  const token = () => ipc.call('mcp_server_token');

  let confirmingReset = $state(false);

  async function resetToken() {
    confirmingReset = false;
    try {
      await ipc.call('mcp_server_token_reset');
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }
</script>

<Card testid="settings-assistant-mcp">
  <FormRow label={t('settings-assistant-mcp')} heading />
  <FormRow label={t('settings-assistant-mcp-enabled')}>
    <Switch
      testid="settings-mcp-switch"
      checked={mcp.enabled}
      label={t('settings-assistant-mcp-enabled')}
      disabled={blocked}
      onchange={(e) => save({ ...mcp, enabled: e.currentTarget.checked })}
    />
  </FormRow>
  {#if serverError}
    <p class="help err status" role="status" data-testid="settings-mcp-status-error">{tCode(serverError.code, serverError.args ?? {})}</p>
  {/if}
  <FormRow label={t('settings-assistant-mcp-port')} id="{uid}-port">
    <span class="stack end">
      <TextField
        testid="settings-mcp-port"
        mono
        type="number"
        min={PORT_MIN}
        max={PORT_MAX}
        step="1"
        value={String(mcp.port)}
        invalid={portError !== null}
        aria-labelledby="{uid}-port"
        aria-errormessage={portError ? `${uid}-port-error` : undefined}
        onchange={(e) => setPort(e.currentTarget.value)}
      />
      {#if portError}
        <span class="help err" id="{uid}-port-error" data-testid="settings-mcp-error">{portError}</span>
      {/if}
    </span>
  </FormRow>
  <FormRow label={t('settings-assistant-mcp-token')}>
    <span class="line">
      <Button testid="settings-mcp-token-copy" onclick={() => void copy(token)}>{t('settings-assistant-mcp-token-copy')}</Button>
      <Button testid="settings-mcp-token-reset" onclick={() => (confirmingReset = true)}>{t('settings-assistant-mcp-token-reset')}</Button>
    </span>
  </FormRow>
  <FormRow label={t('settings-assistant-mcp-snippet-http')} grow>
    <span class="snippet">
      <code class="code" data-testid="settings-mcp-snippet-http" data-selectable>{httpSnippet(mcp.port, HIDDEN)}</code>
      <Button testid="settings-mcp-copy-http" onclick={() => void copy(async () => httpSnippet(mcp.port, await token()))}>
        {t('settings-assistant-mcp-copy')}
      </Button>
    </span>
  </FormRow>
  <FormRow label={t('settings-assistant-mcp-snippet-desktop')} grow>
    <span class="snippet">
      <code class="code" data-testid="settings-mcp-snippet-desktop" data-selectable>{desktopSnippet}</code>
      <Button testid="settings-mcp-copy-desktop" onclick={() => void copy(() => desktopSnippet)}>{t('settings-assistant-mcp-copy')}</Button>
    </span>
  </FormRow>
</Card>

{#if confirmingReset}
  <Alert
    testid="settings-mcp-reset-alert"
    titleKey="settings-assistant-mcp-reset-confirm"
    actions={[
      { labelKey: 'settings-cancel', variant: 'normal', cancel: true, run: () => (confirmingReset = false) },
      { labelKey: 'settings-assistant-mcp-token-reset', variant: 'danger', run: () => void resetToken() },
    ]}
    onclose={() => (confirmingReset = false)}
  />
{/if}

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
    min-inline-size: 0;
  }
  .stack.end {
    align-items: flex-end;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s2);
    align-items: center;
  }
  .snippet {
    display: flex;
    gap: var(--s2);
    align-items: flex-start;
    min-inline-size: 0;
  }
  .snippet code {
    flex: 1;
    min-inline-size: 0;
    padding: var(--s1) var(--s2);
    overflow-wrap: anywhere;
    font-size: var(--fs-small);
  }
  .status {
    margin: 0;
    padding: 0 var(--s4) var(--s2);
    overflow-wrap: anywhere;
  }
</style>
