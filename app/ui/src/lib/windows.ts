// This window's session with the backend: its bootstrap, the window-targeted events it answers
// (a tab taken by another window, a close the backend held) and moving tabs to new windows.

import type { WindowBootstrap_Serialize, WindowTarget } from './bindings';
import { commitEdits } from './components/editor/pending';
import { errorInfo, ipc, listenWindow } from './ipc';
import { responses } from './stores/responses';
import { tabs } from './stores/tabs';
import { toasts } from './stores/toasts';

let stopListening: (() => void)[] = [];

/** The target window took tab `tab_id`: it leaves this window, its response stays alive over there. */
function onDetached(e: { tab_id: string }) {
  responses.drop(e.tab_id);
  tabs.drop(e.tab_id);
}

/** The backend held this window's close: ask about each request with unsaved edits, then close. */
async function onCloseRequested() {
  const asked = new Set<string>();
  for (;;) {
    const dirty = tabs.dirtyTabs().find((tab) => !asked.has(tab.requestId));
    if (!dirty) break;
    asked.add(dirty.requestId);
    if ((await tabs.ask(dirty.id)) === 'cancel') return;
  }
  try {
    await ipc.call('window_close');
  } catch (e) {
    toasts.error(errorInfo(e));
  }
}

/** What this window opens on, and from now on the window events it answers. */
export async function bootstrapWindow(): Promise<WindowBootstrap_Serialize> {
  for (const stop of stopListening) stop();
  stopListening = await Promise.all([
    listenWindow<{ tab_id: string }>('window://detached', onDetached),
    listenWindow<null>('window://close-requested', () => void onCloseRequested()),
  ]);
  return ipc.call('window_bootstrap');
}

/**
 * Takes over the tab another window detached onto this one (`boot.transfer_id`) with its last response,
 * once this window's workspace is open (opening it replaces the tabs). Without it the transfer expires
 * and the backend closes this window.
 */
export async function adoptTransfer(boot: WindowBootstrap_Serialize): Promise<void> {
  if (!boot.transfer_id) return;
  try {
    const transfer = await ipc.call('window_ready', { transferId: boot.transfer_id });
    if (!transfer) return;
    const { tab, response } = transfer;
    tabs.adopt({ id: tab.tab_id, requestId: tab.request_id, pinned: tab.pinned, preview: false, dirty: false, revision: 0 });
    if (response) responses.adopt(tab.tab_id, response);
  } catch (e) {
    toasts.error(errorInfo(e));
  }
}

/** Moves tab `tabId` to a new window, after the engine has every edit typed in it. */
export async function detachTab(tabId: string): Promise<void> {
  try {
    await commitEdits();
    await ipc.call('window_detach', { tabId });
  } catch (e) {
    toasts.error(errorInfo(e));
  }
}

/** Opens a new window on `target`; this window keeps its tabs. */
export async function openInNewWindow(target: WindowTarget): Promise<void> {
  try {
    await ipc.call('window_open', { target });
  } catch (e) {
    toasts.error(errorInfo(e));
  }
}
