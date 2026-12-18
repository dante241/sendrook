// The Assistant panel's state: whether it is open, the Explain request waiting for it, and the one
// exchange it shows (the question, the engine's preview of what will be sent, the streamed reply and the
// engine's parsed result). The exchange lives here, not in the panel, so closing the panel mid-stream
// cancels the stream and keeps the text received so far for when it opens again.

import { get, writable } from 'svelte/store';
import type { AiAsk_Deserialize, AiEvent_Serialize, AiPreview, AiResult_Serialize, ErrorInfo, Id } from '../bindings';
import { errorInfo, ipc, listenWindow } from '../ipc';
import { notify } from './notify';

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

/** Asks the engine what `ask` would send; the preview waits for Send or Cancel. Nothing is sent. */
export async function review(ask: AiAsk_Deserialize): Promise<void> {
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

/** Drops the preview on show without sending it. */
export function cancelReview(): void {
  if (get(exchange)?.phase === 'review') exchange.set(null);
}

function onEvent(streamId: string, event: AiEvent_Serialize): void {
  const mine = (e: Exchange) => e.streamId === streamId && e.phase === 'streaming';
  if (event.type === 'delta') exchange.update((e) => (e && mine(e) ? { ...e, reply: e.reply + event.text } : e));
  else if (event.type === 'done') patch(mine, { phase: 'done', result: event.result });
  else if (event.type === 'failed') patch(mine, { phase: 'failed', error: event.error });
  else if (event.type === 'cancelled')
    exchange.update((e) => (e && mine(e) ? { ...e, phase: 'cancelled', reply: event.text || e.reply } : e));
}

/**
 * Sends the reviewed preview. The `ai://<stream>` listener is registered before `ai_send` is called, so no
 * event is missed, and it stays until the stream's last event (done, failed or cancelled) arrives, even when
 * `ai_send` returns first. `ai_send` fails only before anything was sent; with no event heard, the turn ends
 * failed. Stop asked before `ai_send` was called sends nothing.
 */
export async function send(): Promise<void> {
  const current = get(exchange);
  if (current?.phase !== 'review' || !current.preview) return;
  const streamId = crypto.randomUUID();
  exchange.set({ ...current, phase: 'streaming', streamId });
  const flight = { streamId, invoked: false, stopped: false, settled: false };
  inFlight = flight;
  const mine = (e: Exchange) => e.streamId === streamId && e.phase === 'streaming';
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
    onEvent(streamId, event);
    if (event.type !== 'delta') release();
  });
  unlisten = release;
  if (flight.stopped || !get(exchange) || !mine(get(exchange)!)) {
    patch(mine, { phase: 'cancelled' });
    release();
    return;
  }
  flight.invoked = true;
  let failure: ErrorInfo | null = null;
  try {
    await ipc.call('ai_send', { previewId: current.preview.preview_id, streamId });
  } catch (e) {
    failure = errorInfo(e);
  }
  flight.settled = true;
  const streaming = get(exchange);
  if (!streaming || !mine(streaming)) return;
  if (failure && !heard) {
    patch(mine, { phase: 'failed', error: failure });
    release();
    return;
  }
  // The last event is still on its way; a stream that never sends one keeps its text.
  grace = setTimeout(() => {
    patch(mine, failure ? { phase: 'failed', error: failure } : { phase: 'cancelled' });
    release();
  }, LAST_EVENT_GRACE_MS);
}

/**
 * Stops the stream in flight; the text received so far stays. Asked before `ai_send` was called, the send
 * does not happen; asked before the engine registered the stream, it asks again until the stream is
 * registered or `ai_send` has returned.
 */
export async function stop(): Promise<void> {
  const current = get(exchange);
  if (current?.phase !== 'streaming' || !current.streamId) return;
  const flight = inFlight?.streamId === current.streamId ? inFlight : null;
  if (flight) {
    flight.stopped = true;
    if (!flight.invoked) return;
  }
  try {
    while (!(await ipc.call('ai_cancel', { streamId: current.streamId })) && flight && !flight.settled) {
      await new Promise((resolve) => setTimeout(resolve, CANCEL_RETRY_MS));
    }
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Back to a closed panel with nothing asked (a window starting up). */
export function resetAssistant(): void {
  unlisten?.();
  unlisten = null;
  inFlight = null;
  assistantOpen.set(false);
  explainTarget.set(null);
  exchange.set(null);
}
