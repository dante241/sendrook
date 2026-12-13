// Live WebSocket / SSE sessions by tab: the request pane's Connect / Disconnect and the composer go
// through here. The event stream (`session://<tab>`) feeding `rows` and the state changes joins later;
// for now a session is tracked from the commands this window sends.

import { writable } from 'svelte/store';
import type { OutgoingMessage, SessionMessage } from '../bindings';
import { ipc } from '../ipc';

export type SessionState = 'idle' | 'connecting' | 'live' | 'closed';

export interface Session {
  state: SessionState;
  rows: SessionMessage[];
  subprotocol: string | null;
  openedAt: number | null;
  count: number;
}

const store = writable<Record<string, Session>>({});

function patch(tab: string, next: Partial<Session>) {
  store.update((all) => {
    const prev = all[tab] ?? { state: 'idle', rows: [], subprotocol: null, openedAt: null, count: 0 };
    return { ...all, [tab]: { ...prev, ...next } };
  });
}

/** Sessions by tab id. */
export const sessions = { subscribe: store.subscribe };

/** Opens the session of request `requestId` in tab `tab`. */
export async function connect(tab: string, requestId: string): Promise<void> {
  patch(tab, { state: 'connecting', rows: [], count: 0, openedAt: null });
  try {
    await ipc.call('session_open', { tabId: tab, id: requestId, promptAnswers: {}, remember: false });
  } catch (e) {
    patch(tab, { state: 'closed' });
    throw e;
  }
}

/** Closes the session of tab `tab`. */
export async function disconnect(tab: string): Promise<void> {
  await ipc.call('session_close', { tabId: tab });
  patch(tab, { state: 'closed' });
}

/** Sends `message` on the open session of tab `tab`. */
export async function send(tab: string, message: OutgoingMessage): Promise<void> {
  await ipc.call('session_send', { tabId: tab, message });
}

/** Clears the message log of tab `tab`. */
export async function clearLog(tab: string): Promise<void> {
  await ipc.call('session_clear', { tabId: tab });
  patch(tab, { rows: [], count: 0 });
}
