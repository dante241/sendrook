// The Assistant panel's state: whether it is open, the Explain request waiting for it, the one exchange it
// shows with Agent off (the question, the engine's preview of what will be sent, the streamed reply and the
// engine's parsed result) and, with Agent on, the conversation (its rounds, their tool steps and the preview
// waiting for Continue). Both live here, not in the panel, so closing the panel mid-stream cancels the
// stream and keeps what was received so far for when it opens again.

import { get, writable } from 'svelte/store';
import type { AiAsk_Deserialize, AiEvent_Serialize, AiPreview, AiResult_Serialize, AiToolOutcome, ErrorInfo, Id } from '../bindings';
import { errorInfo, ipc, listenWindow } from '../ipc';
import { mcpInAppAsks } from './mcp-server';
import { notify } from './notify';

/** The events that end a stream; the listener lets go on these only, never on tool events. */
export const AI_ENDING_EVENTS = ['done', 'failed', 'cancelled', 'awaiting_continue'] as const;

const ends = (event: AiEvent_Serialize): boolean => (AI_ENDING_EVENTS as readonly string[]).includes(event.type);

/** The Assistant panel is open; closed means it is not mounted at all. */
export const assistantOpen = writable(false);

/** Opens or closes the panel (the `toggle-assistant` command). */
export function toggleAssistant(): void {
  assistantOpen.update((open) => !open);
}

/** The failed response the panel is asked to explain: its request and, when it answered, its snapshot. */
export interface ExplainTarget {
  requestId: Id;
  snapshotId: Id | null;
}

/** The Explain request the panel takes (and clears) when it puts the question in the composer. */
export const explainTarget = writable<ExplainTarget | null>(null);

/** Opens the panel asking it to explain the error of request `requestId` (answered with `snapshotId`). */
export function explain(requestId: Id, snapshotId: Id | null = null): void {
  explainTarget.set({ requestId, snapshotId });
  assistantOpen.set(true);
}

/**
 * Where an exchange stands: `preparing` waits for the preview, `review` shows it with Send / Cancel,
 * `streaming` grows the reply, then it ends `done`, `failed` (prepare, send or the stream) or `cancelled`.
 */
export type Phase = 'preparing' | 'review' | 'streaming' | 'done' | 'failed' | 'cancelled';

export interface Exchange {
  ask: AiAsk_Deserialize;
  /** What the engine will send (or sent); `null` until prepared, or when preparing failed. */
  preview: AiPreview | null;
  phase: Phase;
  /** The stream of the send, once sent. */
  streamId: string | null;
  /** Reply text received so far. */
  reply: string;
  result: AiResult_Serialize | null;
  error: ErrorInfo | null;
}

export const exchange = writable<Exchange | null>(null);

/** Agent mode: questions go to the conversation, which may run workspace tools. Kept for the panel's session. */
export const agentMode = writable(false);

/** A tool call as its step row shows it. */
export type StepState = 'running' | 'waiting_allow' | 'ok' | 'failed' | 'denied' | 'cancelled';

export interface AgentStep {
  callId: string;
  tool: string;
  /** The call's input as JSON text (masked by the engine). */
  args: string;
  state: StepState;
  /** The result's code; `null` while running and for a result without one. */
  code: string | null;
  status: number | null;
  /** The result exactly as sent back to the model; `null` while running. */
  detail: string | null;
}

/** One request to the provider and what came back. */
export interface AgentTurn {
  /** The user's question; `null` for a round sent with Continue. */
  question: string | null;
  reply: string;
  result: AiResult_Serialize | null;
  steps: AgentStep[];
  /** The preview this round sent. */
  sentPreview: AiPreview;
  streamId: string;
}

/**
 * Where the conversation stands: `preparing` waits for a preview (a question's, or one rebuilt for
 * Continue), `review` shows a question's preview with Send / Cancel, `streaming` runs a round,
 * `awaiting_continue` shows the next round's preview with Continue / Stop; `idle`, `done`, `failed`,
 * `cancelled` wait for the next question.
 */
