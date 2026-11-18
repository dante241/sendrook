import { get, writable } from 'svelte/store';
import type { ErrorInfo, PromptField, ResponseEvent_Serialize, ResponseView_Serialize } from '../bindings';
import { errorInfo, ipc, listenWindow, newTabId, type Unlisten } from '../ipc';
import { promptVariables } from '../components/prompt/PromptVariablesDialog.svelte';
import { toasts } from './toasts';

export type TabResponse =
  | { state: 'sending' }
  | { state: 'completed'; view: ResponseView_Serialize }
  | { state: 'cancelled' }
  | { state: 'failed'; error: ErrorInfo };

/** Response state per tab id (or example view id); a key with no entry has not been sent. */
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

/** What the engine needs asked before sending: detail `keys` (one per line) and `default:<key>`; none without keys. */
function promptFields(detail: Record<string, string> | undefined): PromptField[] {
  return (detail?.keys ?? '')
    .split('\n')
    .filter(Boolean)
    .map((key) => ({ key, default: detail?.[`default:${key}`] ?? '' }));
}

/**
 * Starts one send of `id` in `tab` with `promptAnswers`; resolves with the engine's refusal, if any.
 * The tab listens before the send so no event is missed, but its state only changes once the engine
 * accepts: a refusal leaves a send already running in the tab (and its listener) untouched.
 */
async function sendOnce(tab: string, id: string, promptAnswers: Record<string, string>): Promise<ErrorInfo | null> {
  let added: Unlisten | null = null;
  try {
    if (!listeners.has(tab)) {
      const stop = await listenWindow<ResponseEvent_Serialize>(`response://${tab}`, (e) => onEvent(tab, e));
      if (listeners.has(tab)) stop();
      else listeners.set(tab, (added = stop));
    }
    const shown = get(store)[tab];
    await ipc.call('request_send', { tabId: tab, id, promptAnswers });
    // An event of this send may already have arrived; it is newer than "sending".
    if (get(store)[tab] === shown) setTab(tab, { state: 'sending' });
    return null;
  } catch (e) {
    if (added && listeners.get(tab) === added) stopListening(tab);
    return errorInfo(e);
  }
}

export const responses = {
  subscribe: store.subscribe,
  /**
   * Sends request `id` in tab `tab`; progress arrives on this window's `response://<tab>`. When the
   * request has prompt variables, asks for them and sends again once with the answers; the answers
   * live for that send only. Cancelling the prompt sends nothing and leaves the tab as it was.
   */
  async send(tab: string, id: string): Promise<void> {
    let error = await sendOnce(tab, id, {});
    const fields = error?.code === 'template.prompt_required' ? promptFields(error.detail) : [];
    if (fields.length) {
      const answers = await promptVariables(fields);
      if (!answers) return;
      error = await sendOnce(tab, id, answers);
    }
    if (error) {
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
  /** Opens example `exampleId` as a response view under a new view id, which this returns. */
  async openExample(exampleId: string): Promise<string> {
    const viewId = newTabId();
    const view = await ipc.call('example_open', { viewId, id: exampleId });
    setTab(viewId, { state: 'completed', view });
    return viewId;
  },
  /** Forgets the tab's (or example view's) response and frees it in the engine. */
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
  /** Shows `view` in tab `tab`: the tab came from another window with its last response. */
  adopt(tab: string, view: ResponseView_Serialize) {
    setTab(tab, { state: 'completed', view });
  },
  /** Forgets the tab's response here only: another window took the tab and its response. */
  drop(tab: string) {
    stopListening(tab);
    setTab(tab, undefined);
  },
  isSending(tab: string): boolean {
    return get(store)[tab]?.state === 'sending';
  },
  reset() {
    for (const tab of [...listeners.keys()]) stopListening(tab);
    store.set({});
  },
};
