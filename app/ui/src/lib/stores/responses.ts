import { get, writable } from 'svelte/store';
import type { ErrorInfo, PromptField, ResponseEvent_Serialize, ResponseView_Serialize } from '../bindings';
import { IpcError, errorInfo, ipc, listenWindow, newTabId, type Unlisten } from '../ipc';
import { promptVariables } from '../components/prompt/PromptVariablesDialog.svelte';
import { unlockSecrets } from '../components/secrets/SecretUnlockDialog.svelte';
import { console as consolePanel } from './console';
import { notify } from './notify';

export type TabResponse =
  | { state: 'sending' }
  | { state: 'completed'; view: ResponseView_Serialize }
  | { state: 'cancelled' }
  | { state: 'failed'; error: ErrorInfo };

/** Response state per tab id (or example view id); a key with no entry has not been sent. */
const store = writable<Record<string, TabResponse>>({});
/** The listener on `response://<tab>` of the tab's last accepted send. */
const listeners = new Map<string, { stop: Unlisten; token: symbol }>();
/** The listener of a send still waiting for the engine to accept it; it hears the tab meanwhile. */
const waiting = new Map<string, symbol>();
/** Every send still waiting for the engine, with its tab; closing the tab forgets its sends. */
const inFlight = new Map<symbol, string>();

function setTab(tab: string, value: TabResponse | undefined) {
  store.update((all) => {
    const next = { ...all };
    if (value) next[tab] = value;
    else delete next[tab];
    return next;
  });
}

function stopListening(tab: string) {
  listeners.get(tab)?.stop();
  listeners.delete(tab);
}

/** Stops hearing `tab`, including sends still waiting for the engine, and forgets its response. */
function forget(tab: string) {
  stopListening(tab);
  waiting.delete(tab);
  for (const [token, t] of inFlight) if (t === tab) inFlight.delete(token);
  setTab(tab, undefined);
}

