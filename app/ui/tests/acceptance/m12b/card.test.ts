// The MCP server card in the assistant panel footer: present whatever the provider state, its address and
// switch, the state and hint lines for off / idle / connected / error, the switch writing
// `mcp_server.enabled` once with the current revision, the status event received while the panel is
// closed, and a switch that cannot be turned on without a keychain. Errors stay in the card (no toast).
//
// | Clause  | Tests |
// | AC-26.a | ac26_a_* |
// | AC-26.b | ac26_b_* |
// | AC-26.c | ac26_c_* |
// | AC-26.d | ac26_d_* |
// | AC-26.e | ac26_e_* |
// | AC-26.f | ac26_f_* |
// | AC-26.h | ac26_h_* |
// The responsive check of the card (vi, three widths) is a gate step, not a test here.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  ai,
  arg,
  byTestId,
  callCount,
  closeAll,
  codeText,
  errorStatus,
  find,
  isDisabled,
  lastCall,
  mcpStatus,
  one,
  openCard,
  openMcpMain,
  openPanel,
  pushStatus,
  settle,
  switchOf,
  text,
  toggleShortcut,
  tr,
} from './helpers';

afterEach(closeAll);

const noToast = () => expect(byTestId('error-card')).toHaveLength(0);

describe('AC-26.a card in the footer', () => {
  it('ac26_a_card_is_in_the_footer_with_the_assistant_off', async () => {
    await openMcpMain({ ai: null });
    const panel = await openPanel();
    const footer = await find('assistant-footer', panel);
    expect(await find('mcp-server-card', footer)).toBeTruthy();
  });

  it('ac26_a_card_is_in_the_footer_without_a_key', async () => {
    await openMcpMain({ keyState: false });
    const panel = await openPanel();
    const footer = await find('assistant-footer', panel);
    expect(await find('mcp-server-card', footer)).toBeTruthy();
  });
});

describe('AC-26.b first line', () => {
  it('ac26_b_title_address_and_switch', async () => {
    await openMcpMain();
    const card = await openCard();
    expect(text(card)).toContain('MCP server');
    expect(text(await find('mcp-server-address', card))).toBe('127.0.0.1:7731 · trusted workspaces only');
    const sw = switchOf(await find('mcp-server-switch', card));
    expect(sw.getAttribute('role')).toBe('switch');
    expect(sw.getAttribute('aria-label')).toBe('MCP server');
    expect(sw.getAttribute('aria-checked')).toBe('true');
  });

  it('ac26_b_switch_follows_disabled_setting', async () => {
    await openMcpMain({ enabled: false, status: mcpStatus({ state: 'off', addr: null, client: null }) });
    const card = await openCard();
    expect(switchOf(await find('mcp-server-switch', card)).getAttribute('aria-checked')).toBe('false');
  });
});

describe('AC-26.c state and hint', () => {
  it('ac26_c_off', async () => {
    await openMcpMain({ enabled: false, status: mcpStatus({ state: 'off', addr: null, client: null }) });
    const card = await openCard();
    expect(text(await find('mcp-server-state', card))).toBe('Off');
    expect(text(await find('mcp-server-hint', card))).toBe("AI apps can't reach Sendrook");
  });

  it('ac26_c_running_without_client', async () => {
    await openMcpMain({ status: mcpStatus({ client: null }) });
    const card = await openCard();
    expect(text(await find('mcp-server-state', card))).toBe('No client connected');
    expect(text(await find('mcp-server-hint', card))).toBe('Asks you before it sends any request');
  });

  it('ac26_c_running_with_claude_desktop', async () => {
    await openMcpMain();
    const card = await openCard();
    expect(text(await find('mcp-server-state', card))).toBe('Connected: Claude Desktop');
    expect(text(await find('mcp-server-hint', card))).toBe('Asks you before it sends any request');
  });
});

describe('AC-26.d error state', () => {
  it('ac26_d_port_in_use_sentence_and_no_toast', async () => {
    await openMcpMain({ status: errorStatus('mcp_server.port_in_use', { port: '7731' }) });
    const card = await openCard();
    const want = codeText('en', 'mcp_server.port_in_use', { port: '7731' });
    expect(want).toBe('Port 7731 is already in use. Pick another port for the MCP server.');
    await waitFor(() => expect(text(one('mcp-server-state', card))).toBe(want));
    await settle(60);
    noToast();
  });
});

describe('AC-26.e switch', () => {
  it('ac26_e_switch_writes_enabled_once_with_the_revision', async () => {
    await openMcpMain();
    const card = await openCard();
    const revision = ai.revision;
    await fireEvent.click(switchOf(await find('mcp-server-switch', card)));
    await waitFor(() => expect(callCount('settings_set')).toBe(1));
    const call = lastCall('settings_set');
    expect(call.settings.mcp_server.enabled).toBe(false);
    expect(arg(call, 'expected_revision')).toBe(revision);
  });

  it('ac26_e_switch_off_to_on', async () => {
    await openMcpMain({ enabled: false, status: mcpStatus({ state: 'off', addr: null, client: null }) });
    const card = await openCard();
    await fireEvent.click(switchOf(await find('mcp-server-switch', card)));
    await waitFor(() => expect(callCount('settings_set')).toBe(1));
    expect(lastCall('settings_set').settings.mcp_server.enabled).toBe(true);
  });
});

describe('AC-26.f status while the panel is closed', () => {
  it('ac26_f_status_event_while_closed_shows_on_reopen', async () => {
    await openMcpMain();
    await openCard();
    toggleShortcut();
    await waitFor(() => expect(one('mcp-server-card')).toBeNull());
    await pushStatus(mcpStatus({ client: 'Cursor' }));
    const card = await openCard();
    await waitFor(() => expect(text(one('mcp-server-state', card))).toBe('Connected: Cursor'));
    expect(tr('en', 'assistant-mcp-connected', { client: 'Cursor' })).toBe('Connected: Cursor');
  });
});

describe('AC-26.h no keychain', () => {
  it('ac26_h_token_unavailable_disables_the_switch', async () => {
    await openMcpMain({ status: errorStatus('mcp_server.token_unavailable') });
    const card = await openCard();
    await waitFor(() => expect(text(one('mcp-server-state', card))).toBe(codeText('en', 'mcp_server.token_unavailable')));
    const el = await find('mcp-server-switch', card);
    expect(isDisabled(el) || isDisabled(switchOf(el))).toBe(true);
    await fireEvent.click(switchOf(el));
    await settle(60);
    expect(callCount('settings_set')).toBe(0);
    noToast();
  });
});