export type AgentPhase = 'idle' | 'preparing' | 'review' | 'streaming' | 'awaiting_continue' | 'done' | 'failed' | 'cancelled';

export interface Conversation {
  /** The engine's conversation; `null` until the first preview of a new conversation. */
  id: string | null;
  turns: AgentTurn[];
  /** The preview waiting for Send (`review`) or Continue (`awaiting_continue`). */
  pending: AiPreview | null;
  phase: AgentPhase;
  /** The question being prepared or reviewed. */
  ask: AiAsk_Deserialize | null;
  /** Why the last question or round failed. */
  error: ErrorInfo | null;
}

const EMPTY: Conversation = { id: null, turns: [], pending: null, phase: 'idle', ask: null, error: null };

export const conversation = writable<Conversation>(EMPTY);

/** Stops listening to the stream in flight. */
let unlisten: (() => void) | null = null;

/**
 * The send in flight: `invoked` once `ai_send` was called (before that the engine has no stream to
 * cancel), `stopped` once Stop was asked, `settled` once `ai_send` returned.
 */
let inFlight: { streamId: string; invoked: boolean; stopped: boolean; settled: boolean } | null = null;

/**
 * How long the listener waits for the stream's last event after `ai_send` returned: the command's reply
 * and the window's events travel separate paths, so the reply can arrive first.
 */
export const LAST_EVENT_GRACE_MS = 2000;
/** How often Stop asks again while the engine has not yet registered a stream that `ai_send` started. */
const CANCEL_RETRY_MS = 50;

/** Applies `change` when `streamId` (or, without one, `ask`) is still the exchange on show. */
function patch(match: (e: Exchange) => boolean, change: Partial<Exchange>): void {
  exchange.update((e) => (e && match(e) ? { ...e, ...change } : e));
}

function patchConversation(match: (c: Conversation) => boolean, change: Partial<Conversation>): void {
  conversation.update((c) => (match(c) ? { ...c, ...change } : c));
}

/** Asks the engine what `ask` would send; the preview waits for Send or Cancel. Nothing is sent. */
export async function review(ask: AiAsk_Deserialize): Promise<void> {
  if (inFlight) return;
  if (get(agentMode)) return reviewAgent(ask);
  if (get(exchange)?.phase === 'streaming') return;
  exchange.set({ ask, preview: null, phase: 'preparing', streamId: null, reply: '', result: null, error: null });
  const mine = (e: Exchange) => e.ask === ask;
  try {
    const preview = await ipc.call('ai_prepare', { ask: { conversation_id: null, agent: false, ...ask } });
    patch(mine, { preview, phase: 'review' });
  } catch (e) {
    patch(mine, { phase: 'failed', error: errorInfo(e) });
  }
}

/** The question goes to the conversation on show (a new one when it has no id yet). */
async function reviewAgent(ask: AiAsk_Deserialize): Promise<void> {
  const current = get(conversation);
  if (current.phase === 'preparing' || current.phase === 'streaming') return;
  conversation.set({ ...current, pending: null, phase: 'preparing', ask, error: null });
  const mine = (c: Conversation) => c.ask === ask && c.phase === 'preparing';
  try {
    const preview = await ipc.call('ai_prepare', { ask: { ...ask, agent: true, conversation_id: current.id } });
    patchConversation(mine, { pending: preview, phase: 'review', id: preview.conversation_id ?? current.id });
  } catch (e) {
    patchConversation(mine, { phase: 'failed', error: errorInfo(e) });
  }
}

/** Drops the preview on show without sending it. */
export function cancelReview(): void {
  if (get(agentMode)) patchConversation((c) => c.phase === 'review', { pending: null, ask: null, phase: 'idle' });
  else if (get(exchange)?.phase === 'review') exchange.set(null);
}

function onEvent(streamId: string, event: AiEvent_Serialize): void {
  const mine = (e: Exchange) => e.streamId === streamId && e.phase === 'streaming';
  if (event.type === 'delta') exchange.update((e) => (e && mine(e) ? { ...e, reply: e.reply + event.text } : e));
  else if (event.type === 'done') patch(mine, { phase: 'done', result: event.result });
  else if (event.type === 'failed') patch(mine, { phase: 'failed', error: event.error });
  else if (event.type === 'cancelled')
    exchange.update((e) => (e && mine(e) ? { ...e, phase: 'cancelled', reply: event.text || e.reply } : e));
}

