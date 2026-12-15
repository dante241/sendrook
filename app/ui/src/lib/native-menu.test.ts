import { LogicalPosition } from '@tauri-apps/api/dpi';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

type NativeItem = Record<string, unknown> & { action?: (id: string) => unknown };
type FakeMenu = { opts: { items?: NativeItem[] }; popup: ReturnType<typeof vi.fn>; close: ReturnType<typeof vi.fn> };

const tauri = vi.hoisted(() => {
  const menus: FakeMenu[] = [];
  const separators: unknown[] = [];
  const checkItems: NativeItem[] = [];
  return { menus, separators, checkItems };
});

vi.mock('@tauri-apps/api/menu', () => {
  const Menu = {
    new: vi.fn(async (opts: { items?: NativeItem[] } = {}) => {
      const menu: FakeMenu = {
        opts,
        popup: vi.fn(async () => {}),
        close: vi.fn(async () => {}),
      };
      tauri.menus.push(menu);
      return menu;
    }),
  };
  const PredefinedMenuItem = {
    new: vi.fn(async (opts: { item?: unknown } = {}) => {
      const sep = { predefined: true, ...opts, close: vi.fn(async () => {}) };
      tauri.separators.push(sep);
      return sep;
    }),
  };
  const CheckMenuItem = {
    new: vi.fn(async (opts: NativeItem = {}) => {
      const item: NativeItem = { ...opts, kind: 'Check', close: vi.fn(async () => {}) };
      tauri.checkItems.push(item);
      return item;
    }),
  };
  return { Menu, PredefinedMenuItem, CheckMenuItem, MenuItem: { new: vi.fn() } };
});

import { Menu } from '@tauri-apps/api/menu';
import {
  disposeContextMenus,
  openContextMenu,
  setMenuBackend,
  showContextMenu,
  type MenuEntry,
} from './native-menu';

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

function nativeItems(menu: FakeMenu): NativeItem[] {
  return (menu.opts.items ?? []) as NativeItem[];
}

function isSeparator(item: unknown): boolean {
  const rec = item as Record<string, unknown>;
  if (rec?.item === 'Separator') return true;
  return tauri.separators.includes(item) && (rec as { item?: unknown }).item === 'Separator';
}

beforeEach(() => {
  tauri.menus.length = 0;
  tauri.separators.length = 0;
  tauri.checkItems.length = 0;
});

afterEach(() => {
  disposeContextMenus();
  setMenuBackend(null);
});