function onEvent(tab: string, event: ResponseEvent_Serialize) {
  if (event === 'Started') setTab(tab, { state: 'sending' });
  else if (event === 'Cancelled') setTab(tab, { state: 'cancelled' });
  else if (event.Completed) {
    setTab(tab, { state: 'completed', view: event.Completed });
    if (event.Completed.warnings.length > 0) consolePanel.noteSend('warning');
    // Scripts skipped in an untrusted workspace are said in the status bar, not only in the Tests tab.
    const skipped = event.Completed.warnings.find((w) => w.code === 'script.skipped_untrusted');
    if (skipped) notify.status('script-skipped_untrusted', skipped.args, { icon: 'triangle-alert' });
  } else if (event.Failed) {
    setTab(tab, { state: 'failed', error: event.Failed });
    consolePanel.noteSend('error');
    notify.error(event.Failed);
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
 * Starts one send of `id` in `tab` with `promptAnswers` (kept by the engine for the workspace's later
 * sends until the app quits when `remember`); resolves with the engine's refusal, if any.
 * A fresh listener hears the tab from before the send, so no event is missed; only one listener of
 * the tab delivers at a time. The tab's state and listener change only once the engine accepts: a
 * refusal drops the fresh listener and leaves a send already running in the tab untouched. A tab
 * closed while the engine decides stays closed: the fresh listener is dropped and nothing is reported.
 */
async function sendOnce(
  tab: string,
  id: string,
  promptAnswers: Record<string, string>,
  remember: boolean,
): Promise<ErrorInfo | null> {
  const token = Symbol(tab);
  let stop: Unlisten | null = null;
  inFlight.set(token, tab);
  try {
    stop = await listenWindow<ResponseEvent_Serialize>(`response://${tab}`, (e) => {
      if ((waiting.get(tab) ?? listeners.get(tab)?.token) === token) onEvent(tab, e);
    });
    if (!inFlight.has(token)) {
      stop();
      return null;
    }
    waiting.set(tab, token);
    const shown = get(store)[tab];
    await ipc.call('request_send', { tabId: tab, id, promptAnswers, remember });
    if (!inFlight.has(token)) {
      stop();
      return null;
    }
    stopListening(tab);
    listeners.set(tab, { stop, token });
    // An event of this send may already have arrived; it is newer than "sending".
    if (get(store)[tab] === shown) setTab(tab, { state: 'sending' });
    return null;
  } catch (e) {
    stop?.();
    return inFlight.has(token) ? errorInfo(e) : null;
  } finally {
    inFlight.delete(token);
    if (waiting.get(tab) === token) waiting.delete(tab);
  }
}

export const responses = {
  subscribe: store.subscribe,
  /**
   * Sends request `id` (named `name`, for the questions) in tab `tab`; progress arrives on this window's `response://<tab>`. When the
   * request has prompt variables, asks for them and sends again once with the answers; the answers
   * live for that send only, or until the app quits when the user ticks Remember. When the secret
   * store is locked, asks to unlock it and sends again once.
   * Cancelling either question sends nothing more and leaves the tab as it was. A send the engine
   * refuses with `workspace.trust_required` leaves the tab as it was and throws that error, for the
   * caller to ask about trust (see `sendWithTrust`).
   */
  async send(tab: string, id: string, name = ''): Promise<void> {
    let answers: Record<string, string> = {};
    let remember = false;
    let unlocked = false;
    let asked = false;
    let error = await sendOnce(tab, id, answers, false);
    while (error) {
      const fields = error.code === 'template.prompt_required' ? promptFields(error.detail) : [];
      if (error.code === 'secret.locked' && !unlocked) {
        unlocked = true;
        if (!(await unlockSecrets())) return;
      } else if (fields.length && !asked) {
        asked = true;
        const given = await promptVariables(fields, name);
        if (!given) return;
        ({ answers, remember } = given);
      } else {
        break;
      }
      error = await sendOnce(tab, id, answers, remember);
    }
    if (error?.code === 'workspace.trust_required') throw new IpcError(error);
    if (error) {
      setTab(tab, { state: 'failed', error });
      notify.error(error);
    }
  },
  /** Cancels the send running in `tab`; the `Cancelled` event updates the state. */
  async cancel(tab: string): Promise<void> {
    try {
      await ipc.call('request_cancel', { tabId: tab });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  },
  /** Opens example `exampleId` as a response view under a new view id, which this returns. */
  async openExample(exampleId: string): Promise<string> {
    const viewId = newTabId();
    const view = await ipc.call('example_open', { viewId, id: exampleId });
    setTab(viewId, { state: 'completed', view });
    return viewId;
  },
  /**
   * Opens stored send `historyId` as a response view under a new view id, which this returns; `null`
   * when the send failed and has no response (no view is kept).
   */
  async openHistory(historyId: string): Promise<string | null> {
    const viewId = newTabId();
    const view = await ipc.call('history_view', { viewId, id: historyId });
    if (!view) return null;
    setTab(viewId, { state: 'completed', view });
    return viewId;
  },
  /** Forgets the tab's (or example / history view's) response and frees it in the engine. */
  async close(tab: string): Promise<void> {
    const had = get(store)[tab];
    forget(tab);
    if (had?.state !== 'completed') return;
    try {
      await ipc.call('response_close', { tabId: tab });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  },
  /** Shows `view` in tab `tab`: the tab came from another window with its last response. */
  adopt(tab: string, view: ResponseView_Serialize) {
    setTab(tab, { state: 'completed', view });
  },
  /** Forgets the tab's response here only: another window took the tab and its response. */
  drop(tab: string) {
    forget(tab);
  },
  isSending(tab: string): boolean {
    return get(store)[tab]?.state === 'sending';
  },
  reset() {
    for (const tab of [...listeners.keys()]) stopListening(tab);
    waiting.clear();
    inFlight.clear();
    store.set({});
  },
};
