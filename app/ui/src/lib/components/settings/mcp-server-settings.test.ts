// Settings › Assistant › MCP server on its own over the IPC double: a fractional or out-of-range port is
// refused in place without saving, the port already set saves nothing, settings that never saved
// `mcp_server` turn it on at the status's port, and the card follows the server status by itself.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { userSettings } from '../../../../tests/acceptance/harness';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import { setLang } from '../../i18n';
import { resetMcpServerStore } from '../../stores/mcp-server';
import { settings } from '../../stores/settings';
import McpServerSettings from './McpServerSettings.svelte';

type Json = Record<string, any>;

const one = (testid: string) => document.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const status = (patch: Json = {}): Json => ({ state: 'off', port: 7800, addr: null, client: null, error: null, ...patch });

async function mount(patch: Json = {}) {
  settings.reset();
  resetMcpServerStore();
  mockCommands({
    settings_get: () => ({ settings: userSettings(patch), revision: 2 }),
    settings_set: (a: Json) => ({ settings: a.settings, revision: 3 }),
    mcp_server_status: () => status(),
    mcp_server_activity: () => [],
  });
  await settings.load(null);
  render(McpServerSettings);
  await waitFor(() => expect(calls('mcp_server_status')).toHaveLength(1));
}

async function enterPort(value: string) {
  const input = one('settings-mcp-port') as HTMLInputElement;
  await fireEvent.change(input, { target: { value } });
}

beforeEach(() => setLang('en'));

afterEach(() => {
  cleanup();
  resetMcpServerStore();
  settings.reset();
});

describe('McpServerSettings', () => {
  it('refuses a fractional or too large port in place and saves nothing', async () => {
    await mount({ mcp_server: { enabled: true, port: 7731 } });
    await enterPort('7731.5');
    expect(one('settings-mcp-error')?.textContent).toBe("Port 7731.5 can't be used. Pick a port from 1024 to 65535.");
    await enterPort('65536');
    expect(one('settings-mcp-error')?.textContent).toContain('65536');
    expect(calls('settings_set')).toHaveLength(0);
  });

  it('the port already set saves nothing and clears the error', async () => {
    await mount({ mcp_server: { enabled: true, port: 7731 } });
    await enterPort('80');
    await enterPort('7731');
    expect(one('settings-mcp-error')).toBeNull();
    expect(calls('settings_set')).toHaveLength(0);
  });

  it('turns the server on at the status port when the settings never saved it', async () => {
    await mount();
    await waitFor(() => expect((one('settings-mcp-port') as HTMLInputElement).value).toBe('7800'));
    await fireEvent.click(one('settings-mcp-switch')!);
    await waitFor(() => expect(calls('settings_set')).toHaveLength(1));
    expect((calls('settings_set')[0] as Json).settings.mcp_server).toEqual({ enabled: true, port: 7800 });
  });

  it('follows status events without the main window', async () => {
    await mount({ mcp_server: { enabled: true, port: 7731 } });
    await emitEvent('mcp-server://status', status({ state: 'error', error: { code: 'mcp_server.port_in_use', args: { port: '7731' }, message: 'x' } }));
    await waitFor(() => expect(one('settings-mcp-status-error')?.textContent).toBe('Port 7731 is already in use. Pick another port for the MCP server.'));
  });
});
