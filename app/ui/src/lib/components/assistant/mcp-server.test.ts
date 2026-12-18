// The MCP server card, activity sheet and question Alert on their own over the IPC double: settings that
// never saved `mcp_server` still turn the server on at the status's port, an error has no hint line, the
// sheet names a workspace by its folder with the whole path as tooltip, and a question without method or
// environment shows its kind and no environment line.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { userSettings } from '../../../../tests/acceptance/harness';
import { calls, mockCommands } from '../../../test/ipc-mock';
import { setLang } from '../../i18n';
import { mcpActivity, mcpAsk, mcpStatus, resetMcpServerStore } from '../../stores/mcp-server';
import { settings } from '../../stores/settings';
import McpActivitySheet from './McpActivitySheet.svelte';
import McpAskAlert from './McpAskAlert.svelte';
import McpServerCard from './McpServerCard.svelte';

type Json = Record<string, any>;

const one = (testid: string) => document.querySelector<HTMLElement>(`[data-testid="${testid}"]`);

async function loadSettings(patch: Json = {}) {
  settings.reset();
  mockCommands({
    settings_get: () => ({ settings: userSettings(patch), revision: 4 }),
    settings_set: (a: Json) => ({ settings: a.settings, revision: 5 }),
    mcp_server_answer: () => null,
  });
  await settings.load(null);
}

beforeEach(() => {
  setLang('en');
  resetMcpServerStore();
});

afterEach(() => {
  cleanup();
  resetMcpServerStore();
  settings.reset();
});

describe('McpServerCard', () => {
  it('turns the server on at the status port when the settings never saved it', async () => {
    await loadSettings();
    mcpStatus.set({ state: 'off', port: 7800, addr: null, client: null, error: null });
    render(McpServerCard);
    expect(one('mcp-server-address')?.textContent).toBe('127.0.0.1:7800 · trusted workspaces only');
    await fireEvent.click(one('mcp-server-switch')!);
    await waitFor(() => expect(calls('settings_set')).toHaveLength(1));
    const [call] = calls('settings_set') as Json[];
    expect(call.settings.mcp_server).toEqual({ enabled: true, port: 7800 });
    expect(call.expectedRevision).toBe(4);
  });

  it('an error shows its sentence without a hint', async () => {
    await loadSettings({ mcp_server: { enabled: true, port: 7731 } });
    mcpStatus.set({
      state: 'error',
      port: 7731,
      addr: null,
      client: null,
      error: { code: 'mcp_server.bind_failed', args: { port: '7731', reason: 'denied' }, message: 'x' },
    });
    render(McpServerCard);
    expect(one('mcp-server-state')?.textContent).toBe('The MCP server could not listen on port 7731: denied');
    expect(one('mcp-server-hint')).toBeNull();
    expect((one('mcp-server-switch') as HTMLInputElement).disabled).toBe(false);
  });
});

describe('McpActivitySheet', () => {
  it('names the workspace by its folder, the whole path as tooltip', () => {
    mcpActivity.set([
      {
        seq: 1,
        at_ms: 0,
        client: 'Cursor',
        tool: 'get_request',
        workspace: '/Users/me/Billing',
        request: null,
        outcome: 'timeout',
        code: 'mcp_server.permission_timeout',
        status: null,
        elapsed_ms: 45000,
        in_app: false,
      },
    ]);
    render(McpActivitySheet, { props: { onclose: () => {} } });
    const cells = [...one('mcp-activity-row')!.querySelectorAll('td')];
    const ws = cells.find((c) => c.textContent === 'Billing');
    expect(ws?.title).toBe('/Users/me/Billing');
    expect(cells.some((c) => c.textContent === 'Timed out')).toBe(true);
  });
});

describe('McpAskAlert', () => {
  it('a request without method or environment shows its kind and no environment line', () => {
    const ask = {
      id: 'a9',
      client: 'Cursor',
      workspace: '/w',
      request_name: 'Feed',
      method: null,
      kind: 'websocket' as const,
      environment: null,
      snippet: 'ws://x',
      unsaved: false,
      in_app: false,
    };
    mcpAsk.set(ask);
    render(McpAskAlert, { props: { ask } });
    const alert = one('mcp-ask-alert')!;
    expect(alert.querySelector('.meth')).not.toBeNull();
    expect(alert.textContent).not.toContain('Environment:');
    expect(alert.textContent).toContain('Cursor wants to send a request');
  });
});
