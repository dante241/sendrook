// Live sessions by tab (WebSocket, SSE, Socket.IO, MQTT, gRPC calls, GraphQL subscriptions): the request pane's
// Connect / Invoke / Subscribe / Disconnect and the composer go through here. `connect` listens on
// `session://<tab>` before `session_open`, so no
// event is missed; the events (open, message, reconnecting, status, closed) fold into `sessions[tab]`.

import { writable } from 'svelte/store';
import type {
  ErrorInfo,
  GrpcStatus,
  MqttPublish,
  MqttSubscribe,
  OutgoingMessage,
  SessionEvent,
  SessionHandshake,
  SessionMessage,
  SioEmit,
} from '../bindings';
import { ipc, listenWindow, type Unlisten } from '../ipc';

export type SessionState = 'idle' | 'connecting' | 'live' | 'closed';

export interface Session {
  state: SessionState;
  rows: SessionMessage[];
  subprotocol: string | null;
  /** When the connection opened, in ms since the epoch. */
  openedAt: number | null;
  /** Messages sent and received (info rows left out). */
  count: number;
  /** Close code and reason once the session ended; the log's close row reads them. */
  closed: { code: number | null; reason: string | null } | null;
  /** The handshake of the open session (its timing, when it completed). */
  handshake: SessionHandshake | null;
  /** The final status of a gRPC call. */
  status: GrpcStatus | null;
  /** The engine's error when the session ended on one (a rejected subscription…). */
  error: ErrorInfo | null;
}

const IDLE: Session = {
  state: 'idle',
  rows: [],
  subprotocol: null,
  openedAt: null,
  count: 0,
  closed: null,
  handshake: null,
  status: null,
  error: null,
};

/** Messages the engine keeps per session (its log ring); the view keeps the same newest ones. */
export const LOG_MAX_MESSAGES = 5_000;

/** `rows` with `m` appended, the oldest dropped past `LOG_MAX_MESSAGES`: one copy of the kept rows. */
function append(rows: SessionMessage[], m: SessionMessage): SessionMessage[] {
  const kept = rows.slice(Math.max(0, rows.length + 1 - LOG_MAX_MESSAGES));
  kept.push(m);
  return kept;
}

const store = writable<Record<string, Session>>({});

function update(tab: string, change: (s: Session) => Partial<Session>) {
  store.update((all) => {
    const prev = all[tab] ?? IDLE;
    return { ...all, [tab]: { ...prev, ...change(prev) } };
  });
}

/** Sessions by tab id. */
export const sessions = { subscribe: store.subscribe };

/** The listener on `session://<tab>` of each tab with a session. */
const listeners = new Map<string, Unlisten>();

function stopListening(tab: string) {
  listeners.get(tab)?.();
  listeners.delete(tab);
}

function onEvent(tab: string, e: SessionEvent) {
  switch (e.type) {
    case 'open':
      update(tab, () => ({ state: 'live', subprotocol: e.handshake.subprotocol ?? null, openedAt: Date.now(), handshake: e.handshake }));
      return;
    case 'status': {
      const { type: _, ...status } = e;
      update(tab, () => ({ status }));
      return;
    }
    case 'message': {
      const { type: _, ...m } = e;
      update(tab, (s) => ({ rows: append(s.rows, m), count: s.count + (m.dir === 'info' ? 0 : 1) }));
      return;
    }
    case 'reconnecting':
      update(tab, () => ({ state: 'connecting' }));
      return;
    case 'closed':
      update(tab, (s) => {
        const last = s.rows.at(-1);
        // The engine logs the close before this event; a close it did not log still gets its row.
        const logged = last?.dir === 'info' && last.kind === 'close';
        const row: SessionMessage = {
          seq: (last?.seq ?? 0) + 1,
          dir: 'info',
          at_unix_us: Date.now() * 1000,
          kind: 'close',
          preview: '',
          size: 0,
          sse_event: null,
          sse_id: null,
        };
        return {
          state: 'closed',
          closed: { code: e.code ?? null, reason: e.reason ?? null },
          error: e.by.kind === 'error' ? e.by.error : null,
          rows: logged ? s.rows : append(s.rows, row),
        };
      });
      stopListening(tab);
  }
}

/**
 * Opens the session of request `requestId` in tab `tab`; rejects with the engine's error. A handshake the
 * user cancelled (Disconnect, ⌘.) is no error: the tab just goes back to idle.
 */
export async function connect(tab: string, requestId: string): Promise<void> {
  stopListening(tab);
  update(tab, () => ({ ...IDLE, state: 'connecting' }));
  const stop = await listenWindow<SessionEvent>(`session://${tab}`, (e) => onEvent(tab, e));
  listeners.set(tab, stop);
  try {
    await ipc.call('session_open', {
      tabId: tab,
      id: requestId,
      promptAnswers: {},
      remember: false,
    });
  } catch (e) {
    if (listeners.get(tab) === stop) stopListening(tab);
    update(tab, () => ({ state: 'idle' }));
    if ((e as { code?: unknown } | null)?.code === 'http.cancelled') return;
    throw e;
  }
}

/**
 * Whether each request's chosen GraphQL operation is a subscription (the GraphQL editor reports it, once
 * its document is parsed): Send subscribes them.
 */
const subscriptionRequests = new Map<string, Promise<boolean>>();

export function setSubscription(requestId: string, on: boolean | Promise<boolean>) {
  if (on === false) subscriptionRequests.delete(requestId);
  else subscriptionRequests.set(requestId, Promise.resolve(on));
}

export const isSubscription = async (requestId: string): Promise<boolean> =>
  (await subscriptionRequests.get(requestId)) ?? false;

/** Closes the session of tab `tab`. */
export async function disconnect(tab: string): Promise<void> {
  await ipc.call('session_close', { tabId: tab });
  update(tab, () => ({ state: 'closed' }));
}

/** Sends `message` on the open session of tab `tab`; rejects with the engine's error (`ws.json_invalid`…). */
export async function send(tab: string, message: OutgoingMessage): Promise<void> {
  await ipc.call('session_send', { tabId: tab, message });
}

/** Emits a Socket.IO event on the open session of tab `tab`; rejects with the engine's error (`sio.emit_invalid`…). */
export async function emit(tab: string, emit: SioEmit): Promise<void> {
  await ipc.call('session_emit', { tabId: tab, emit });
}

/** Publishes on the open MQTT session of tab `tab`; rejects with the engine's error (`mqtt.topic_invalid`…). */
export async function publish(tab: string, publish: MqttPublish): Promise<void> {
  await ipc.call('session_publish', { tabId: tab, publish });
}

/** Subscribes the open MQTT session of tab `tab` to a topic filter; rejects with the engine's error. */
export async function subscribe(tab: string, subscribe: MqttSubscribe): Promise<void> {
  await ipc.call('session_subscribe', { tabId: tab, subscribe });
}

/** Unsubscribes the open MQTT session of tab `tab` from topic filter `filter`. */
export async function unsubscribe(tab: string, filter: string): Promise<void> {
  await ipc.call('session_unsubscribe', { tabId: tab, filter });
}

/** Half-closes the request stream of the gRPC call open in tab `tab` (End stream). */
export async function endStream(tab: string): Promise<void> {
  await ipc.call('session_end', { tabId: tab });
}

/** Clears the message log of tab `tab`: the engine's and the view's. */
export async function clearLog(tab: string): Promise<void> {
  await ipc.call('session_clear', { tabId: tab });
  update(tab, () => ({ rows: [] }));
}
