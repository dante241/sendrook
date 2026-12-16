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
    const preview = await ipc.call('ai_prepare', { ask });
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
  else exchange.update((e) => (e && mine(e) ? { ...e, phase: 'cancelled', reply: event.text || e.reply } : e));
}

/**
 * Sends the reviewed preview. The `ai://<stream>` listener is registered before `ai_send` is called, so no
 * event is missed; `ai_send` resolves after the stream's last event, or fails before anything was sent.
 */
export async function send(): Promise<void> {
  const current = get(exchange);
  if (current?.phase !== 'review' || !current.preview) return;
  const streamId = crypto.randomUUID();
  exchange.set({ ...current, phase: 'streaming', streamId });
  const mine = (e: Exchange) => e.streamId === streamId && e.phase === 'streaming';
  unlisten?.();
  const stop = await listenWindow<AiEvent_Serialize>(`ai://${streamId}`, (event) => onEvent(streamId, event));
  unlisten = stop;
  try {
    await ipc.call('ai_send', { previewId: current.preview.preview_id, streamId });
    // The command ends after the stream's last event; a stream that ended without one keeps its text.
    patch(mine, { phase: 'cancelled' });
  } catch (e) {
    patch(mine, { phase: 'failed', error: errorInfo(e) });
  } finally {
    stop();
    if (unlisten === stop) unlisten = null;
  }
}

/** Stops the stream in flight; the text received so far stays. */
export async function stop(): Promise<void> {
  const current = get(exchange);
  if (current?.phase !== 'streaming' || !current.streamId) return;
  try {
    await ipc.call('ai_cancel', { streamId: current.streamId });
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Back to a closed panel with nothing asked (a window starting up). */
export function resetAssistant(): void {
  unlisten?.();
  unlisten = null;
  assistantOpen.set(false);
  explainTarget.set(null);
  exchange.set(null);
}
