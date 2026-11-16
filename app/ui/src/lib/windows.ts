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
