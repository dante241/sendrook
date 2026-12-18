// Helpers of the agent acceptance files, over the assistant helpers of `../m12a` and the MCP server helpers
// of `../m12b`. The Agent Fixture GUI as mocked IPC: `ai_prepare` answers P1 (the agent preview with a
// conversation id) when the ask has `agent: true` and the one-shot assistant preview otherwise; `ai_send` stays pending
// until a test ends its stream (`done`, `failed`, `cancelled`, `awaiting_continue`) or rejects with a queued
// error; `ai_cancel` runs `agent.onCancel`; `ai_continue` answers P2′ and `ai_conversation_end` `true`.
// Tool events carry the real result shapes of the Toolbox (`{code, args, message}`). The new chip, steps
// and card load when a test runs, so these files compile before they exist. Lookups use `data-testid`,
// `data-*`, role and Fluent text only.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { expect } from 'vitest';
import { bootWorkspace, defaultRequests, emitEvent, errorInfo, type Json } from '../harness';
import {
  POST_JSON,
  ai,
  anthropicAi,
  anthropicPreview,
  arg,
  callCount,
  closeAll as closeM12a,
  controlOf,
  find,
  load,
  one,
  openMain,
  openPanel,
  postJson,
  resetAi,
  settle,
  text,
  typeInto,
} from '../m12a/helpers';
import { ASK, mcpHandlers, resetMcp, settingsWithMcp, type McpBackend } from '../m12b/helpers';

export { emitEvent, errorInfo, type Json };
export {
  POST_JSON,
  anthropicPreview,
  arg,
  byTestId,
  callCount,
  callsOf,
  codeText,
  find,
  isDisabled,
  lastCall,
  load,
  one,
  openPanel,
  order,
  settle,
  text,
  toggleShortcut,
  tr,
} from '../m12a/helpers';
export { ASK, activityRow, mcp, mcpStatus, pushAsk, resetMcp } from '../m12b/helpers';

type Handler = (args: Json) => unknown;

// ---------------------------------------------------------------- previews

export const CONV = '0123456789abcdef0123456789abcdef';
export const AGENT_QUESTION = 'find the login request and try it';
export const WORKSPACE = '/Users/me/Shop';

export const NODES = '{"nodes":[{"id":"r1","name":"Login"}]}';
export const LOGIN = '{"name":"Login","method":"POST","url":"https://api.example.com/login"}';

/** P1: the first agent preview (round 1). */
export const P1: Json = {
  preview_id: 'pv-1',
  provider: 'anthropic',
  model: 'm1',
  endpoint: 'https://api.anthropic.com/v1/messages',
  headers: [['x-api-key', '***']],
  context_text: '',
  body_text: '{"model":"m1","messages":[{"role":"user","content":"find the login request and try it"}],"tools":[]}',
  masked_count: 0,
  bytes: 512,
  conversation_id: CONV,
  round: 1,
  appended_text: `\n\nQuestion: ${AGENT_QUESTION}`,
};

/** P2: the preview of round 2, carried by `awaiting_continue`. */
export const P2: Json = {
  ...P1,
  preview_id: 'pv-2',
  round: 2,
  appended_text: `list_collections: ${NODES}`,
  body_text: `{"model":"m1","messages":[{"role":"user","content":"round 2"},{"role":"user","content":"list_collections: ${NODES.replace(/"/g, '\\"')}"}],"tools":[]}`,
};

/** P2′: what `ai_continue` rebuilds after P2 expired. */
export const P2B: Json = { ...P2, preview_id: 'pv-2b', appended_text: `list_collections: ${NODES}\n(rebuilt)` };

// ---------------------------------------------------------------- events

export function toolCall(callId: string, tool: string, args: Json = { workspace: WORKSPACE }): Json {
  return { type: 'tool_call', call_id: callId, tool, args: typeof args === 'string' ? args : JSON.stringify(args) };
}

export function toolResult(callId: string, tool: string, outcome: string, detail: string, patch: Json = {}): Json {
  return { type: 'tool_result', call_id: callId, tool, outcome, code: null, status: null, detail, ...patch };
}

export const C1_CALL = toolCall('c1', 'list_collections');
export const C1_OK = toolResult('c1', 'list_collections', 'ok', NODES);
export const C2_CALL = toolCall('c2', 'get_request', { workspace: WORKSPACE, request_id: 'r1' });
export const C2_OK = toolResult('c2', 'get_request', 'ok', LOGIN);
export const C3_CALL = toolCall('c3', 'send_request', { workspace: WORKSPACE, request_id: 'r1' });
export const C3_OK = toolResult('c3', 'send_request', 'ok', '{"status":200,"body":"{\\"ok\\":true}"}', { status: 200 });

const toolbox = (code: string, args: Json): string => JSON.stringify({ code, args, message: '…' });

