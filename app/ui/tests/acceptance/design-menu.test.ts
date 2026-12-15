// Native context menus: the adapter over `@tauri-apps/api/menu` (built once,
// popped up at the pointer, kept alive until used/replaced/disposed, swappable
// backend), the Fluent keys behind it, and the menus each region hands to it.

import { fireEvent, screen, waitFor, within } from '@testing-library/svelte';
import { LogicalPosition } from '@tauri-apps/api/dpi';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { disposeContextMenus, setMenuBackend, showContextMenu, type MenuEntry } from '../../src/lib/native-menu';
import {
  ID,
  bootWorkspace,
  byTestId,
  calls,
  clipboard,
  contextMenu,
  defaultRequests,
  kv,
  lastCall,
  localeSources,
  menuIds,
  menuItem,
  menus,
  one,
  openMenu,
  openRequest,
  request,
  responseView,
  reveal,
  row,
  showResponse,
  tabRequestId,
  tabs,
  tr,
  userSettings,
  type Json,
} from './harness';

const native = vi.hoisted(() => {
  const made: { opts: Json; popup: ReturnType<typeof vi.fn>; close: ReturnType<typeof vi.fn> }[] = [];
  return {
    made,
    Menu: {
      new: vi.fn(async (opts: Json) => {
        const menu = { opts, popup: vi.fn(async () => undefined), close: vi.fn(async () => undefined) };
        made.push(menu);
        return menu;
      }),
    },
    MenuItem: { new: vi.fn(async (opts: Json) => ({ ...opts, close: vi.fn(async () => undefined) })) },
    PredefinedMenuItem: { new: vi.fn(async (opts: Json) => ({ predefined: opts, close: vi.fn(async () => undefined) })) },
  };
});

vi.mock('@tauri-apps/api/menu', () => ({
  Menu: native.Menu,
  MenuItem: native.MenuItem,
  PredefinedMenuItem: native.PredefinedMenuItem,
}));

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

// M2 adds move up/down (AC-22.c), open beside (AC-10.a) and open in new window (UC58) to request rows;
// M4 adds the code snippet (AC-14.d); M4R adds expand/collapse all before Delete (D38); M6B adds
// "Load Test…" after the window entries (D49).
const SIDEBAR_IDS = ['ctx-copy-curl', 'ctx-copy-snippet', 'ctx-copy-path', 'ctx-reveal', 'ctx-new-request', 'ctx-request-kind', 'ctx-rename', 'ctx-duplicate', 'ctx-save-template', 'ctx-move-up', 'ctx-move-down', 'ctx-open-beside', 'ctx-open-window', 'ctx-load-test', 'expand-all', 'collapse-all', 'ctx-delete'];
const SIDEBAR_KEYS = ['sidebar-copy-curl', 'sidebar-copy-snippet', 'sidebar-copy-path', 'sidebar-reveal', 'sidebar-new-request', 'ctx-request-kind', 'sidebar-rename', 'sidebar-duplicate', 'ctx-save-template', 'sidebar-move-up', 'sidebar-move-down', 'sidebar-open-beside', 'sidebar-open-window', 'sidebar-load-test', 'sidebar-expand-all', 'sidebar-collapse-all', 'sidebar-delete'];
// M2 adds open beside (AC-10.a), open in new window (AC-28.h) and detach (AC-28.e) to the tab menu.
const TAB_IDS = ['tab-pin', 'tab-close-others', 'tab-close-right', 'tab-close-all', 'tab-open-beside', 'tab-open-window', 'tab-detach'];
const KV_IDS = ['kv-copy-key', 'kv-copy-value', 'kv-toggle', 'kv-move-up', 'kv-move-down', 'kv-describe', 'kv-delete', 'kv-save-snippet', 'kv-insert-snippet'];
const VIEWER_IDS = ['viewer-copy', 'viewer-save', 'viewer-find', 'viewer-wrap'];
const NEW_KEYS = [
  'editor-kv-menu-copy-key',
  'editor-kv-menu-copy-value',
  'editor-kv-menu-enable',
  'editor-kv-menu-disable',
  'editor-kv-menu-move-up',
  'editor-kv-menu-move-down',
  'editor-kv-menu-describe',
  'editor-kv-menu-delete',
  'viewer-menu-find',
];

