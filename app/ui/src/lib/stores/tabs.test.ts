// A tab showing an unsaved request (reopened from history) moved to another window stays unsaved there:
// this window hands its name and place to `window_detach`, the backend gives them to the target with the
// tab, and there it is left out of the saved tabs and Save asks where, proposing that name and place.
// The other window is a fresh load of the app (modules reset): only what goes through the backend reaches it.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { appBackend, userSettings } from '../../test/app-backend';
import { calls, mockCommands, setWindowLabel } from '../../test/ipc-mock';
import { detachTab } from '../windows';
import { tabs } from './tabs';
import { workspace } from './workspace';

type Json = any;

const AUTH = '01HXTMOVEC0000000000000C00';
const COLL = '01HXTMOVEC0000000000000C01';
const SAVED = '01HXTMOVER0000000000000R01';
const DRAFT = '01HXTMOVER0000000000000D01';
const TRANSFER = '01HXTMOVET0000000000000T01';
const OTHER = 'workspace-01HXTMOVEW0000000000000W2';

const collection = (id: string, name: string, children: Json[] = []) => ({ id, kind: 'Collection', name, method: null, url: null, children });
// The draft's place is not the first collection, so a sheet falling back to the first one is told apart.
const tree: Json = {
  root: '/w',
  name: 'W',
  read_only: false,
  nodes: [
    collection(AUTH, 'Auth'),
    collection(COLL, 'Shop', [{ id: SAVED, kind: 'Request', name: 'List', method: 'GET', url: 'https://api.x', children: [] }]),
  ],
};

/** What the backend hands the target: the detached tab with the `draft` the source passed, as `WindowTab.extra`. */
let handed: Json = null;

function backend(label: string, transfer: boolean) {
  const request = (id: string) => ({ id, name: id === DRAFT ? 'Login' : 'List', method: 'POST', url: 'https://api.x/login' });
  return appBackend(
    { label, tree },
    {
      window_bootstrap: () => ({
        label,
        window_key: label,
        workspace: '/w',
        tabs: [],
        active_tab: null,
        secondary_tab: null,
        settings: { settings: userSettings(), revision: 0 },
        transfer_id: transfer ? TRANSFER : null,
        startup_workspace: null,
      }),
      window_detach: (a: Json) => {
        const tab = get(tabs).items.find((t) => t.id === a.tabId)!;
        handed = { tab_id: tab.id, request_id: tab.requestId, pinned: false, ...(a.draft ? { draft: a.draft } : {}) };
        return { label: OTHER, transfer_id: TRANSFER };
      },
      window_ready: () => (transfer ? { tab: handed, response: null } : null),
      request_get: ({ id }: Json) => ({ request: request(id), dirty: false, conflict: null }),
      request_save: ({ id }: Json) => ({ request: request(id), dirty: false, conflict: null }),
      request_save_as: ({ id }: Json) => ({ request_id: id, warnings: [] }),
    },
  );
}

/** This window: the workspace open, `tab` shown. */
async function source(tab: () => void) {
  mockCommands(backend('main', false));
  setWindowLabel('main');
  await workspace.open('/w');
  tab();
}

/** Unmounts the other window's app. */
let unmount: () => void = () => {};

/** The new window the tab moved to: a fresh load of the app booted on the transfer. */
async function target() {
  vi.resetModules();
  mockCommands(backend(OTHER, true));
  setWindowLabel(OTHER);
  const App = (await import('../../App.svelte')).default;
  const theirTabs = (await import('./tabs')).tabs;
  const { executeCommand } = await import('../commands');
  // The fresh app runs on its own Svelte runtime: mount it with the library loaded alongside it.
  const library = await import('@testing-library/svelte');
  unmount = library.cleanup;
  library.render(App);
  await waitFor(() => expect(get(theirTabs).items.map((t) => t.id)).toEqual([handed.tab_id]));
  return { theirTabs, executeCommand };
}

const savedTabs = () => calls('workspace_local_set').flatMap((c: Json) => (c.state ?? c).tabs.map((t: Json) => t.tab_id));
const present = (testid: string) =>
  waitFor(() => {
    const el = document.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
    if (!el) throw new Error(`no ${testid}`);
    return el;
  });

beforeEach(() => {
  handed = null;
  tabs.restore([], null);
});
afterEach(() => {
  unmount();
  tabs.restore([], null);
});

describe('moving a tab to another window', () => {
  it('an unsaved request travels with its name and place; there it is not saved with the tabs and Save asks where', async () => {
    await source(() => tabs.openUnsaved('tab-draft', DRAFT, 'Login', COLL));
    await detachTab('tab-draft');
    expect(calls('window_detach')).toEqual([{ tabId: 'tab-draft', draft: { name: 'Login', parent: COLL } }]);

    const { executeCommand } = await target();
    await new Promise((r) => setTimeout(r, 30));
    expect(savedTabs()).not.toContain('tab-draft');

    await executeCommand('save');
    await present('save-to-collection');
    await fireEvent.click(await present('stc-save'));
    await waitFor(() => expect(calls('request_save_as')).toEqual([{ id: DRAFT, parent: COLL, name: 'Login' }]));
    expect(calls('request_save')).toEqual([]);
  });

  it('a saved request travels without a draft and Save writes it in place', async () => {
    await source(() => tabs.openPinned(SAVED));
    const id = get(tabs).items[0]!.id;
    await detachTab(id);
    expect((calls('window_detach')[0] as Json).draft ?? null).toBeNull();

    const { theirTabs, executeCommand } = await target();
    expect(theirTabs.draftOf(id)).toBeUndefined();
    await executeCommand('save');
    await waitFor(() => expect(calls('request_save')).toEqual([{ id: SAVED }]));
    expect(document.querySelector('[data-testid="save-to-collection"]')).toBeNull();
  });
});
