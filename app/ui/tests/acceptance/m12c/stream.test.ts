// The agent stream: the listener lets go only on an ending event (`done`, `failed`, `cancelled`,
// `awaiting_continue`), so deltas after tool events still land. Each tool call is one step row with
// `data-tool`, `data-state`, `data-code` and a translated summary (workspace folder, `<method> <name>` of the
// matching `get_request`, the status); failed results read their args from `detail.args`; an in-app ask
// while `send_request` runs shows "Waiting for your answer…"; Details holds the result as text. Denied and
// timed-out sends are step states, never the panel error.
//
// | Topic                  | Tests     |
// | ending events          | ac32_a_* |
// | steps                  | ac32_b_* |
// | request names          | ac32_c_* |
// | failed outcomes        | ac32_d_* |
// | waiting for Allow      | ac32_e_* |
// | details                | ac32_f_* |
// | no panel error         | ac32_g_* |
// | synthetic results      | ac32_h_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  ASK,
  ASK_AGENT,
  C1_CALL,
  C1_OK,
  C2_CALL,
  C2_OK,
  C3_BUSY,
  C3_CALL,
  C3_CANCELLED,
  C3_DENIED,
  C3_OK,
  C3_TIMEOUT,
  INVALID,
  INVALID_CALL,
  P2,
  UNKNOWN,
  UNKNOWN_CALL,
  WORKSPACE,
  agentStreaming,
  assistantStore,
  awaitingContinue,
  callCount,
  closeAll,
  codeText,
  delta,
  emit,
  find,
  one,
  pushAsk,
  settle,
  step,
  stepIn,
  stepSummary,
  text,
  toolCall,
  toolResult,
  tr,
} from './helpers';

afterEach(closeAll);

describe('AC-32.a ending events', () => {
  it('ac32_a_ending_events_are_exported', async () => {
    const store = await assistantStore();
    expect([...store.AI_ENDING_EVENTS]).toEqual(['done', 'failed', 'cancelled', 'awaiting_continue']);
  });

  it('ac32_a_delta_after_tool_events_still_lands', async () => {
    await agentStreaming();
    await delta('Looking.');
    await emit(C1_CALL);
    await emit(C1_OK);
    await delta(' Found Login.');
    await waitFor(() => expect(text(one('assistant-bubble-reply'))).toContain('Found Login.'));
  });
});

describe('AC-32.b steps', () => {
  it('ac32_b_list_workspaces_ok', async () => {
    await agentStreaming();
    await emit(toolCall('c0', 'list_workspaces', {}));
    await emit(toolResult('c0', 'list_workspaces', 'ok', '{"workspaces":[]}'));
    const s = await stepIn('list_workspaces', 'ok');
    expect(stepSummary(s)).toContain('Listed workspaces');
  });

  it('ac32_b_running_then_ok_with_the_workspace_folder', async () => {
    await agentStreaming();
    await emit(C1_CALL);
    const running = await stepIn('list_collections', 'running');
    expect(stepSummary(running)).toContain('Working…');
    expect(stepSummary(running)).toContain(tr('en', 'assistant-agent-step-running'));
    await emit(C1_OK);
    const ok = await stepIn('list_collections', 'ok');
    expect(stepSummary(ok)).toContain('Listed requests in Shop');
    expect(stepSummary(ok)).not.toContain(WORKSPACE);
  });
});

describe('AC-32.c request names', () => {
  it('ac32_c_send_without_get_request_uses_the_request_id', async () => {
    await agentStreaming();
    await emit(toolCall('c3', 'send_request', { workspace: WORKSPACE, request_id: 'r9' }));
    await emit(toolResult('c3', 'send_request', 'ok', '{"status":200}', { status: 200 }));
    const s = await stepIn('send_request', 'ok');
    expect(stepSummary(s)).toContain('Sent r9 → 200');
  });

  it('ac32_c_get_then_send_uses_method_and_name', async () => {
    await agentStreaming();
    await emit(C2_CALL);
    await emit(C2_OK);
    expect(stepSummary(await stepIn('get_request', 'ok'))).toContain('Read POST Login');
    await emit(C3_CALL);
    await emit(C3_OK);
    expect(stepSummary(await stepIn('send_request', 'ok'))).toContain('Sent POST Login → 200');
  });

  it('ac32_c_get_in_one_round_and_send_in_the_next_uses_method_and_name', async () => {
    await agentStreaming();
    await emit(C2_CALL);
    await emit(C2_OK);
    expect(stepSummary(await stepIn('get_request', 'ok'))).toContain('Read POST Login');
    await awaitingContinue(P2);
    await fireEvent.click(await find('assistant-agent-continue'));
    await waitFor(() => expect(callCount('ai_send')).toBe(2));
    await emit(C3_CALL);
    await emit(C3_OK);
    expect(stepSummary(await stepIn('send_request', 'ok'))).toContain('Sent POST Login → 200');
  });
});