function keysOf(lang: string): Set<string> {
  const keys = new Set<string>();
  for (const [path, text] of Object.entries(localeSources())) {
    if (!path.includes(`/locales/${lang}/`)) continue;
    for (const line of text.split('\n')) {
      const m = line.match(/^([a-z][a-z0-9-]*)\s*=/);
      if (m) keys.add(m[1]);
    }
  }
  return keys;
}

function isSeparator(item: Json): boolean {
  return item?.item === 'Separator' || item?.predefined?.item === 'Separator';
}

const flush = () => new Promise((r) => setTimeout(r, 0));

describe('context menu adapter', () => {
  beforeEach(() => {
    setMenuBackend(null);
    disposeContextMenus();
    native.made.length = 0;
    native.Menu.new.mockClear();
    native.PredefinedMenuItem.new.mockClear();
  });

  afterEach(() => {
    disposeContextMenus();
  });

  it('builds one native menu with translated items and pops it up at the pointer', async () => {
    const action = vi.fn();
    await showContextMenu([{ id: 'a', label: 'Copy', action }], { x: 10, y: 20 });
    expect(native.Menu.new).toHaveBeenCalledTimes(1);
    const items = native.made[0].opts.items as Json[];
    expect(items).toHaveLength(1);
    expect(items[0]).toMatchObject({ id: 'a', text: 'Copy' });
    expect(items[0].enabled).not.toBe(false);
    expect(typeof items[0].action).toBe('function');
    expect(native.made[0].popup).toHaveBeenCalledTimes(1);
    const at = native.made[0].popup.mock.calls[0][0] as Json;
    expect(at).toBeInstanceOf(LogicalPosition);
    expect([at.x, at.y]).toEqual([10, 20]);
  });

  it('keeps the menu open after popup and closes it on action, on the next menu or on dispose', async () => {
    const action = vi.fn();
    await showContextMenu([{ id: 'a', label: 'A', action }], { x: 1, y: 1 });
    await flush();
    const first = native.made[0];
    expect(first.close).not.toHaveBeenCalled();
    await first.opts.items[0].action('a');
    expect(action).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(first.close).toHaveBeenCalled());

    await showContextMenu([{ id: 'b', label: 'B', action }], { x: 1, y: 1 });
    const second = native.made[1];
    await showContextMenu([{ id: 'c', label: 'C', action }], { x: 1, y: 1 });
    await waitFor(() => expect(second.close).toHaveBeenCalled());

    const third = native.made[2];
    expect(third.close).not.toHaveBeenCalled();
    disposeContextMenus();
    await waitFor(() => expect(third.close).toHaveBeenCalled());
  });

  it('a replaced backend receives the items and position; null restores the native one', async () => {
    const backend = vi.fn(async () => undefined);
    setMenuBackend(backend);
    const items: MenuEntry[] = [{ id: 'x', label: 'X', action: () => undefined }];
    await showContextMenu(items, { x: 3, y: 4 });
    expect(backend).toHaveBeenCalledWith(items, { x: 3, y: 4 });
    expect(native.Menu.new).not.toHaveBeenCalled();

    setMenuBackend(null);
    await showContextMenu(items, { x: 3, y: 4 });
    expect(native.Menu.new).toHaveBeenCalledTimes(1);
  });

  it('turns separators into native separators and disabled entries into disabled items', async () => {
    await showContextMenu(
      [
        { id: 'a', label: 'A', action: () => undefined },
        { separator: true },
        { id: 'b', label: 'B', enabled: false, action: () => undefined },
      ],
      { x: 0, y: 0 },
    );
    const items = native.made[0].opts.items as Json[];
    expect(items).toHaveLength(3);
    expect(isSeparator(items[1])).toBe(true);
    expect(items[2]).toMatchObject({ id: 'b', enabled: false });
  });

  it('an item of an earlier menu still runs its own action after another menu opened', async () => {
    const first = vi.fn();
    const second = vi.fn();
    await showContextMenu([{ id: 'go', label: 'Go', action: first }], { x: 0, y: 0 });
    await showContextMenu([{ id: 'go', label: 'Go', action: second }], { x: 0, y: 0 });
    await native.made[0].opts.items[0].action('go');
    expect(first).toHaveBeenCalledTimes(1);
    expect(second).not.toHaveBeenCalled();
  });

  it('the old HTML menu labels are gone from both languages', () => {
    for (const lang of ['en', 'vi']) {
      const keys = keysOf(lang);
      expect(keys.has('sidebar-menu-label'), lang).toBe(false);
      expect(keys.has('tabs-menu-label'), lang).toBe(false);
    }
  });

  it('every new menu label exists in English and Vietnamese', () => {
    const en = keysOf('en');
    const vi = keysOf('vi');
    expect(NEW_KEYS.filter((k) => !en.has(k))).toEqual([]);
    expect(NEW_KEYS.filter((k) => !vi.has(k))).toEqual([]);
  });
});