export const C3_TIMEOUT = toolResult('c3', 'send_request', 'timeout', toolbox('mcp_server.permission_timeout', { request: 'Login', seconds: '45' }), {
  code: 'mcp_server.permission_timeout',
});
export const C3_DENIED = toolResult('c3', 'send_request', 'denied', toolbox('mcp_server.permission_denied', { request: 'Login' }), {
  code: 'mcp_server.permission_denied',
});
export const C3_BUSY = toolResult('c3', 'send_request', 'error', toolbox('mcp_server.busy', {}), { code: 'mcp_server.busy' });
export const C3_CANCELLED = toolResult('c3', 'send_request', 'cancelled', '{"code":"cancelled"}', { code: 'cancelled' });
export const UNKNOWN_CALL = toolCall('c4', 'drop_db', {});
export const UNKNOWN = toolResult('c4', 'drop_db', 'error', '{"code":"unknown_tool","tool":"drop_db"}', { code: 'unknown_tool' });
export const INVALID_CALL = toolCall('c5', 'get_request', { workspace: WORKSPACE });
export const INVALID = toolResult('c5', 'get_request', 'error', '{"code":"invalid_params","message":"bad"}', { code: 'invalid_params' });

/** The McpAsk sample of the agent: the MCP server ask sample, from the in-app assistant. */
export const ASK_AGENT: Json = { ...ASK, client: 'Sendrook Assistant', in_app: true };

// ---------------------------------------------------------------- fake backend

interface LiveSend {
  streamId: string;
  previewId: string;
  resolve: () => void;
}

export interface AgentBackend {
  /** What `ai_prepare` answers to an ask with `agent: true` (an `ErrorInfo` is thrown). */
  preview: Json;
  /** What `ai_continue` answers (an `ErrorInfo` is thrown). */
  continued: Json;
  /** Errors the next `ai_send` calls reject with, oldest first. */
  sendErrors: Json[];
  /** What happens after `ai_cancel` of the live stream (default: a `cancelled` end). */
  onCancel: () => Promise<void>;
}

export const agent: AgentBackend = freshAgent();

function freshAgent(): AgentBackend {
  return { preview: P1, continued: P2B, sendErrors: [], onCancel: () => end({ type: 'cancelled', text: '' }) };
}

let live: LiveSend | null = null;

const isError = (v: Json): boolean => v !== null && typeof v === 'object' && typeof v.code === 'string' && 'detail' in v;
const answer = (v: Json): Json => {
  if (isError(v)) throw v;
  return v;
};

/** The agent commands; `ai_prepare` keeps the one-shot assistant preview for an ask without `agent`. */
export function agentHandlers(): Record<string, Handler> {
  return {
    ai_prepare: (a) => answer(arg(a, 'ask')?.agent === true ? agent.preview : anthropicPreview()),
    ai_send: (a) => {
      const err = agent.sendErrors.shift();
      if (err) return Promise.reject(err);
      return new Promise<null>((resolve) => {
        live = { streamId: String(arg(a, 'stream_id')), previewId: String(arg(a, 'preview_id')), resolve: () => resolve(null) };
      });
    },
    ai_cancel: (a) => {
      const hit = live?.streamId === String(arg(a, 'stream_id'));
      if (hit) queueMicrotask(() => void agent.onCancel());
      return hit;
    },
    ai_continue: () => answer(agent.continued),
    ai_conversation_end: () => true,
  };
}

/** Boots the main window (Claude, `Post JSON` answered) with the agent and MCP fixtures. */
export async function openAgentMain(handlers: Record<string, Handler> = {}): Promise<void> {
  Object.assign(agent, freshAgent());
  live = null;
  resetMcp();
  await openMain({ handlers: { ...mcpHandlers(), ...agentHandlers(), ...handlers } });
}

/** Boots the main window in `language` with the MCP fixture (`mcpPatch` applied; no `order` log). */
export async function openMcpMainIn(language: string, mcpPatch: Partial<McpBackend> = {}): Promise<void> {
  resetMcp(mcpPatch);
  resetAi({ settings: { ...settingsWithMcp(anthropicAi()), language } });
  const requests = { ...defaultRequests(), [POST_JSON]: postJson() };
  await bootWorkspace({ requests, settings: ai.settings, handlers: { ...agentHandlers(), ...mcpHandlers() } });
}

/** Unmounts and resets (an `afterEach`). */
export async function closeAll(): Promise<void> {
  live = null;
  await closeM12a();
}

// ---------------------------------------------------------------- stream

/** The stream id of the pending `ai_send`. */
export async function streamId(): Promise<string> {
  return waitFor(() => {
    if (!live) throw new Error('ai_send not pending');
    return live.streamId;
  });
}

/** The preview id of the pending `ai_send`. */
export async function sentPreviewId(): Promise<string> {
  await streamId();
  return live?.previewId ?? '';
}

/** A non-ending event on the pending stream. */
export async function emit(event: Json): Promise<void> {
  await emitEvent(`ai://${await streamId()}`, event);
  await settle();
}

export async function delta(textIn: string): Promise<void> {
  await emit({ type: 'delta', text: textIn });
}

