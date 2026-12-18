// The send lifecycle of the Assistant store over the IPC double: the `ai://<stream>` listener outlives an
// `ai_send` that returns before the stream's last event, a refused send with no event ends the turn failed,
// and Stop asked before the engine registered the stream still cancels it. With Agent on, the conversation
// keeps listening past tool events, carries its id to the next question, sends the Continue preview only
// when asked (rebuilding an expired one once), and Stop, New conversation and reset end it as the panel needs.

import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, emitEvent, listenerTargets, mockCommands } from '../../test/ipc-mock';
import {
  AI_ENDING_EVENTS,
  agentMode,
  continueAgent,
  conversation,
  exchange,
  LAST_EVENT_GRACE_MS,
  newConversation,
  resetAssistant,
  review,
  send,
  stepLine,
  stop,
  type AgentStep,
} from './assistant';
import { resetMcpServerStore, startMcpServerStore } from './mcp-server';

type Json = Record<string, any>;

const ASK = { request_id: null, snapshot_id: null, include_body: false, include_error: false, question: 'Why?', locale: 'en' };
const PREVIEW = {
  preview_id: 'pv-1',
  provider: 'ollama',
  model: 'llama3.2',
  endpoint: 'http://127.0.0.1:11434/api/chat',
  headers: [],
  context_text: '',
  body_text: '{}',
  masked_count: 0,
  bytes: 2,
};
const RESULT = { text: 'Hi', segments: [{ type: 'text', text: 'Hi' }], warnings: [] };

const streamOf = () => (calls('ai_send') as Json[])[0]?.streamId as string;

beforeEach(() => {
  resetAssistant();
});

afterEach(() => {
  vi.useRealTimers();
  resetAssistant();
  resetMcpServerStore();
});

async function reviewed(handlers: Json): Promise<void> {
  mockCommands({ ai_prepare: () => PREVIEW, ...handlers });
  await review(ASK);
  expect(get(exchange)?.phase).toBe('review');
}

describe('assistant send', () => {
  it('keeps listening after ai_send returns before the done event, and shows the result', async () => {
    await reviewed({ ai_send: () => null });
    await send();
    const stream = streamOf();
    expect(get(exchange)?.phase).toBe('streaming');
    expect(listenerTargets(`ai://${stream}`)).toHaveLength(1);

    await emitEvent(`ai://${stream}`, { type: 'delta', text: 'Hi' });
    await emitEvent(`ai://${stream}`, { type: 'done', result: RESULT });
    expect(get(exchange)).toMatchObject({ phase: 'done', reply: 'Hi', result: RESULT });
    expect(listenerTargets(`ai://${stream}`)).toHaveLength(0);
  });

  it('a stream with no last event after ai_send returned ends cancelled with its text once the grace passes', async () => {
    await reviewed({ ai_send: () => null });
    vi.useFakeTimers();
    await send();
    const stream = streamOf();
    await emitEvent(`ai://${stream}`, { type: 'delta', text: 'Hel' });
    vi.advanceTimersByTime(LAST_EVENT_GRACE_MS - 1);
    expect(get(exchange)?.phase).toBe('streaming');
    vi.advanceTimersByTime(1);
    expect(get(exchange)).toMatchObject({ phase: 'cancelled', reply: 'Hel' });
    expect(listenerTargets(`ai://${stream}`)).toHaveLength(0);
  });

  it('ai_send refused with no event ends the turn failed with its error', async () => {
    await reviewed({
      ai_send: () => {
        throw { code: 'ai.busy', message: 'busy', detail: {} };
      },
    });
    await send();
    expect(get(exchange)).toMatchObject({ phase: 'failed', error: { code: 'ai.busy' } });
    expect(listenerTargets(`ai://${streamOf()}`)).toHaveLength(0);
  });

  it('Stop before ai_send was called sends nothing and ends the turn cancelled', async () => {
    await reviewed({ ai_send: () => null, ai_cancel: () => true });
    const sending = send();
    expect(get(exchange)?.phase).toBe('streaming');
    await stop();
    await sending;
    expect(calls('ai_send')).toEqual([]);
    expect(calls('ai_cancel')).toEqual([]);
    expect(get(exchange)?.phase).toBe('cancelled');
  });

  it('Stop before the engine registered the stream asks again until it is cancelled', async () => {
    let registered = false;
    let finish: (() => void) | null = null;
    await reviewed({
      ai_send: () => new Promise<null>((resolve) => (finish = () => resolve(null))),
      ai_cancel: () => registered,
    });
    void send();
    await vi.waitFor(() => expect(calls('ai_send')).toHaveLength(1));
    const stream = streamOf();
    const stopping = stop();
    await vi.waitFor(() => expect(calls('ai_cancel').length).toBeGreaterThan(0));
    registered = true;
    await stopping;
    expect((calls('ai_cancel') as Json[]).at(-1)).toEqual({ streamId: stream });
    expect(calls('ai_cancel').length).toBeGreaterThan(1);
    await emitEvent(`ai://${stream}`, { type: 'cancelled', text: '' });
    finish!();
    expect(get(exchange)?.phase).toBe('cancelled');
  });
});