// ---------------------------------------------------------------- regions

// D45: tabs are located by `data-request-id`; `data-id` is the UI-generated tab id (D8).
function tab(id: string): HTMLElement {
  const t = tabs().find((el) => tabRequestId(el) === id);
  if (!t) throw new Error(`tab ${id} missing`);
  return t;
}

function kvRow(key: string): HTMLElement {
  const r = byTestId('kv-row').find((el) => el.dataset.key === key);
  if (!r) throw new Error(`kv-row ${key} not rendered`);
  return r;
}

function headerEdits(): Json[] {
  return (calls('request_edit' as never) as Json[]).map((a) => a.edit?.Headers).filter(Boolean);
}

async function select(ids: string[]) {
  const mod = /Mac/i.test(navigator.platform) ? { metaKey: true } : { ctrlKey: true };
  await fireEvent.click(await row(ids[0]));
  for (const id of ids.slice(1)) await fireEvent.click(await row(id), mod);
}

async function withHeaders() {
  const r = request(ID.list, 'List users', 'GET', 'https://api.x/users', { headers: [kv('A', '1'), kv('B', '2'), kv('C', '3')] });
  await bootWorkspace({ requests: { ...defaultRequests(), [ID.list]: r } });
  await openRequest(ID.list, true);
  await reveal('kv-row');
  await waitFor(() => kvRow('C'));
}

async function viewer(patch: Json = {}, world: Json = {}) {
  await bootWorkspace({ responseBody: '{"id": 1}', ...world });
  await showResponse(ID.list, responseView(patch));
  return reveal('response-body');
}

function noDomMenu() {
  expect(document.querySelectorAll('[role="menu"]').length).toBe(0);
  for (const id of [...SIDEBAR_IDS, ...TAB_IDS, ...VIEWER_IDS]) expect(one(id), id).toBeNull();
}

