// This window's session with the backend: its bootstrap, the window-targeted events it answers
// (a tab taken by another window, a close the backend held) and moving tabs to new windows.

import { get } from 'svelte/store';
import type { TabDraft_Serialize, WindowBootstrap_Serialize, WindowTarget } from './bindings';
import { commitEdits } from './components/editor/pending';
import { errorInfo, ipc, listenWindow } from './ipc';
import { responses } from './stores/responses';
import { tabs } from './stores/tabs';
import { notify } from './stores/notify';

let stopListening: (() => void)[] = [];
type BootTabs = Pick<WindowBootstrap_Serialize, 'tabs' | 'active_tab' | 'secondary_tab'>;
/** Tabs from this window's bootstrap, for the first workspace load to open when the window saved none yet. */
let bootTabs: BootTabs | null = null;

/** The target window took tab `tab_id`: it leaves this window, its response stays alive over there. */
function onDetached(e: { tab_id: string }) {
  responses.drop(e.tab_id);
  tabs.drop(e.tab_id);
}

/** The backend held this window's close: ask about each request with unsaved edits only this window
 *  shows (`unsaved`; the drafts other windows show are never asked about nor discarded), then close. */
async function onCloseRequested(unsaved: string[]) {
  for (const requestId of unsaved) {
    const tab = get(tabs).items.find((t) => t.requestId === requestId);
    if (tab && (await tabs.ask(tab.id)) === 'cancel') return;
  }
  try {
    await ipc.call('window_close');
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** The tabs this window was opened with (once): the first workspace load opens them when the window
 *  has no saved tabs yet. */
export function takeBootTabs(): BootTabs | null {
  const taken = bootTabs;
  bootTabs = null;
  return taken;
}

/** What this window opens on, and from now on the window events it answers. */
export async function bootstrapWindow(): Promise<WindowBootstrap_Serialize> {
  for (const stop of stopListening) stop();
  stopListening = await Promise.all([
    listenWindow<{ tab_id: string }>('window://detached', onDetached),
    listenWindow<string[]>('window://close-requested', (unsaved) => void onCloseRequested(unsaved)),
  ]);
  const boot = await ipc.call('window_bootstrap');
  bootTabs = { tabs: boot.tabs, active_tab: boot.active_tab, secondary_tab: boot.secondary_tab };
  return boot;
}

/**
 * Takes over the tab another window detached onto this one (`boot.transfer_id`) with its last response,
 * once this window's workspace is open (opening it replaces the tabs). Without it the transfer expires
 * and the backend closes this window. A tab showing an unsaved request arrives with its `draft`.
 */
export async function adoptTransfer(boot: WindowBootstrap_Serialize): Promise<void> {
  if (!boot.transfer_id) return;
  try {
    const transfer = await ipc.call('window_ready', { transferId: boot.transfer_id });
    if (!transfer) return;
    const { tab, response } = transfer;
    const draft = tab.draft as TabDraft_Serialize | undefined;
    tabs.adopt({
      id: tab.tab_id,
      requestId: tab.request_id,
      pinned: tab.pinned,
      preview: false,
      dirty: false,
      revision: 0,
      ...(draft ? { draft: { name: draft.name, parent: draft.parent } } : {}),
    });
    if (response) responses.adopt(tab.tab_id, response);
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Moves tab `tabId` to a new window, after the engine has every edit typed in it; the unsaved request
 *  it may show travels with it (it is not in the saved tabs the new window reads). */
export async function detachTab(tabId: string): Promise<void> {
  try {
    await commitEdits();
    await ipc.call('window_detach', { tabId, draft: tabs.draftOf(tabId) ?? null });
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Opens a new window on `target`; this window keeps its tabs. */
export async function openInNewWindow(target: WindowTarget): Promise<void> {
  try {
    await ipc.call('window_open', { target });
  } catch (e) {
    notify.error(errorInfo(e));
  }
}
