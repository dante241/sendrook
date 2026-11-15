import { get, writable } from 'svelte/store';
import type { ErrorInfo, ResponseEvent_Serialize, ResponseView_Serialize } from '../bindings';
import { errorInfo, ipc, type Unlisten } from '../ipc';
import { toasts } from './toasts';

export type TabResponse =
  | { state: 'sending' }
  | { state: 'completed'; view: ResponseView_Serialize }
  | { state: 'cancelled' }
  | { state: 'failed'; error: ErrorInfo };

/** Response state per tab id; a tab with no entry has not been sent. */
const store = writable<Record<string, TabResponse>>({});
const listeners = new Map<string, Unlisten>();

function setTab(tab: string, value: TabResponse | undefined) {
  store.update((all) => {
    const next = { ...all };
    if (value) next[tab] = value;
    else delete next[tab];
    return next;
  });
}

function stopListening(tab: string) {
  listeners.get(tab)?.();
  listeners.delete(tab);
}

function onEvent(tab: string, event: ResponseEvent_Serialize) {
  if (event === 'Started') setTab(tab, { state: 'sending' });
  else if (event === 'Cancelled') setTab(tab, { state: 'cancelled' });
  else if (event.Completed) setTab(tab, { state: 'completed', view: event.Completed });
  else if (event.Failed) {
    setTab(tab, { state: 'failed', error: event.Failed });
    toasts.error(event.Failed);
  }
}

export const responses = {
  subscribe: store.subscribe,
  /** Sends request `id` in tab `tab`; progress arrives on `response://<tab>`. */
  async send(tab: string, id: string): Promise<void> {
    stopListening(tab);
    setTab(tab, { state: 'sending' });
    try {
      listeners.set(tab, await ipc.listen<ResponseEvent_Serialize>(`response://${tab}`, (e) => onEvent(tab, e)));
      await ipc.call('request_send', { tabId: tab, id });
    } catch (e) {
      const error = errorInfo(e);
      setTab(tab, { state: 'failed', error });
      toasts.error(error);
    }
  },
  /** Cancels the send running in `tab`; the `Cancelled` event updates the state. */
  async cancel(tab: string): Promise<void> {
    try {
      await ipc.call('request_cancel', { tabId: tab });
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  },
  /** Forgets the tab's response and frees it in the engine. */
  async close(tab: string): Promise<void> {
    const had = get(store)[tab];
    stopListening(tab);
    setTab(tab, undefined);
    if (had?.state !== 'completed') return;
    try {
      await ipc.call('response_close', { tabId: tab });
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  },
  isSending(tab: string): boolean {
    return get(store)[tab]?.state === 'sending';
  },
  reset() {
    for (const tab of [...listeners.keys()]) stopListening(tab);
    store.set({});
  },
};