/** The receiving side of one stream. */
interface Sink {
  /** The stream is still the one on show. */
  live(): boolean;
  event(event: AiEvent_Serialize): void;
  /** The stream ended without its last event: failed with `failure`, or cancelled. */
  end(failure: ErrorInfo | null): void;
}

/**
 * Sends `previewId` on a new stream. The `ai://<stream>` listener is registered before `ai_send` is called,
 * so no event is missed, and it stays until the stream's last event (`AI_ENDING_EVENTS`) arrives, even when
 * `ai_send` returns first. `ai_send` fails only before anything was sent; with no event heard, the stream
 * ends failed. Stop asked before `ai_send` was called sends nothing.
 */
async function stream(previewId: string, streamId: string, sink: Sink): Promise<void> {
  const flight = { streamId, invoked: false, stopped: false, settled: false };
  inFlight = flight;
  let heard = false;
  let grace: ReturnType<typeof setTimeout> | null = null;
  let released = false;
  const release = () => {
    if (released) return;
    released = true;
    if (grace) clearTimeout(grace);
    stopListening();
    if (unlisten === release) unlisten = null;
    if (inFlight === flight) inFlight = null;
  };
  unlisten?.();
  const stopListening = await listenWindow<AiEvent_Serialize>(`ai://${streamId}`, (event) => {
    heard = true;
    sink.event(event);
    if (ends(event)) release();
  });
  unlisten = release;
  if (flight.stopped || !sink.live()) {
    sink.end(null);
    release();
    return;
  }
  flight.invoked = true;
  let failure: ErrorInfo | null = null;
  try {
    await ipc.call('ai_send', { previewId, streamId });
  } catch (e) {
    failure = errorInfo(e);
  }
  flight.settled = true;
  if (!sink.live()) return;
  if (failure && !heard) {
    release();
    sink.end(failure);
    return;
  }
  // The last event is still on its way; a stream that never sends one keeps its text.
  grace = setTimeout(() => {
    sink.end(failure);
    release();
  }, LAST_EVENT_GRACE_MS);
}

/** Sends the reviewed preview: the exchange's, or with Agent on the conversation's question. */
export async function send(): Promise<void> {
  const c = get(conversation);
  if (get(agentMode)) {
    if (c.phase === 'review' && c.pending && c.ask) await sendRound(c.pending, c.ask.question);
    return;
  }
  const current = get(exchange);
  if (current?.phase !== 'review' || !current.preview) return;
  const streamId = crypto.randomUUID();
  exchange.set({ ...current, phase: 'streaming', streamId });
  const mine = (e: Exchange) => e.streamId === streamId && e.phase === 'streaming';
  await stream(current.preview.preview_id, streamId, {
    live: () => {
      const e = get(exchange);
      return !!e && mine(e);
    },
    event: (event) => onEvent(streamId, event),
    end: (failure) => patch(mine, failure ? { phase: 'failed', error: failure } : { phase: 'cancelled' }),
  });
}

/** Sends the preview waiting for Continue. Nothing is sent before this is asked. */
export async function continueAgent(): Promise<void> {
  const c = get(conversation);
  if (c.phase === 'awaiting_continue' && c.pending) await sendRound(c.pending, null);
}

const OUTCOME_STATE: Record<AiToolOutcome, StepState> = {
  ok: 'ok',
  error: 'failed',
  denied: 'denied',
  timeout: 'failed',
  cancelled: 'cancelled',
};

/** Applies `change` to the round on stream `streamId` while it runs. */
function patchRound(streamId: string, change: (c: Conversation, turn: AgentTurn) => Conversation): void {
  conversation.update((c) => {
    const turn = c.turns.at(-1);
    return c.phase === 'streaming' && turn?.streamId === streamId ? change(c, turn) : c;
  });
}