/** An ending event on the pending stream; `ai_send` resolves after it. */
export async function end(event: Json): Promise<void> {
  const l = live;
  if (!l) return;
  await emitEvent(`ai://${l.streamId}`, event);
  live = null;
  l.resolve();
  await settle();
}

export async function awaitingContinue(next: Json = P2): Promise<void> {
  await streamId();
  await end({ type: 'awaiting_continue', next });
}

export async function done(textOut = 'Login returned 200.'): Promise<void> {
  await streamId();
  await end({ type: 'done', result: { text: textOut, segments: [{ type: 'text', text: textOut }], warnings: [] } });
}

export async function failed(error: Json): Promise<void> {
  await streamId();
  await end({ type: 'failed', error });
}

// ---------------------------------------------------------------- panel

/** The element carrying `aria-pressed` of the Agent chip (itself or inside it). */
export function chipButton(el: HTMLElement): HTMLElement {
  const b = el.hasAttribute('aria-pressed') ? el : el.querySelector<HTMLElement>('[aria-pressed]');
  if (!b) throw new Error('assistant-agent has no aria-pressed');
  return b;
}

export async function pressed(): Promise<string | null> {
  return chipButton(await find('assistant-agent')).getAttribute('aria-pressed');
}

/** Turns Agent on (or off) with the chip. */
export async function setAgent(on = true): Promise<void> {
  const chip = chipButton(await find('assistant-agent'));
  if ((chip.getAttribute('aria-pressed') === 'true') !== on) await fireEvent.click(chip);
  await waitFor(() => expect(chipButton(one('assistant-agent') as HTMLElement).getAttribute('aria-pressed')).toBe(String(on)));
}

/** Types `question` and presses Review and Send; waits for the `n`th `ai_prepare` and the preview. */
export async function ask(question = AGENT_QUESTION): Promise<void> {
  const before = callCount('ai_prepare');
  await typeInto(controlOf(await find('assistant-question'), 'input, textarea'), question);
  await fireEvent.click(await find('assistant-review'));
  await waitFor(() => expect(callCount('ai_prepare')).toBe(before + 1));
  await settle();
}

/** Presses Send under the first-round preview and waits for `ai_send`. */
export async function sendFirst(): Promise<string> {
  await fireEvent.click(await find('assistant-send'));
  return streamId();
}

/** Boots, opens the panel, turns Agent on, asks and sends P1: the stream of round 1 is live. */
export async function agentStreaming(): Promise<string> {
  await openAgentMain();
  await openPanel();
  await setAgent(true);
  await ask();
  return sendFirst();
}

/** Round 1 runs `list_collections` and ends waiting for Continue with P2: the card shows. */
export async function agentAwaiting(): Promise<HTMLElement> {
  await agentStreaming();
  await delta('Looking.');
  await emit(C1_CALL);
  await emit(C1_OK);
  await awaitingContinue(P2);
  return find('assistant-agent-review');
}

// ---------------------------------------------------------------- steps

export function steps(root: ParentNode = document): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>('[data-testid="assistant-agent-step"]'));
}

/** The last step row of `tool`. */
export async function step(tool: string): Promise<HTMLElement> {
  return waitFor(() => {
    const s = steps().filter((e) => e.dataset.tool === tool).pop();
    if (!s) throw new Error(`no ${tool} step`);
    return s;
  });
}

/** Waits until the last step of `tool` has `state`, and returns it. */
export async function stepIn(tool: string, state: string): Promise<HTMLElement> {
  await waitFor(() => {
    const s = steps().filter((e) => e.dataset.tool === tool).pop();
    expect(s?.dataset.state, `${tool} step`).toBe(state);
  });
  return step(tool);
}

/** The summary line of a step: its text without the Details disclosure. */
export function stepSummary(el: HTMLElement): string {
  const c = el.cloneNode(true) as HTMLElement;
  c.querySelectorAll('details, [data-testid="assistant-agent-step-detail"]').forEach((d) => d.remove());
  return text(c);
}

/** The store module of the panel. */
export async function assistantStore(): Promise<Json> {
  return load<Json>('lib/stores/assistant.ts');
}

/** Opens every Request details disclosure and JSON toggle; returns the texts of every request JSON. */
export async function requestJsons(root: ParentNode = document): Promise<string[]> {
  for (const d of Array.from(root.querySelectorAll<HTMLElement>('[data-testid="assistant-preview-details"]'))) {
    if (d instanceof HTMLDetailsElement && !d.open) {
      const s = d.querySelector('summary');
      if (s) await fireEvent.click(s);
      if (!d.open) {
        d.open = true;
        d.dispatchEvent(new Event('toggle'));
      }
    }
  }
  await settle();
  for (const t of Array.from(root.querySelectorAll<HTMLElement>('[data-testid="assistant-preview-json-toggle"]'))) {
    if (!t.parentElement?.querySelector('[data-testid="assistant-preview-json"]')) await fireEvent.click(t);
  }
  await settle();
  return Array.from(root.querySelectorAll<HTMLElement>('[data-testid="assistant-preview-json"]')).map((e) => e.textContent ?? '');
}
