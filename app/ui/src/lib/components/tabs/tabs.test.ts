import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { WindowLocalState_Serialize } from '../../bindings';
import type { CommandName } from '../../ipc';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { tabs } from '../../stores/tabs';
import { notify } from '../../stores/notify';
import { workspace } from '../../stores/workspace';
import ConfirmDialog from '../common/ConfirmDialog.svelte';
import TabBar from './TabBar.svelte';

// ---------------------------------------------------------------- mocked world: requests A, B, C

const COL = '01HXTABSC00000000000000C01';
const A = '01HXTABSRA0000000000000RA1';
const B = '01HXTABSRB0000000000000RB1';
const C = '01HXTABSRC0000000000000RC1';
const GONE = '01HXTABSGONE00000000000GN1';

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

const node = (id: string, name: string) => ({ id, kind: 'Request', name, method: 'GET', url: `https://api.x/${name}`, children: [] });

const tree = {
  root: '/w',
  name: 'Tabs WS',
  read_only: false,
  nodes: [{ id: COL, kind: 'Collection', name: 'Users', method: null, url: null, children: [node(A, 'a'), node(B, 'b'), node(C, 'c')] }],
};

function request(id: string) {
  return {
    id,
    name: id,
    method: 'GET',
    url: 'https://api.x/',
    params: [],
    path_params: [],
    headers: [],
    disabled_auto_headers: [],
    body: { type: 'none' },
    auth: { type: 'inherit' },
    settings: {},
  };
}

/** Requests with unsaved edits, as the engine sees them. */
const drafts = new Set<string>();

/** Edits request `id`: the engine keeps a draft and the tab is marked dirty. */
function edit(id: string) {
  drafts.add(id);
  tabs.markDirty(id);
}

function world(local: WindowLocalState_Serialize): Handlers {
  const settings = {
    language: 'en',
    theme: 'Light',
    editor_font: null,
    editor_font_size: 13,
    ui_zoom_pct: 100,
    layout: { orientation: 'Vertical', sidebar_visible: true, sidebar_px: 260, split_ratio: 0.5 },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2097152,
    allow_outside_workspace: false,
    recent_workspaces: ['/w'],
  };
  const draft = (a: any) => ({ request: request(a?.id ?? A), dirty: drafts.has(a?.id), conflict: null });
  const settle = (a: any) => {
    drafts.delete(a?.id);
    return draft(a);
  };
  const explain = {
    effective: { timeout_ms: 0, follow_redirects: true, max_redirects: 10, verify_tls: true, proxy: null, client_cert: null, spill_bytes: 10485760 },
    sources: { timeout_ms: 'Default', follow_redirects: 'Default', max_redirects: 'Default', verify_tls: 'Default', proxy: 'Default', client_cert: 'Default', spill_bytes: 'Default' },
    levels: [],
  };
  return {
    app_info: () => ({ version: '0.1.0', system_locale: 'en-US', settings_path: '/data/settings.json', data_dir: '/data', startup_ms: 1 }),
    app_reveal_data_dir: () => null,
    settings_get: () => ({ settings, revision: 0 }),
    settings_set: () => null,
    workspace_open: () => ({ tree, warnings: [] }),
    workspace_create: () => ({ tree, warnings: [] }),
    workspace_tree: () => tree,
    workspace_recent: () => settings.recent_workspaces,
    workspace_local_get: () => local,
    workspace_local_set: () => null,
    workspace_dirty: () => [...drafts],
    workspace_relative_path: (a) => a.path,
    item_create: () => [A, tree],
    item_rename: () => tree,
    item_delete: () => ({ undo: 1, tree }),
    item_restore: () => tree,
    item_duplicate: () => [A, tree],
    item_move: () => tree,
    item_path: () => '/w/users/a.req.yaml',
    item_reveal: () => null,
    settings_explain: () => explain,
    settings_set_level: () => explain,
    request_get: draft,
    request_edit: draft,
    request_save: settle,
    request_discard: settle,
    request_resolve_conflict: draft,
    request_auto_headers: () => [],
    request_bulk_to_text: () => '',
    request_bulk_from_text: () => [],
    request_format_body: (a) => a.text,
    request_import_curl: () => [draft({ id: A }), []],
    request_export_snippet: () => ({ text: "curl 'https://api.x/'", warnings: [] }),
    request_send: () => null,
    request_cancel: () => true,
    response_text: () => ({ start: 0, lines: [], total_lines: 0 }),
    response_bytes: () => '',
    response_search: () => [],
    response_save: () => 0,
    response_close: () => null,
  };
}