describe('tauri backend', () => {
  it('builds one native menu from the entries and pops it up at the logical position', async () => {
    const action = vi.fn();
    await showContextMenu([{ id: 'a', label: 'Copy', action }], { x: 10, y: 20 });

    expect(tauri.menus).toHaveLength(1);
    const [menu] = tauri.menus;
    const items = nativeItems(menu);
    expect(items).toHaveLength(1);
    expect(items[0]).toMatchObject({ id: 'a', text: 'Copy' });
    expect(items[0].enabled).not.toBe(false);
    expect(typeof items[0].action).toBe('function');

    expect(menu.popup).toHaveBeenCalledTimes(1);
    const at = menu.popup.mock.calls[0][0] as LogicalPosition;
    expect(at).toBeInstanceOf(LogicalPosition);
    expect(at.x).toBe(10);
    expect(at.y).toBe(20);
  });

  it('passes the translated label through untouched as the item text', async () => {
    await showContextMenu([{ id: 'ctx-rename', label: 'Đổi tên', action: () => {} }], { x: 0, y: 0 });
    expect(nativeItems(tauri.menus[0])[0]).toMatchObject({ id: 'ctx-rename', text: 'Đổi tên' });
  });

  it('runs the entry action when the native item is picked', async () => {
    const action = vi.fn();
    await showContextMenu([{ id: 'a', label: 'Copy', action }], { x: 1, y: 2 });
    await nativeItems(tauri.menus[0])[0].action?.('a');
    await flush();
    expect(action).toHaveBeenCalledTimes(1);
  });

  it('keeps the menu open after popup until an action runs', async () => {
    await showContextMenu([{ id: 'a', label: 'Copy', action: () => {} }], { x: 1, y: 2 });
    await flush();
    const [menu] = tauri.menus;
    expect(menu.close).not.toHaveBeenCalled();

    await nativeItems(menu)[0].action?.('a');
    await flush();
    expect(menu.close).toHaveBeenCalled();
  });

  it('closes the previous menu when a new one is shown', async () => {
    await showContextMenu([{ id: 'a', label: 'A', action: () => {} }], { x: 1, y: 2 });
    await showContextMenu([{ id: 'b', label: 'B', action: () => {} }], { x: 3, y: 4 });
    await flush();
    const [first, second] = tauri.menus;
    expect(first.close).toHaveBeenCalled();
    expect(second.close).not.toHaveBeenCalled();
  });

  it('closes the open menu on dispose', async () => {
    await showContextMenu([{ id: 'a', label: 'A', action: () => {} }], { x: 1, y: 2 });
    const [menu] = tauri.menus;
    expect(menu.close).not.toHaveBeenCalled();
    disposeContextMenus();
    await flush();
    expect(menu.close).toHaveBeenCalled();
  });

  it('maps a separator entry to a native separator', async () => {
    await showContextMenu(
      [
        { id: 'a', label: 'A', action: () => {} },
        { separator: true },
        { id: 'b', label: 'B', action: () => {} },
      ],
      { x: 0, y: 0 },
    );
    const items = nativeItems(tauri.menus[0]);
    expect(items).toHaveLength(3);
    expect(isSeparator(items[1])).toBe(true);
    expect(items[0]).toMatchObject({ id: 'a' });
    expect(items[2]).toMatchObject({ id: 'b' });
  });

  it('maps an edit command entry to the native predefined item with its label, closed with the menu', async () => {
    await showContextMenu([{ predefined: 'Paste', label: 'Dán' }], { x: 0, y: 0 });
    const [paste] = nativeItems(tauri.menus[0]);
    expect(paste).toMatchObject({ predefined: true, item: 'Paste', text: 'Dán' });
    disposeContextMenus();
    expect(paste.close).toHaveBeenCalled();
  });

  it('maps a disabled entry to a disabled native item', async () => {
    await showContextMenu(
      [
        { id: 'on', label: 'On', action: () => {} },
        { id: 'off', label: 'Off', enabled: false, action: () => {} },
      ],
      { x: 0, y: 0 },
    );
    const items = nativeItems(tauri.menus[0]);
    expect(items[0].enabled).not.toBe(false);
    expect(items[1]).toMatchObject({ id: 'off', enabled: false });
  });

  it('runs the action captured by an earlier menu even after a newer menu opened', async () => {
    const targetA = { row: 'A' };
    const targetB = { row: 'B' };
    const seen: unknown[] = [];
    await showContextMenu([{ id: 'del', label: 'Delete', action: () => void seen.push(targetA) }], { x: 0, y: 0 });
    await showContextMenu([{ id: 'del', label: 'Delete', action: () => void seen.push(targetB) }], { x: 5, y: 5 });

    const fromA = nativeItems(tauri.menus[0])[0].action;
    await fromA?.('del');
    await flush();
    expect(seen).toEqual([targetA]);
  });

  it('maps an entry carrying a checked state to a native check item', async () => {
    const action = vi.fn();
    const wrap = { id: 'viewer-wrap', label: 'Wrap lines', checked: true, action };
    await showContextMenu([{ id: 'copy', label: 'Copy', action: () => {} }, wrap], { x: 0, y: 0 });

    expect(tauri.checkItems).toHaveLength(1);
    const [check] = tauri.checkItems;
    expect(check).toMatchObject({ id: 'viewer-wrap', text: 'Wrap lines', checked: true });
    expect(check.enabled).not.toBe(false);
    expect(typeof check.action).toBe('function');
    const items = nativeItems(tauri.menus[0]);
    expect(items).toHaveLength(2);
    expect(items[1]).toBe(check);
    expect(items[0]).toMatchObject({ id: 'copy', text: 'Copy' });
    expect(items[0]).not.toHaveProperty('checked');
  });

  it('an unchecked state still makes a check item, and a disabled one stays disabled', async () => {
    const off = { id: 'w', label: 'Wrap', checked: false, enabled: false, action: () => {} };
    await showContextMenu([off], { x: 0, y: 0 });
    expect(tauri.checkItems).toHaveLength(1);
    expect(tauri.checkItems[0]).toMatchObject({ id: 'w', text: 'Wrap', checked: false, enabled: false });
  });

  it('entries without a checked state never become check items', async () => {
    await showContextMenu(
      [
        { id: 'a', label: 'A', action: () => {} },
        { separator: true },
        { id: 'b', label: 'B', enabled: false, action: () => {} },
      ],
      { x: 0, y: 0 },
    );
    expect(tauri.checkItems).toHaveLength(0);
  });

  it('picking a check item runs its action and releases the menu', async () => {
    const action = vi.fn();
    const wrap = { id: 'w', label: 'Wrap', checked: false, action };
    await showContextMenu([wrap], { x: 0, y: 0 });
    const [menu] = tauri.menus;
    await tauri.checkItems[0]?.action?.('w');
    await flush();
    expect(action).toHaveBeenCalledTimes(1);
    expect(menu.close).toHaveBeenCalled();
  });

  function deferNextMenu() {
    let resolve!: () => void;
    const gate = new Promise<void>((r) => (resolve = r));
    const real = vi.mocked(Menu.new).getMockImplementation()!;
    vi.mocked(Menu.new).mockImplementationOnce(async (opts) => {
      await gate;
      return real(opts);
    });
    return resolve;
  }

  it('only the newest menu pops up when an earlier one finishes creating later', async () => {
    const releaseA = deferNextMenu();
    const showA = showContextMenu([{ id: 'a', label: 'A', action: () => {} }], { x: 1, y: 1 });
    await flush();
    await showContextMenu([{ id: 'b', label: 'B', action: () => {} }], { x: 2, y: 2 });
    releaseA();
    await showA;
    await flush();

    const menuB = tauri.menus.find((m) => nativeItems(m)[0].id === 'b')!;
    const menuA = tauri.menus.find((m) => nativeItems(m)[0].id === 'a')!;
    expect(menuB.popup).toHaveBeenCalledTimes(1);
    expect(menuB.close).not.toHaveBeenCalled();
    expect(menuA.popup).not.toHaveBeenCalled();
    expect(menuA.close).toHaveBeenCalled();
  });

  it('dispose while a menu is being created stops it from popping up', async () => {
    const releaseA = deferNextMenu();
    const wrap = { id: 'w', label: 'Wrap', checked: true, action: () => {} };
    const showA = showContextMenu([wrap], { x: 1, y: 1 });
    await flush();
    disposeContextMenus();
    releaseA();
    await showA;
    await flush();

    const [menu] = tauri.menus;
    expect(menu.popup).not.toHaveBeenCalled();
    expect(menu.close).toHaveBeenCalled();
    expect(tauri.checkItems[0].close).toHaveBeenCalled();
  });
});