const CONV = '0123456789abcdef0123456789abcdef';
const P1 = { ...PREVIEW, conversation_id: CONV, round: 1, appended_text: 'Question: find login' };
const P2 = { ...P1, preview_id: 'pv-2', round: 2, appended_text: 'list_collections: {}' };
const P2B = { ...P2, preview_id: 'pv-2b' };
const ASK_ID = 'ask-1';
const inAppAsk = (inApp: boolean): Json => ({
  id: ASK_ID,
  client: 'Sendrook Assistant',
  workspace: '/w',
  request_name: 'Login',
  method: 'POST',
  kind: 'http',
  environment: null,
  snippet: 'curl x',
  unsaved: false,
  in_app: inApp,
});

const flush = () => new Promise((r) => setTimeout(r, 0));
const lastAsk = () => (calls('ai_prepare') as Json[]).at(-1)?.ask as Json;
const lastStream = () => (calls('ai_send') as Json[]).at(-1)?.streamId as string;
const toAi = (event: Json) => emitEvent(`ai://${lastStream()}`, event);
const lastStep = () => get(conversation).turns.at(-1)?.steps.at(-1);

/** Agent on, the question reviewed and sent: round 1 streams. Handlers override the agent doubles. */
async function agentStreaming(handlers: Json = {}): Promise<void> {
  mockCommands({
    ai_prepare: () => P1,
    ai_send: () => null,
    ai_cancel: () => true,
    ai_continue: () => P2B,
    ai_conversation_end: () => true,
    ...handlers,
  });
  agentMode.set(true);
  await review({ ...ASK, question: 'find login' });
  expect(get(conversation).phase).toBe('review');
  await send();
  expect(get(conversation).phase).toBe('streaming');
}

/** Round 1 ran `list_collections` and ended waiting for Continue with P2. */
async function agentAwaiting(handlers: Json = {}): Promise<void> {
  await agentStreaming(handlers);
  await toAi({ type: 'tool_call', call_id: 'c1', tool: 'list_collections', args: '{"workspace":"/w"}' });
  await toAi({ type: 'tool_result', call_id: 'c1', tool: 'list_collections', outcome: 'ok', code: null, status: null, detail: '{}' });
  await toAi({ type: 'awaiting_continue', next: P2 });
  expect(get(conversation)).toMatchObject({ phase: 'awaiting_continue', pending: P2 });
}

const step = (patch: Partial<AgentStep>): AgentStep => ({
  callId: 'c',
  tool: 'send_request',
  args: '{}',
  state: 'ok',
  code: null,
  status: null,
  detail: null,
  ...patch,
});

