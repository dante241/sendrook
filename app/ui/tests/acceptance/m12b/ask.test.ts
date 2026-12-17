// The permission Alert of the MCP server: what an ask shows (client, workspace, request, method badge,
// environment, unsaved mark, verbatim snippet), Deny focused and answered by Esc or click, Allow answered
// and closed, an ask the server closed vanishes unanswered, an ask waits behind an open trust Alert.
//
// | Clause  | Tests |
// | AC-28.a | ac28_a_* |
// | AC-28.b | ac28_b_* |
// | AC-28.c | ac28_c_* |
// | AC-28.d | ac28_d_* |
// | AC-28.e | ac28_e_* |
// | AC-28.f | ac28_f_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { ID, openRequest, sendActive } from '../harness';
import { bootTrust, trustAlert, trustState } from '../m5a/helpers';
import { ASK, answers, callCount, closeAll, emitEvent, find, mcpHandlers, one, openMcpMain, press, pushAsk, resetMcp, settle, text } from './helpers';

afterEach(closeAll);

/** Boots the main window and pushes the sample ask (patched). */
async function asked(patch = {}): Promise<HTMLElement> {
  await openMcpMain();
  await pushAsk({ ...ASK, ...patch });
  return find('mcp-ask-alert');
}

describe('AC-28.a content', () => {
  it('ac28_a_alert_shows_the_ask', async () => {
    const alert = await asked();
    const t = text(alert);
    for (const part of ['Claude Desktop', '/Users/me/Shop', 'Post JSON', 'POST', 'Dev']) expect(t, part).toContain(part);
    expect(text(await find('mcp-ask-unsaved', alert))).toBe('Unsaved changes');
    expect((await find('mcp-ask-snippet', alert)).textContent?.trim()).toBe(ASK.snippet);
  });
});

describe('AC-28.b deny', () => {
  it('ac28_b_deny_has_focus', async () => {
    const alert = await asked();
    const deny = await find('mcp-ask-deny', alert);
    await waitFor(() => expect(deny === document.activeElement || deny.contains(document.activeElement)).toBe(true));
  });

  it('ac28_b_escape_denies', async () => {
    await asked();
    press('Escape');
    await waitFor(() => expect(answers()).toEqual([{ id: 'a1', allow: false }]));
  });

  it('ac28_b_deny_click_denies', async () => {
    const alert = await asked();
    await fireEvent.click(await find('mcp-ask-deny', alert));
    await waitFor(() => expect(answers()).toEqual([{ id: 'a1', allow: false }]));
  });
});

describe('AC-28.c allow', () => {
  it('ac28_c_allow_answers_and_closes', async () => {
    const alert = await asked();
    await fireEvent.click(await find('mcp-ask-allow', alert));
    await waitFor(() => expect(answers()).toEqual([{ id: 'a1', allow: true }]));
    await waitFor(() => expect(one('mcp-ask-alert')).toBeNull());
  });
});

describe('AC-28.d closed by the server', () => {
  it('ac28_d_ask_closed_hides_without_answer', async () => {
    await asked();
    await emitEvent('mcp-server://ask-closed', { id: 'a1' });
    await waitFor(() => expect(one('mcp-ask-alert')).toBeNull());
    await settle(60);
    expect(callCount('mcp_server_answer')).toBe(0);
  });
});

describe('AC-28.e behind another Alert', () => {
  it('ac28_e_ask_waits_for_the_trust_alert', async () => {
    resetMcp();
    await bootTrust(trustState(), { handlers: mcpHandlers() });
    await openRequest(ID.list, true);
    await sendActive();
    const trust = await trustAlert();
    await pushAsk();
    await settle(60);
    expect(one('mcp-ask-alert')).toBeNull();
    await fireEvent.click(await find('trust-alert-deny', trust));
    await waitFor(() => expect(one('trust-alert')).toBeNull());
    expect(await find('mcp-ask-alert')).toBeTruthy();
  });
});

describe('AC-28.f saved request', () => {
  it('ac28_f_saved_request_has_no_unsaved_mark', async () => {
    const alert = await asked({ unsaved: false });
    expect(text(alert)).toContain('Post JSON');
    expect(one('mcp-ask-unsaved', alert)).toBeNull();
  });
});
