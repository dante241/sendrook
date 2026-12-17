// The MCP server group of Settings > Assistant: switch, port, token copy and reset, the two client
// snippets (token hidden on screen, real token on the clipboard), the port bounds, search, and the
// server's error state.
//
// | Clause  | Tests |
// | AC-29.a | ac29_a_* |
// | AC-29.b | ac29_b_* |
// | AC-29.c | ac29_c_* |
// | AC-29.d | ac29_d_* |
// | AC-29.e | ac29_e_* |
// | AC-29.f | ac29_f_* |
// | AC-29.g | ac29_g_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { dialogs } from '../m4r/helpers';
import {
  NEW_TOKEN,
  TOKEN,
  callCount,
  clipboard,
  closeAll,
  codeText,
  controlOf,
  enter,
  errorStatus,
  find,
  isDisabled,
  mcpStatus,
  one,
  openMcpSettings,
  pushStatus,
  settle,
  shown,
  switchOf,
  text,
  valueOf,
  writtenMcp,
} from './helpers';

afterEach(() => {
  closeAll();
  window.history.replaceState(null, '', '/');
});

const HTTP = (port: string, token: string) => `claude mcp add --transport http sendrook http://127.0.0.1:${port}/mcp --header "Authorization: Bearer ${token}"`;
const DESKTOP = '{"mcpServers":{"sendrook":{"command":"<path to sendrook CLI>","args":["mcp"]}}}';

const copied = () => clipboard.writeText.mock.calls.map((c) => c[0]);

describe('AC-29.a group', () => {
  it('ac29_a_group_has_every_control', async () => {
    const group = await openMcpSettings();
    for (const id of [
      'settings-mcp-switch',
      'settings-mcp-port',
      'settings-mcp-token-copy',
      'settings-mcp-token-reset',
      'settings-mcp-snippet-http',
      'settings-mcp-snippet-desktop',
    ])
      expect(await find(id, group), id).toBeTruthy();
    expect(valueOf(await find('settings-mcp-port', group))).toBe('7731');
  });
});

describe('AC-29.b snippets', () => {
  it('ac29_b_snippets_hide_the_token', async () => {
    const group = await openMcpSettings();
    expect(text(await find('settings-mcp-snippet-http', group))).toBe(HTTP('7731', '••••'));
    expect(text(await find('settings-mcp-snippet-desktop', group))).toBe(DESKTOP);
    expect(text(group)).not.toContain(TOKEN);
  });
});

describe('AC-29.c copy', () => {
  it('ac29_c_copy_http_puts_the_real_token', async () => {
    const group = await openMcpSettings();
    clipboard.writeText.mockClear();
    await fireEvent.click(await find('settings-mcp-copy-http', group));
    await waitFor(() => expect(copied()).toEqual([HTTP('7731', TOKEN)]));
    expect(callCount('mcp_server_token')).toBeGreaterThanOrEqual(1);
  });

  it('ac29_c_copy_token', async () => {
    const group = await openMcpSettings();
    clipboard.writeText.mockClear();
    await fireEvent.click(await find('settings-mcp-token-copy', group));
    await waitFor(() => expect(copied()).toEqual([TOKEN]));
  });
});

/** Clicks Reset token and returns the confirmation Alert. */
async function resetAlert(group: HTMLElement): Promise<HTMLElement> {
  await fireEvent.click(await find('settings-mcp-token-reset', group));
  return waitFor(() => {
    const a = dialogs('alertdialog').find((d) => text(d).includes('Reset the token?'));
    if (!a) throw new Error('no reset confirmation');
    return a;
  });
}

const buttons = (el: HTMLElement) => Array.from(el.querySelectorAll<HTMLButtonElement>('button'));

describe('AC-29.d reset', () => {
  it('ac29_d_confirmed_reset_calls_once', async () => {
    const group = await openMcpSettings();
    const alert = await resetAlert(group);
    expect(callCount('mcp_server_token_reset')).toBe(0);
    const confirm = buttons(alert).find((b) => /reset/i.test(text(b)));
    if (!confirm) throw new Error(`no confirm button in ${text(alert)}`);
    await fireEvent.click(confirm);
    await waitFor(() => expect(callCount('mcp_server_token_reset')).toBe(1));
    clipboard.writeText.mockClear();
    await fireEvent.click(await find('settings-mcp-token-copy', group));
    await waitFor(() => expect(copied()).toEqual([NEW_TOKEN]));
  });

  it('ac29_d_cancelled_reset_calls_nothing', async () => {
    const group = await openMcpSettings();
    const alert = await resetAlert(group);
    const cancel = buttons(alert).find((b) => /cancel/i.test(text(b)));
    if (!cancel) throw new Error(`no cancel button in ${text(alert)}`);
    await fireEvent.click(cancel);
    await waitFor(() => expect(dialogs('alertdialog').some((d) => text(d).includes('Reset the token?'))).toBe(false));
    expect(callCount('mcp_server_token_reset')).toBe(0);
  });
});

describe('AC-29.e port bounds', () => {
  it('ac29_e_port_80_is_refused_in_place', async () => {
    const group = await openMcpSettings();
    await enter(await find('settings-mcp-port', group), '80');
    expect(text(await find('settings-mcp-error', group))).toBe(codeText('en', 'mcp_server.port_invalid', { port: '80' }));
    expect(callCount('settings_set')).toBe(0);
  });

  it('ac29_e_port_7800_is_written_and_in_the_snippet', async () => {
    const group = await openMcpSettings();
    await enter(await find('settings-mcp-port', group), '7800');
    await waitFor(() => expect(callCount('settings_set')).toBe(1));
    expect(writtenMcp().port).toBe(7800);
    await waitFor(() => expect(text(one('settings-mcp-snippet-http', group))).toContain('127.0.0.1:7800'));
  });
});

describe('AC-29.f search', () => {
  it('ac29_f_search_mcp_server_shows_assistant', async () => {
    await openMcpSettings();
    const search = controlOf<HTMLInputElement>(await find('settings-search'), 'input');
    await fireEvent.input(search, { target: { value: 'MCP server' } });
    await settle(60);
    const visible = () =>
      Array.from(document.querySelectorAll<HTMLElement>('[data-testid^="settings-section-"]'))
        .filter((s) => shown(s))
        .map((s) => s.dataset.testid);
    await waitFor(() => expect(visible()).toContain('settings-section-assistant'));
  });
});

describe('AC-29.g server error', () => {
  it('ac29_g_port_in_use_then_running_clears', async () => {
    const group = await openMcpSettings({ status: errorStatus('mcp_server.port_in_use', { port: '7731' }) });
    const want = codeText('en', 'mcp_server.port_in_use', { port: '7731' });
    await waitFor(() => expect(text(one('settings-mcp-status-error', group))).toBe(want));
    await pushStatus(mcpStatus());
    await waitFor(() => expect(one('settings-mcp-status-error', group)).toBeNull());
  });

  it('ac29_g_token_unavailable_disables_the_switch', async () => {
    const group = await openMcpSettings({ status: errorStatus('mcp_server.token_unavailable') });
    await waitFor(() => expect(text(one('settings-mcp-status-error', group))).toBe(codeText('en', 'mcp_server.token_unavailable')));
    const el = await find('settings-mcp-switch', group);
    expect(isDisabled(el) || isDisabled(switchOf(el))).toBe(true);
  });
});
