import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it } from 'vitest';
import App from '../../../App.svelte';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { LocalState_Serialize } from '../../bindings';
import type { CommandName } from '../../ipc';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { tabs } from '../../stores/tabs';
import { toasts } from '../../stores/toasts';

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

function world(local: LocalState_Serialize): Handlers {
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
    settings_get: () => settings,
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
    request_export_curl: () => "curl 'https://api.x/'",
    request_send: () => null,
    request_cancel: () => true,
    response_text: () => ({ start: 0, lines: [], total_lines: 0 }),
    response_bytes: () => '',
    response_search: () => [],
    response_save: () => 0,
    response_close: () => null,
  };
}

const NO_TABS: LocalState_Serialize = { open_tabs: [], active_tab: null, active_env: null };

async function boot(local: LocalState_Serialize = NO_TABS) {
  cleanup();
  drafts.clear();
  mockCommands(world(local));
  render(App);
  await waitFor(() => expect(calls('workspace_local_get').length).toBeGreaterThan(0));
  await waitFor(() => expect(calls('workspace_dirty').length).toBeGreaterThan(0));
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
  return Array.from(document.querySelectorAll<HTMLElement>('[data-testid="tab"][data-id]'));
}

function tabEl(id: string): HTMLElement | null {
  return tabEls().find((el) => el.dataset.id === id) ?? null;
}

/** Tab ids in on-screen order. */
function order(): string[] {
  return tabEls().map((el) => el.dataset.id ?? '');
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

function press(key: string, code: string) {
  fireEvent.keyDown(document.activeElement ?? document.body, { key, code, ctrlKey: true, bubbles: true });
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
      expect(previews.map((el) => el.dataset.id)).toEqual([B]);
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
    await waitFor(() => expect(get(tabs).items.map((t) => t.id)).toEqual([C, A, B]));
    expect(order()).toEqual([C, A, B]);
  });
});

// ---------------------------------------------------------------- Mod+1…9

describe('Mod+digit', () => {
  it('Mod+2 activates the second tab', async () => {
    await boot();
    await openThree();
    press('2', 'Digit2');
    await waitFor(() => expect(has(tabEl(B), 'data-active')).toBe(true));
    expect(tabEls().filter((el) => has(el, 'data-active'))).toHaveLength(1);
  });

  it('Mod+9 activates the last tab when fewer than nine are open', async () => {
    await boot();
    await openThree();
    tabs.activate(A);
    await waitFor(() => expect(has(tabEl(A), 'data-active')).toBe(true));
    press('9', 'Digit9');
    await waitFor(() => expect(has(tabEl(C), 'data-active')).toBe(true));
    expect(tabEls().filter((el) => has(el, 'data-active'))).toHaveLength(1);
  });
});

// ---------------------------------------------------------------- closing a dirty tab

describe('closing a dirty tab asks first', () => {
  async function dirtyB() {
    await boot();
    await openThree();
    tabs.activate(B);
    edit(B);
    await waitFor(() => expect(has(tabEl(B), 'data-dirty')).toBe(true));
  }

  it('Mod+W on a clean tab closes it without asking', async () => {
    await boot();
    await openThree();
    tabs.activate(C);
    press('w', 'KeyW');
    await waitFor(() => expect(order()).toEqual([A, B]));
    expect(one('confirm-dialog')).toBeNull();
  });

  it('Mod+W on a dirty tab asks; Save calls request_save({id}) then closes', async () => {
    await dirtyB();
    press('w', 'KeyW');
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
    press('w', 'KeyW');
    await waitFor(() => expect(one('confirm-dialog')).not.toBeNull());
    await fireEvent.click(one('confirm-discard')!);
    await waitFor(() => expect(tabEl(B)).toBeNull());
    expect(last('request_discard')).toEqual({ id: B });
    expect(calls('request_save')).toHaveLength(0);
    expect(order()).toEqual([A, C]);
  });

  it('Cancel calls nothing and keeps the dirty tab', async () => {
    await dirtyB();
    press('w', 'KeyW');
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

describe('session restore through workspace_local_get / workspace_local_set', () => {
  it('restores tabs by id with the active tab and pins', async () => {
    await boot({ open_tabs: [{ id: A, pinned: false }, { id: B, pinned: true }], active_tab: A, active_env: null });
    await waitFor(() => expect(order()).toEqual([B, A]));
    expect(has(tabEl(B), 'data-pinned')).toBe(true);
    expect(has(tabEl(A), 'data-pinned')).toBe(false);
    expect(has(tabEl(A), 'data-active')).toBe(true);
    expect(has(tabEl(B), 'data-active')).toBe(false);
  });

  it('skips a saved id that no longer exists, without a toast', async () => {
    await boot({ open_tabs: [{ id: GONE, pinned: false }, { id: C, pinned: false }], active_tab: GONE, active_env: null });
    await waitFor(() => expect(order()).toEqual([C]));
    expect(tabEl(GONE)).toBeNull();
    await new Promise((r) => setTimeout(r, 20));
    expect(get(toasts)).toEqual([]);
  });

  it('every tab change saves LocalState { open_tabs: [{id, pinned}], active_tab, active_env }', async () => {
    await boot();
    tabs.openPinned(A);
    await waitFor(() =>
      expect(last('workspace_local_set')).toEqual({ local: { open_tabs: [{ id: A, pinned: false }], active_tab: A, active_env: null } }),
    );
    tabs.openPinned(B);
    await waitFor(() =>
      expect(last('workspace_local_set')).toEqual({
        local: { open_tabs: [{ id: A, pinned: false }, { id: B, pinned: false }], active_tab: B, active_env: null },
      }),
    );
    await menu(B, 'tab-pin');
    await waitFor(() =>
      expect(last('workspace_local_set')).toEqual({
        local: { open_tabs: [{ id: B, pinned: true }, { id: A, pinned: false }], active_tab: B, active_env: null },
      }),
    );
  });
});