function withTurn(c: Conversation, turn: AgentTurn): Conversation {
  return { ...c, turns: [...c.turns.slice(0, -1), turn] };
}

function onAgentEvent(streamId: string, event: AiEvent_Serialize): void {
  patchRound(streamId, (c, turn) => {
    switch (event.type) {
      case 'delta':
        return withTurn(c, { ...turn, reply: turn.reply + event.text });
      case 'tool_call': {
        const asked = event.tool === 'send_request' && get(mcpInAppAsks).length > 0;
        const step: AgentStep = {
          callId: event.call_id,
          tool: event.tool,
          args: event.args,
          state: asked ? 'waiting_allow' : 'running',
          code: null,
          status: null,
          detail: null,
        };
        return withTurn(c, { ...turn, steps: [...turn.steps, step] });
      }
      case 'tool_result': {
        const result = { state: OUTCOME_STATE[event.outcome], code: event.code, status: event.status, detail: event.detail };
        const known = turn.steps.some((s) => s.callId === event.call_id);
        const steps = known
          ? turn.steps.map((s) => (s.callId === event.call_id ? { ...s, ...result } : s))
          : [...turn.steps, { callId: event.call_id, tool: event.tool, args: '', ...result }];
        return withTurn(c, { ...turn, steps });
      }
      case 'done':
        return { ...withTurn(c, { ...turn, result: event.result }), phase: 'done' };
      case 'failed':
        return { ...c, phase: 'failed', error: event.error };
      case 'cancelled':
        return { ...withTurn(c, { ...turn, reply: event.text || turn.reply }), phase: 'cancelled' };
      case 'awaiting_continue':
        return { ...c, pending: event.next, phase: 'awaiting_continue', id: event.next.conversation_id ?? c.id };
    }
  });
}

// A send of this window's assistant waits for Allow while one of its asks is open.
mcpInAppAsks.subscribe((asks) => {
  const waiting = asks.length > 0;
  const from: StepState = waiting ? 'running' : 'waiting_allow';
  conversation.update((c) => {
    const turn = c.turns.at(-1);
    if (c.phase !== 'streaming' || !turn?.steps.some((s) => s.tool === 'send_request' && s.state === from)) return c;
    const to: StepState = waiting ? 'waiting_allow' : 'running';
    return withTurn(c, { ...turn, steps: turn.steps.map((s) => (s.tool === 'send_request' && s.state === from ? { ...s, state: to } : s)) });
  });
});

/** Sends `preview` as the next round, `question` for the first round of a question. */
async function sendRound(preview: AiPreview, question: string | null): Promise<void> {
  const streamId = crypto.randomUUID();
  const turn: AgentTurn = { question, reply: '', result: null, steps: [], sentPreview: preview, streamId };
  conversation.update((c) => ({ ...c, turns: [...c.turns, turn], pending: null, ask: null, phase: 'streaming', error: null }));
  const live = () => {
    const c = get(conversation);
    return c.phase === 'streaming' && c.turns.at(-1)?.streamId === streamId;
  };
  await stream(preview.preview_id, streamId, {
    live,
    event: (event) => onAgentEvent(streamId, event),
    end: (failure) => {
      if (!live()) return;
      if (failure?.code === 'ai.preview_expired' && question === null) void rebuild(streamId);
      else patchConversation(live, failure ? { phase: 'failed', error: failure } : { phase: 'cancelled' });
    },
  });
}

/** Continue found its preview expired: the round never went, and the card shows a rebuilt preview. */
async function rebuild(streamId: string): Promise<void> {
  const c = get(conversation);
  if (!c.id) return;
  const id = c.id;
  conversation.set({ ...c, turns: c.turns.filter((t) => t.streamId !== streamId), phase: 'preparing' });
  const mine = (now: Conversation) => now.id === id && now.phase === 'preparing' && now.ask === null;
  try {
    const next = await ipc.call('ai_continue', { conversationId: id });
    patchConversation(mine, { pending: next, phase: 'awaiting_continue' });
  } catch (e) {
    patchConversation(mine, { phase: 'failed', error: errorInfo(e) });
  }
}