describe('sidebar menu', () => {
  it('a request row hands the full action list to the native menu', async () => {
    await bootWorkspace();
    const { menu, prevented } = await openMenu(await row(ID.list));
    expect(prevented).toBe(true);
    expect(menuIds(menu)).toEqual(SIDEBAR_IDS);
    SIDEBAR_IDS.forEach((id, i) => expect(menuItem(menu, id).label).toBe(tr('en', SIDEBAR_KEYS[i])));
    noDomMenu();
  });

  it('folder and collection rows have no copy-as-curl entry', async () => {
    await bootWorkspace();
    // Open beside/in window are request-only (AC-10.a, UC58); folders and collections are configurable
    // (M3 AC-11.a); a collection also offers its docs (AC-17.d); M4 adds import and export after "new
    // request" (M4C: the "Export as" submenu) and keeps the snippet request-only (AC-14.b, AC-14.d,
    // AC-14.e, M4C AC-16.a); every menu ends with expand/collapse all and Delete. Folders and collections
    // also take a new (nested) folder right after "new request". M5C runs them in the Runner (AC-17.b);
    // M6B load-tests them right after "run" (D49).
    const tail = ['expand-all', 'collapse-all', 'ctx-delete'];
    const placed = ['ctx-copy-curl', 'ctx-copy-snippet', 'ctx-request-kind', 'ctx-open-beside', 'ctx-open-window', 'ctx-load-test', 'ctx-save-template', ...tail];
    const base = SIDEBAR_IDS.filter((id) => !placed.includes(id)).flatMap((id) =>
      id === 'ctx-new-request' ? [id, 'ctx-new-template', 'ctx-new-folder', 'ctx-import', 'ctx-export'] : [id],
    );
    expect(menuIds((await openMenu(await row(ID.auth))).menu)).toEqual([...base, 'ctx-run', 'ctx-load-test', 'configure', ...tail]);
    expect(menuIds((await openMenu(await row(ID.users))).menu)).toEqual([
      ...base,
      'ctx-run',
      'ctx-load-test',
      'configure',
      'ctx-collection-docs',
      ...tail,
    ]);
  });

  it('copy-as-curl exports and copies; delete removes the whole selection', async () => {
    await bootWorkspace();
    await contextMenu(await row(ID.list), 'ctx-copy-curl');
    await waitFor(() => expect(lastCall('request_export_snippet')).toMatchObject({ id: ID.list, lang: 'curl' }));
    await waitFor(() => expect(clipboard.writeText).toHaveBeenCalledWith("curl 'https://api.x/users'"));

    await select([ID.list, ID.del]);
    await contextMenu(await row(ID.del), 'ctx-delete');
    await waitFor(() => expect(lastCall('item_delete')).toEqual({ ids: [ID.list, ID.del] }));
  });

  it('an action from an earlier menu acts on the row it was opened for', async () => {
    await bootWorkspace();
    const first = (await openMenu(await row(ID.list))).menu;
    await openMenu(await row(ID.stats));
    await menuItem(first, 'ctx-copy-path').action();
    await waitFor(() => expect(lastCall('item_path')).toMatchObject({ id: ID.list }));
  });

  it('labels follow the interface language', async () => {
    await bootWorkspace({ settings: userSettings({ language: 'vi' }) });
    const { menu } = await openMenu(await row(ID.list));
    expect(menuItem(menu, 'ctx-rename').label).toBe(tr('vi', 'sidebar-rename'));
    expect(tr('vi', 'sidebar-rename')).not.toBe(tr('en', 'sidebar-rename'));
  });
});

describe('tab menu', () => {
  it('a tab hands pin and close actions to the native menu; a pinned tab offers unpin', async () => {
    await bootWorkspace();
    for (const id of [ID.login, ID.list, ID.stats]) await openRequest(id, true);
    const { menu, prevented } = await openMenu(tab(ID.stats));
    expect(prevented).toBe(true);
    expect(menuIds(menu)).toEqual(TAB_IDS);
    expect(menuItem(menu, 'tab-pin').label).toBe(tr('en', 'tabs-pin'));
    noDomMenu();

    await menuItem(menu, 'tab-pin').action();
    await waitFor(() => expect(tab(ID.stats).hasAttribute('data-pinned')).toBe(true));
    const again = (await openMenu(tab(ID.stats))).menu;
    expect(menuItem(again, 'tab-pin').label).toBe(tr('en', 'tabs-unpin'));
  });
});