const NO_TABS: WindowLocalState_Serialize = { tabs: [], focused_pane: 'primary' };

/** Opens the workspace with `local` as this window's saved tabs and shows the tab bar and the close question. */
async function boot(local: WindowLocalState_Serialize = NO_TABS) {
  cleanup();
  drafts.clear();
  mockCommands(world(local));
  tabs.restore([], null);
  await workspace.open('/w');
  render(TabBar);
  render(ConfirmDialog);
}

/** Opens A, B, C as permanent tabs, in that order. */
async function openThree() {
  tabs.openPinned(A);
  tabs.openPinned(B);
  tabs.openPinned(C);
  await waitFor(() => expect(order()).toEqual([A, B, C]));
}

// ---------------------------------------------------------------- DOM helpers

function one(id: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

function tabEls(): HTMLElement[] {
  return Array.from(document.querySelectorAll<HTMLElement>('[data-testid="tab"][data-request-id]'));
}

function tabEl(requestId: string): HTMLElement | null {
  return tabEls().find((el) => el.dataset.requestId === requestId) ?? null;
}

/** Requests of the tabs in on-screen order. */
function order(): string[] {
  return tabEls().map((el) => el.dataset.requestId ?? '');
}

/** Asks to close the active tab, like Mod+W. */
function closeActive() {
  tabs.requestClose(get(tabs).active!);
}

const has = (el: HTMLElement | null, attr: string) => Boolean(el?.hasAttribute(attr));

/** Opens the menu of tab `id` through a recording menu backend and runs the action of `item`. */
async function menu(id: string, item: string) {
  const tab = tabEl(id);
  expect(tab).not.toBeNull();
  const shown: MenuEntry[][] = [];
  setMenuBackend(async (items) => {
    shown.push(items);
  });
  try {
    await fireEvent.contextMenu(tab!);
    await waitFor(() => expect(shown).toHaveLength(1));
  } finally {
    setMenuBackend(null);
  }
  const entry = shown[0].find((e) => 'id' in e && e.id === item);
  if (!entry || !('id' in entry)) throw new Error(`tab menu has no ${item}`);
  await entry.action();
}

function last(cmd: CommandName): any {
  const all = calls(cmd) as any[];
  return all[all.length - 1];
}

/** Tab id of the tab showing request `requestId`. */
function tabIdOf(requestId: string): string {
  return get(tabs).items.find((t) => t.requestId === requestId)!.id;
}

/** A minimal DataTransfer: jsdom has none. */
function dataTransfer() {
  const data = new Map<string, string>();
  return {
    data,
    dropEffect: 'move',
    effectAllowed: 'all',
    types: [] as string[],
    setData(type: string, value: string) {
      data.set(type, value);
    },
    getData: (type: string) => data.get(type) ?? '',
    clearData() {
      data.clear();
    },
    setDragImage() {},
  };
}

afterEach(() => cleanup());

// ---------------------------------------------------------------- preview / permanent / dirty / pin

describe('preview and permanent tabs', () => {
  it('opening A then B as preview leaves exactly one preview tab, B', async () => {
    await boot();
    tabs.openPreview(A);
    tabs.openPreview(B);
    await waitFor(() => {
      const previews = tabEls().filter((el) => has(el, 'data-preview'));
      expect(previews.map((el) => el.dataset.requestId)).toEqual([B]);
    });
    expect(tabEl(A)).toBeNull();
  });

  it('double-clicking the preview tab makes it permanent in place', async () => {
    await boot();
    tabs.openPinned(A);
    tabs.openPreview(B);
    await waitFor(() => expect(has(tabEl(B), 'data-preview')).toBe(true));
    await fireEvent.dblClick(tabEl(B)!);
    await waitFor(() => expect(has(tabEl(B), 'data-preview')).toBe(false));
    expect(order()).toEqual([A, B]);
  });

  it('editing the preview tab makes it permanent in place and shows it dirty', async () => {
    await boot();
    tabs.openPinned(A);
    tabs.openPreview(B);
    await waitFor(() => expect(has(tabEl(B), 'data-preview')).toBe(true));
    expect(has(tabEl(B), 'data-dirty')).toBe(false);
    edit(B);
    await waitFor(() => expect(has(tabEl(B), 'data-dirty')).toBe(true));
    expect(has(tabEl(B), 'data-preview')).toBe(false);
    expect(order()).toEqual([A, B]);
  });

  it('pinning a tab from its menu moves it to the left group', async () => {
    await boot();
    await openThree();
    expect(has(tabEl(C), 'data-pinned')).toBe(false);
    await menu(C, 'tab-pin');
    await waitFor(() => expect(order()).toEqual([C, A, B]));
    expect(has(tabEl(C), 'data-pinned')).toBe(true);
    expect(has(tabEl(A), 'data-pinned')).toBe(false);
  });
});

// ---------------------------------------------------------------- close others / right / all

describe('closing from the tab menu', () => {
  it('close others keeps only that tab', async () => {
    await boot();
    await openThree();
    await menu(B, 'tab-close-others');
    await waitFor(() => expect(order()).toEqual([B]));
  });

  it('close to the right keeps the tab and those left of it', async () => {
    await boot();
    await openThree();
    await menu(A, 'tab-close-right');
    await waitFor(() => expect(order()).toEqual([A]));
  });

  it('close all closes every tab', async () => {
    await boot();
    await openThree();
    await menu(B, 'tab-close-all');
    await waitFor(() => expect(order()).toEqual([]));
  });
});

// ---------------------------------------------------------------- reorder

describe('drag to reorder', () => {
  it('dropping C on A puts C first, in the store and on screen', async () => {
    await boot();
    await openThree();
    const dt = dataTransfer();
    await fireEvent.dragStart(tabEl(C)!, { dataTransfer: dt });
    await fireEvent.dragEnter(tabEl(A)!, { dataTransfer: dt });
    await fireEvent.dragOver(tabEl(A)!, { dataTransfer: dt });
    await fireEvent.drop(tabEl(A)!, { dataTransfer: dt });
    await fireEvent.dragEnd(tabEl(C)!, { dataTransfer: dt });
    await waitFor(() => expect(get(tabs).items.map((t) => t.requestId)).toEqual([C, A, B]));
    expect(order()).toEqual([C, A, B]);
  });
});

// Mod+1…9 go through the command catalog (T14) and the app (T20); the tab bar has no key handler of its own.

// ---------------------------------------------------------------- closing a dirty tab

describe('closing a dirty tab asks first', () => {
  async function dirtyB() {
    await boot();
    await openThree();
    tabs.openPinned(B);
    edit(B);
    await waitFor(() => expect(has(tabEl(B), 'data-dirty')).toBe(true));
  }

  it('Mod+W on a clean tab closes it without asking', async () => {
    await boot();
    await openThree();
    tabs.openPinned(C);
    closeActive();
    await waitFor(() => expect(order()).toEqual([A, B]));
    expect(one('confirm-dialog')).toBeNull();
  });

  it('Mod+W on a dirty tab asks; Save calls request_save({id}) then closes', async () => {
    await dirtyB();
    closeActive();
    await waitFor(() => expect(one('confirm-dialog')).not.toBeNull());
    expect(tabEl(B)).not.toBeNull();
    await fireEvent.click(one('confirm-save')!);
    await waitFor(() => expect(tabEl(B)).toBeNull());
    expect(last('request_save')).toEqual({ id: B });
    expect(calls('request_discard')).toHaveLength(0);
    expect(one('confirm-dialog')).toBeNull();
  });

  it("Don't save calls request_discard({id}) then the tab disappears", async () => {
    await dirtyB();
    closeActive();
    await waitFor(() => expect(one('confirm-dialog')).not.toBeNull());
    await fireEvent.click(one('confirm-discard')!);
    await waitFor(() => expect(tabEl(B)).toBeNull());
    expect(last('request_discard')).toEqual({ id: B });
    expect(calls('request_save')).toHaveLength(0);
    expect(order()).toEqual([A, C]);
  });

  it('Cancel calls nothing and keeps the dirty tab', async () => {
    await dirtyB();
    closeActive();
    await waitFor(() => expect(one('confirm-dialog')).not.toBeNull());
    await fireEvent.click(one('confirm-cancel')!);
    await waitFor(() => expect(one('confirm-dialog')).toBeNull());
    expect(calls('request_save')).toHaveLength(0);
    expect(calls('request_discard')).toHaveLength(0);
    expect(order()).toEqual([A, B, C]);
    expect(has(tabEl(B), 'data-dirty')).toBe(true);
  });
});

// ---------------------------------------------------------------- session restore

describe("session restore through this window's workspace_local_get / workspace_local_set", () => {
  it('restores tabs with their tab ids, the active tab and pins', async () => {
    await boot({
      tabs: [
        { tab_id: 'tab-a', request_id: A, pinned: false },
        { tab_id: 'tab-b', request_id: B, pinned: true },
      ],
      active_tab: 'tab-a',
      focused_pane: 'primary',
    });
    await waitFor(() => expect(order()).toEqual([B, A]));
    expect(tabEl(A)!.dataset.id).toBe('tab-a');
    expect(has(tabEl(B), 'data-pinned')).toBe(true);
    expect(has(tabEl(A), 'data-pinned')).toBe(false);
    expect(has(tabEl(A), 'data-active')).toBe(true);
    expect(has(tabEl(B), 'data-active')).toBe(false);
  });

  it('skips a saved request that no longer exists, without a toast', async () => {
    await boot({
      tabs: [
        { tab_id: 'tab-gone', request_id: GONE, pinned: false },
        { tab_id: 'tab-c', request_id: C, pinned: false },
      ],
      active_tab: 'tab-gone',
      focused_pane: 'primary',
    });
    await waitFor(() => expect(order()).toEqual([C]));
    expect(tabEl(GONE)).toBeNull();
    await new Promise((r) => setTimeout(r, 20));
    expect(get(notify.errors)).toEqual([]);
  });

  it('every tab change saves the window state { tabs: [{tab_id, request_id, pinned}], active_tab, panes }', async () => {
    await boot();
    const a = tabs.openPinned(A);
    const panes = { secondary_tab: null, focused_pane: 'primary' };
    await waitFor(() =>
      expect(last('workspace_local_set')).toEqual({ state: { tabs: [{ tab_id: a, request_id: A, pinned: false }], active_tab: a, ...panes } }),
    );
    const b = tabs.openPinned(B);
    await waitFor(() =>
      expect(last('workspace_local_set')).toEqual({
        state: {
          tabs: [
            { tab_id: a, request_id: A, pinned: false },
            { tab_id: b, request_id: B, pinned: false },
          ],
          active_tab: b,
          ...panes,
        },
      }),
    );
    expect(tabIdOf(B)).toBe(b);
    await menu(B, 'tab-pin');
    await waitFor(() =>
      expect(last('workspace_local_set')).toEqual({
        state: {
          tabs: [
            { tab_id: b, request_id: B, pinned: true },
            { tab_id: a, request_id: A, pinned: false },
          ],
          active_tab: b,
          ...panes,
        },
      }),
    );
  });

  it('a tab id differs from its request id and from the tab id of the same request opened again', async () => {
    await boot();
    const first = tabs.openPinned(A);
    expect(first).not.toBe(A);
    tabs.close(first);
    expect(tabs.openPinned(A)).not.toBe(first);
  });
});