describe('swappable backend', () => {
  it('routes showContextMenu to the injected backend with the exact entries and position', async () => {
    const backend = vi.fn(async () => {});
    setMenuBackend(backend);
    const items: MenuEntry[] = [
      { id: 'x', label: 'X', action: () => {} },
      { separator: true },
      { id: 'y', label: 'Y', enabled: false, action: () => {} },
    ];
    await showContextMenu(items, { x: 7, y: 8 });

    expect(backend).toHaveBeenCalledTimes(1);
    expect(backend).toHaveBeenCalledWith(items, { x: 7, y: 8 });
    expect(tauri.menus).toHaveLength(0);
  });

  it('falls back to the tauri backend after resetting to null', async () => {
    const backend = vi.fn(async () => {});
    setMenuBackend(backend);
    setMenuBackend(null);
    await showContextMenu([{ id: 'a', label: 'A', action: () => {} }], { x: 1, y: 1 });
    expect(backend).not.toHaveBeenCalled();
    expect(tauri.menus).toHaveLength(1);
  });

  it('openContextMenu prevents the webview menu and shows at the pointer', async () => {
    const backend = vi.fn(async () => {});
    setMenuBackend(backend);
    const items: MenuEntry[] = [{ id: 'a', label: 'A', action: () => {} }];
    const event = new MouseEvent('contextmenu', { clientX: 42, clientY: 64, cancelable: true, bubbles: true });

    await openContextMenu(event, items);

    expect(event.defaultPrevented).toBe(true);
    expect(backend).toHaveBeenCalledWith(items, { x: 42, y: 64 });
  });
});

const ftl = import.meta.glob('../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

function keysOf(lang: string): Set<string> {
  const keys = new Set<string>();
  for (const [path, text] of Object.entries(ftl)) {
    if (path.split('/').at(-2) !== lang) continue;
    for (const m of text.matchAll(/^([a-zA-Z][\w-]*)\s*=/gm)) keys.add(m[1]);
  }
  return keys;
}

describe('menu locale keys', () => {
  const newKeys = [
    'editor-kv-menu-copy-key',
    'editor-kv-menu-copy-value',
    'editor-kv-menu-enable',
    'editor-kv-menu-disable',
    'editor-kv-menu-move-up',
    'editor-kv-menu-move-down',
    'editor-kv-menu-delete',
    'viewer-menu-find',
  ];

  it.each(['en', 'vi'])('%s has every new context menu label', (lang) => {
    const keys = keysOf(lang);
    for (const key of newKeys) expect(keys, key).toContain(key);
  });

  it.each(['en', 'vi'])('%s no longer carries the old HTML menu labels', (lang) => {
    const keys = keysOf(lang);
    expect(keys.size).toBeGreaterThan(0);
    expect(keys).not.toContain('sidebar-menu-label');
    expect(keys).not.toContain('tabs-menu-label');
  });
});