describe('key-value menu', () => {
  it('a row hands copy, toggle, move and delete actions to the native menu', async () => {
    await withHeaders();
    const { menu, prevented } = await openMenu(kvRow('B'));
    expect(prevented).toBe(true);
    expect(menuIds(menu)).toEqual(KV_IDS);
    expect(menuItem(menu, 'kv-toggle').label).toBe(tr('en', 'editor-kv-menu-disable'));
    noDomMenu();

    await menuItem(menu, 'kv-copy-value').action();
    await waitFor(() => expect(clipboard.writeText).toHaveBeenCalledWith('2'));

    await menuItem(menu, 'kv-toggle').action();
    await waitFor(() =>
      expect(headerEdits().at(-1)).toEqual([
        expect.objectContaining({ key: 'A', enabled: true }),
        expect.objectContaining({ key: 'B', enabled: false }),
        expect.objectContaining({ key: 'C', enabled: true }),
      ]),
    );
    await waitFor(() => kvRow('B'));
    expect(menuItem((await openMenu(kvRow('B'))).menu, 'kv-toggle').label).toBe(tr('en', 'editor-kv-menu-enable'));

    await contextMenu(kvRow('C'), 'kv-delete');
    await waitFor(() => expect(headerEdits().at(-1).map((h: Json) => h.key)).toEqual(['A', 'B']));
  });

  it('cannot move the first row up or the last row down', async () => {
    await withHeaders();
    const first = (await openMenu(kvRow('A'))).menu;
    expect(menuItem(first, 'kv-move-up').enabled).toBe(false);
    expect(menuItem(first, 'kv-move-down').enabled).not.toBe(false);
    const last = (await openMenu(kvRow('C'))).menu;
    expect(menuItem(last, 'kv-move-down').enabled).toBe(false);
    expect(menuItem(last, 'kv-move-up').enabled).not.toBe(false);
  });
});

describe('response body menu', () => {
  it('the body hands copy, save, find and wrap to the native menu', async () => {
    const body = await viewer();
    const { menu, prevented } = await openMenu(body);
    expect(prevented).toBe(true);
    expect(menuIds(menu)).toEqual(VIEWER_IDS);
    expect(menuItem(menu, 'viewer-find').label).toBe(tr('en', 'viewer-menu-find'));
    noDomMenu();

    await menuItem(menu, 'viewer-find').action();
    await screen.findByTestId('resp-search');

    const wrapped = () => one('response-body')?.hasAttribute('data-wrap');
    const before = wrapped();
    await contextMenu(await reveal('response-body'), 'viewer-wrap');
    await waitFor(() => expect(wrapped()).toBe(!before));
  });

  it('copy is disabled in hex mode', async () => {
    await viewer(
      { body: { len: 6, mime: 'application/octet-stream', is_text: false, wire_len: null }, headers: [['Content-Type', 'application/octet-stream']] },
      { handlers: { response_bytes: () => btoa('\x89PNG\r\n') } },
    );
    await fireEvent.change(await reveal('resp-view'), { target: { value: 'hex' } });
    await waitFor(() => expect(lastCall('response_bytes')).toBeTruthy());
    const { menu } = await openMenu(await reveal('response-body'));
    expect(menuItem(menu, 'viewer-copy').enabled).toBe(false);
  });

  it('copy of a text body is enabled until the view switches to hex', async () => {
    await viewer({}, { handlers: { response_bytes: () => btoa('{"id": 1}') } });
    expect(menuItem((await openMenu(await reveal('response-body'))).menu, 'viewer-copy').enabled).not.toBe(false);
    await fireEvent.change(await reveal('resp-view'), { target: { value: 'hex' } });
    await waitFor(() => expect(lastCall('response_bytes')).toBeTruthy());
    const { menu } = await openMenu(await reveal('response-body'));
    expect(menuItem(menu, 'viewer-copy').enabled).toBe(false);
  });
});

describe('menu regions', () => {
  it('no region renders its own menu element', async () => {
    await withHeaders();
    await openMenu(await row(ID.list));
    await openMenu(tabs()[0]);
    await openMenu(kvRow('A'));
    noDomMenu();
    expect(menus.length).toBe(3);
    expect(within(document.body).queryAllByRole('menu')).toEqual([]);
  });
});