/**
 * Stops the stream in flight; the text received so far stays. Asked before `ai_send` was called, the send
 * does not happen; asked before the engine registered the stream, it asks again until the stream is
 * registered or `ai_send` has returned. Waiting cards stay (closing the panel uses this).
 */
export async function stopStream(): Promise<void> {
  const flight = inFlight;
  if (!flight) return;
  flight.stopped = true;
  if (!flight.invoked) return;
  try {
    while (!(await ipc.call('ai_cancel', { streamId: flight.streamId })) && !flight.settled) {
      await new Promise((resolve) => setTimeout(resolve, CANCEL_RETRY_MS));
    }
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** The Stop button: stops the stream in flight, or drops the preview waiting for Continue (the conversation stays). */
export async function stop(): Promise<void> {
  if (inFlight) return stopStream();
  patchConversation((c) => c.phase === 'awaiting_continue', { pending: null, phase: 'cancelled' });
}

/** Ends the conversation in the engine and empties the transcript; the next question starts a new one. */
export async function newConversation(): Promise<void> {
  if (inFlight) await stopStream();
  const { id } = get(conversation);
  conversation.set(EMPTY);
  if (!id) return;
  try {
    await ipc.call('ai_conversation_end', { conversationId: id });
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** What a step's summary line says: a message of the assistant, or the sentence of an error code. */
export type StepLine = { key: string; args: Record<string, string> } | { code: string; args: Record<string, string> };

function object(text: string | null): Record<string, unknown> {
  try {
    const v: unknown = JSON.parse(text ?? '');
    return v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

/** The string, number and boolean fields of `o`, as strings. */
function scalars(o: Record<string, unknown>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(o)) if (['string', 'number', 'boolean'].includes(typeof v)) out[k] = String(v);
  return out;
}

/** `<method> <name>` of the `get_request` step that read `requestId`, else `requestId`. */
function requestLabel(requestId: string, steps: readonly AgentStep[]): string {
  for (const s of steps) {
    if (s.tool !== 'get_request' || s.state !== 'ok' || object(s.args).request_id !== requestId) continue;
    const { method, name } = object(s.detail);
    if (typeof method === 'string' && typeof name === 'string') return `${method} ${name}`;
  }
  return requestId;
}

/** The summary line of `step`, `steps` being the other steps of its conversation. */
export function stepLine(step: AgentStep, steps: readonly AgentStep[]): StepLine {
  switch (step.state) {
    case 'running':
      return { key: 'assistant-agent-step-running', args: {} };
    case 'waiting_allow':
      return { key: 'assistant-agent-waiting-allow', args: {} };
    case 'denied':
      return { key: 'assistant-agent-step-denied', args: {} };
    case 'cancelled':
      return { key: 'assistant-agent-step-cancelled', args: {} };
    case 'ok': {
      const input = object(step.args);
      const args: Record<string, string> = {};
      if (typeof input.workspace === 'string') args.workspace = input.workspace.split(/[\\/]/).filter(Boolean).pop() ?? input.workspace;
      if (typeof input.request_id === 'string') args.request = requestLabel(input.request_id, steps);
      if (step.status !== null) args.status = String(step.status);
      return { key: `assistant-agent-step-${step.tool}`, args };
    }
    case 'failed': {
      const detail = object(step.detail);
      const code = step.code ?? '';
      if (code === 'unknown_tool' || code === 'invalid_params') return { key: `assistant-agent-step-${code}`, args: scalars(detail) };
      const args = detail.args && typeof detail.args === 'object' && !Array.isArray(detail.args) ? scalars(detail.args as Record<string, unknown>) : scalars(detail);
      return { code, args };
    }
  }
}

/** Back to a closed panel with nothing asked and Agent off (a window starting up). */
export function resetAssistant(): void {
  unlisten?.();
  unlisten = null;
  inFlight = null;
  assistantOpen.set(false);
  explainTarget.set(null);
  exchange.set(null);
  agentMode.set(false);
  conversation.set(EMPTY);
}