describe('AC-32.d failed outcomes', () => {
  it('ac32_d_timeout_is_failed_with_the_code_sentence', async () => {
    await agentStreaming();
    await emit(C3_CALL);
    await emit(C3_TIMEOUT);
    const s = await stepIn('send_request', 'failed');
    expect(s.dataset.code).toBe('mcp_server.permission_timeout');
    expect(stepSummary(s)).toContain('Nobody answered the request to send Login within 45 seconds.');
    expect(stepSummary(s)).toContain(codeText('en', 'mcp_server.permission_timeout', { request: 'Login', seconds: '45' }));
  });

  it('ac32_d_denied_says_denied_by_you', async () => {
    await agentStreaming();
    await emit(C3_CALL);
    await emit(C3_DENIED);
    const s = await stepIn('send_request', 'denied');
    expect(s.dataset.code).toBe('mcp_server.permission_denied');
    expect(stepSummary(s)).toContain('Denied by you');
  });

  it('ac32_d_cancelled_says_stopped', async () => {
    await agentStreaming();
    await emit(C3_CALL);
    await emit(C3_CANCELLED);
    expect(stepSummary(await stepIn('send_request', 'cancelled'))).toContain('Stopped');
  });

  it('ac32_d_busy_is_failed_with_the_code_sentence', async () => {
    await agentStreaming();
    await emit(C3_CALL);
    await emit(C3_BUSY);
    const s = await stepIn('send_request', 'failed');
    expect(s.dataset.code).toBe('mcp_server.busy');
    expect(stepSummary(s)).toContain(codeText('en', 'mcp_server.busy'));
  });
});

describe('AC-32.e waiting for Allow', () => {
  it('ac32_e_in_app_ask_marks_the_running_send', async () => {
    await agentStreaming();
    await emit(C3_CALL);
    await stepIn('send_request', 'running');
    await pushAsk(ASK_AGENT);
    const s = await stepIn('send_request', 'waiting_allow');
    expect(stepSummary(s)).toContain('Waiting for your answer…');
  });

  it('ac32_e_outside_ask_leaves_the_step_alone', async () => {
    await agentStreaming();
    await emit(C3_CALL);
    await stepIn('send_request', 'running');
    await pushAsk({ ...ASK, in_app: false });
    await settle(60);
    expect((await step('send_request')).dataset.state).toBe('running');
  });
});

describe('AC-32.f details', () => {
  it('ac32_f_details_hold_the_detail_as_text', async () => {
    await agentStreaming();
    await emit(C1_CALL);
    await emit(toolResult('c1', 'list_collections', 'ok', '<b>x</b>'));
    const s = await stepIn('list_collections', 'ok');
    const details = s.querySelector('details');
    const summary = details?.querySelector('summary');
    if (summary) {
      expect(text(summary)).toBe('Details');
      await fireEvent.click(summary);
    }
    const d = await find('assistant-agent-step-detail', s);
    expect(d.textContent).toBe('<b>x</b>');
    expect(d.querySelector('b')).toBeNull();
  });
});

describe('AC-32.g no panel error', () => {
  it('ac32_g_denied_and_timeout_show_no_panel_error', async () => {
    await agentStreaming();
    await emit(C3_CALL);
    await emit(C3_DENIED);
    await emit(toolCall('c6', 'send_request', { workspace: WORKSPACE, request_id: 'r1' }));
    await emit({ ...C3_TIMEOUT, call_id: 'c6' });
    await awaitingContinue();
    await find('assistant-agent-review');
    await settle(60);
    expect(one('assistant-error')).toBeNull();
  });
});

describe('AC-32.h synthetic results', () => {
  it('ac32_h_unknown_tool_has_its_own_sentence', async () => {
    await agentStreaming();
    await emit(UNKNOWN_CALL);
    await emit(UNKNOWN);
    const s = await stepIn('drop_db', 'failed');
    expect(stepSummary(s)).toContain('Unknown tool drop_db');
    expect(stepSummary(s)).not.toContain('unknown_tool');
  });

  it('ac32_h_invalid_params_has_its_own_sentence', async () => {
    await agentStreaming();
    await emit(INVALID_CALL);
    await emit(INVALID);
    const s = await stepIn('get_request', 'failed');
    expect(stepSummary(s)).toContain('The tool input was not valid: bad');
    expect(stepSummary(s)).not.toContain('invalid_params');
  });
});