describe('assistant agent conversation', () => {
  it('ac32_a_ending_events_release_the_listener_and_tool_events_do_not', async () => {
    expect([...AI_ENDING_EVENTS]).toEqual(['done', 'failed', 'cancelled', 'awaiting_continue']);
    await agentStreaming();
    const stream = lastStream();
    await toAi({ type: 'delta', text: 'Looking.' });
    await toAi({ type: 'tool_call', call_id: 'c1', tool: 'list_collections', args: '{"workspace":"/w"}' });
    await toAi({ type: 'tool_result', call_id: 'c1', tool: 'list_collections', outcome: 'ok', code: null, status: null, detail: '{}' });
    expect(listenerTargets(`ai://${stream}`)).toHaveLength(1);
    await toAi({ type: 'delta', text: ' Found.' });
    expect(get(conversation).turns[0]).toMatchObject({ question: 'find login', reply: 'Looking. Found.', sentPreview: P1 });
    expect(lastStep()).toMatchObject({ callId: 'c1', state: 'ok', detail: '{}' });
    await toAi({ type: 'awaiting_continue', next: P2 });
    expect(listenerTargets(`ai://${stream}`)).toHaveLength(0);
  });

  it('ac31_c_agent_asks_as_agent_and_the_next_question_carries_the_conversation_id', async () => {
    await agentStreaming();
    expect(lastAsk()).toMatchObject({ agent: true, conversation_id: null });
    await toAi({ type: 'done', result: RESULT });
    expect(get(conversation).phase).toBe('done');
    await review({ ...ASK, question: 'and logout' });
    expect(lastAsk()).toMatchObject({ agent: true, conversation_id: CONV });
  });

  it('ac39_a_agent_off_asks_the_m12a_way_and_leaves_the_conversation_alone', async () => {
    await agentAwaiting();
    agentMode.set(false);
    await review(ASK);
    expect(lastAsk()).toMatchObject({ agent: false, conversation_id: null });
    expect(get(exchange)?.phase).toBe('review');
    expect(get(conversation)).toMatchObject({ id: CONV, phase: 'awaiting_continue', pending: P2 });
  });

  it('ac33_b_continue_sends_the_carried_preview_only_when_asked_on_a_listened_stream', async () => {
    let listenedFirst = false;
    await agentAwaiting({
      ai_send: (a: Json) => {
        listenedFirst = listenerTargets(`ai://${a.streamId}`).length === 1;
        return null;
      },
    });
    await flush();
    expect(calls('ai_send')).toHaveLength(1);
    await continueAgent();
    expect(calls('ai_send')).toHaveLength(2);
    expect((calls('ai_send') as Json[])[1]).toEqual({ previewId: 'pv-2', streamId: lastStream() });
    expect(listenedFirst).toBe(true);
    expect(get(conversation)).toMatchObject({ phase: 'streaming', pending: null });
    expect(get(conversation).turns.map((t) => [t.question, t.sentPreview.preview_id])).toEqual([
      ['find login', 'pv-1'],
      [null, 'pv-2'],
    ]);
  });

  it('ac33_c_an_expired_continue_preview_is_rebuilt_once', async () => {
    await agentAwaiting();
    mockCommands({
      ai_send: () => {
        throw { code: 'ai.preview_expired', message: 'expired', detail: {} };
      },
      ai_continue: () => P2B,
    });
    await continueAgent();
    await vi.waitFor(() => expect(get(conversation).phase).toBe('awaiting_continue'));
    expect(calls('ai_continue')).toEqual([{ conversationId: CONV }]);
    expect(get(conversation)).toMatchObject({ pending: P2B, error: null });
    expect(get(conversation).turns).toHaveLength(1);
  });

  it('ac34_a_stop_cancels_a_stream_and_drops_a_waiting_card_keeping_the_id', async () => {
    await agentStreaming();
    await stop();
    expect(calls('ai_cancel')).toEqual([{ streamId: lastStream() }]);
    await toAi({ type: 'cancelled', text: '' });
    expect(get(conversation).phase).toBe('cancelled');

    resetAssistant();
    await agentAwaiting();
    await stop();
    expect(get(conversation)).toMatchObject({ id: CONV, pending: null });
    expect(calls('ai_send')).toHaveLength(1);
    expect(calls('ai_cancel')).toEqual([]);
    await review({ ...ASK, question: 'try logout' });
    expect(lastAsk().conversation_id).toBe(CONV);
  });

  it('ac34_b_new_conversation_ends_it_and_the_next_question_starts_another', async () => {
    await agentAwaiting();
    await stop();
    await newConversation();
    expect(calls('ai_conversation_end')).toEqual([{ conversationId: CONV }]);
    expect(get(conversation)).toMatchObject({ id: null, turns: [], pending: null });
    await review({ ...ASK, question: 'again' });
    expect(lastAsk().conversation_id).toBeNull();
  });

  it('ac34_d_reset_clears_the_conversation_and_turns_agent_off', async () => {
    await agentAwaiting();
    resetAssistant();
    expect(get(agentMode)).toBe(false);
    expect(get(conversation)).toMatchObject({ id: null, turns: [], pending: null, phase: 'idle' });
    expect(calls('ai_conversation_end')).toEqual([]);
  });

  it('ac32_e_an_in_app_ask_marks_the_running_send_and_an_outside_one_does_not', async () => {
    await agentStreaming({ mcp_server_status: () => null, mcp_server_activity: () => [], mcp_server_answer: () => null });
    startMcpServerStore();
    await flush();
    await toAi({ type: 'tool_call', call_id: 'c3', tool: 'send_request', args: '{"request_id":"r1"}' });
    await emitEvent('mcp-server://ask', inAppAsk(false));
    expect(lastStep()?.state).toBe('running');
    await emitEvent('mcp-server://ask-closed', { id: ASK_ID });
    await emitEvent('mcp-server://ask', inAppAsk(true));
    expect(lastStep()?.state).toBe('waiting_allow');
    await emitEvent('mcp-server://ask-closed', { id: ASK_ID });
    expect(lastStep()?.state).toBe('running');
    await toAi({ type: 'tool_result', call_id: 'c3', tool: 'send_request', outcome: 'timeout', code: 'mcp_server.permission_timeout', status: null, detail: '{}' });
    expect(lastStep()).toMatchObject({ state: 'failed', code: 'mcp_server.permission_timeout' });
  });

  it('ac32_e_a_send_called_while_an_in_app_ask_is_open_starts_waiting_for_allow', async () => {
    await agentStreaming({ mcp_server_status: () => null, mcp_server_activity: () => [], mcp_server_answer: () => null });
    startMcpServerStore();
    await flush();
    await emitEvent('mcp-server://ask', inAppAsk(true));
    await toAi({ type: 'tool_call', call_id: 'c2', tool: 'get_request', args: '{"request_id":"r1"}' });
    expect(lastStep()?.state).toBe('running');
    await toAi({ type: 'tool_call', call_id: 'c3', tool: 'send_request', args: '{"request_id":"r1"}' });
    expect(lastStep()?.state).toBe('waiting_allow');
  });

  it('ac32_d_step_lines_read_error_args_from_detail_args_and_fall_back_to_scalars', () => {
    const timeout = step({
      state: 'failed',
      code: 'mcp_server.permission_timeout',
      detail: JSON.stringify({ code: 'mcp_server.permission_timeout', args: { request: 'Login', seconds: '45' }, message: '…' }),
    });
    expect(stepLine(timeout, [timeout])).toEqual({ code: 'mcp_server.permission_timeout', args: { request: 'Login', seconds: '45' } });
    const limit = step({ state: 'failed', code: 'ai.tool_calls_limit', detail: '{"code":"ai.tool_calls_limit","max":4}' });
    expect(stepLine(limit, [limit])).toEqual({ code: 'ai.tool_calls_limit', args: { code: 'ai.tool_calls_limit', max: '4' } });
    const unknown = step({ tool: 'drop_db', state: 'failed', code: 'unknown_tool', detail: '{"code":"unknown_tool","tool":"drop_db"}' });
    expect(stepLine(unknown, [unknown])).toMatchObject({ key: 'assistant-agent-step-unknown_tool', args: { tool: 'drop_db' } });
    expect(stepLine(step({ state: 'denied' }), [])).toEqual({ key: 'assistant-agent-step-denied', args: {} });
  });

  it('ac32_c_step_lines_name_the_workspace_folder_and_the_request_read_before', () => {
    const list = step({ tool: 'list_collections', args: '{"workspace":"/Users/me/Shop"}' });
    expect(stepLine(list, [list])).toEqual({ key: 'assistant-agent-step-list_collections', args: { workspace: 'Shop' } });
    const lone = step({ args: '{"workspace":"/w","request_id":"r9"}', status: 200 });
    expect(stepLine(lone, [lone]).args).toEqual({ workspace: 'w', request: 'r9', status: '200' });
    const read = step({ tool: 'get_request', args: '{"request_id":"r1"}', detail: '{"method":"POST","name":"Login"}' });
    const sent = step({ args: '{"request_id":"r1"}', status: 200 });
    expect(stepLine(read, [read, sent])).toEqual({ key: 'assistant-agent-step-get_request', args: { request: 'POST Login' } });
    expect(stepLine(sent, [read, sent])).toEqual({ key: 'assistant-agent-step-send_request', args: { request: 'POST Login', status: '200' } });
  });
});
