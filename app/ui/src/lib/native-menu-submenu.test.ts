// Submenus in native context menus.
// Clauses: AC-16.g (`MenuEntry` submenu `{id, label, items}`; a test backend set with `setMenuBackend`
// receives the tree as given; the Tauri backend builds a `Submenu` holding the child items).
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

type NativeItem = Record<string, unknown> & {
  action?: (id: string) => unknown;
};

const tauri = vi.hoisted(() => ({
  menus: [] as Array<{ items: unknown[] }>,
  submenus: [] as Array<Record<string, unknown> & { items: unknown[] }>,
}));

// Menus and submenus take their items at creation (`items`) or later (`append`); both land in `items`.
vi.mock('@tauri-apps/api/menu', () => {
  const container = (opts: Record<string, unknown>) => {
    const items: unknown[] = [...((opts.items as unknown[] | undefined) ?? [])];
    return {
      ...opts,
      items,
      append: vi.fn(async (more: unknown | unknown[]) => {
        items.push(...(Array.isArray(more) ? more : [more]));
      }),
      close: vi.fn(async () => {}),
    };
  };
  const Menu = {
    new: vi.fn(async (opts: Record<string, unknown> = {}) => {
      const menu = { ...container(opts), popup: vi.fn(async () => {}) };
      tauri.menus.push(menu);
      return menu;
    }),
  };
  const Submenu = {
    new: vi.fn(async (opts: Record<string, unknown> = {}) => {
      const sub = { ...container(opts), kind: 'Submenu' };
      tauri.submenus.push(sub);
      return sub;
    }),
  };
  const MenuItem = {
    new: vi.fn(async (opts: NativeItem = {}) => ({
      ...opts,
      close: vi.fn(async () => {}),
    })),
  };
  const CheckMenuItem = {
    new: vi.fn(async (opts: NativeItem = {}) => ({
      ...opts,
      kind: 'Check',
      close: vi.fn(async () => {}),
    })),
  };
  const PredefinedMenuItem = {
    new: vi.fn(async (opts: Record<string, unknown> = {}) => ({
      predefined: true,
      ...opts,
    })),
  };
  return { Menu, Submenu, MenuItem, CheckMenuItem, PredefinedMenuItem };
});

import { disposeContextMenus, setMenuBackend, showContextMenu, type MenuEntry } from './native-menu';

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

/** A submenu "Export as" with two children; typed through `unknown` so it compiles before the type grows. */
function tree(run: (id: string) => void): MenuEntry[] {
  return [
    { id: 'rename', label: 'Rename', action: () => run('rename') },
    {
      id: 'ctx-export',
      label: 'Export as',
      items: [
        {
          id: 'ctx-export-postman',
          label: 'Postman Collection v2.1…',
          action: () => run('ctx-export-postman'),
        },
        {
          id: 'ctx-export-har',
          label: 'HAR…',
          action: () => run('ctx-export-har'),
        },
      ],
    },
  ] as unknown as MenuEntry[];
}

beforeEach(() => {
  tauri.menus.length = 0;
  tauri.submenus.length = 0;
});

afterEach(() => {
  setMenuBackend(null);
  disposeContextMenus();
});

describe('MenuEntry submenu', () => {
  it('a test backend receives the submenu tree as given', async () => {
    const seen: MenuEntry[][] = [];
    setMenuBackend(async (items) => {
      seen.push(items);
    });
    const items = tree(() => {});
    await showContextMenu(items, { x: 1, y: 2 });
    expect(seen).toHaveLength(1);
    const sub = seen[0][1] as unknown as {
      id: string;
      label: string;
      items: Array<{ id: string }>;
    };
    expect(sub.id).toBe('ctx-export');
    expect(sub.label).toBe('Export as');
    expect(sub.items.map((i) => i.id)).toEqual(['ctx-export-postman', 'ctx-export-har']);
  });

  it('the Tauri backend builds a Submenu with the children and puts it in the menu', async () => {
    const ran: string[] = [];
    await showContextMenu(
      tree((id) => ran.push(id)),
      { x: 1, y: 2 },
    );
    await flush();
    expect(tauri.submenus).toHaveLength(1);
    const sub = tauri.submenus[0];
    expect(sub.id).toBe('ctx-export');
    expect(sub.text).toBe('Export as');
    const children = sub.items as NativeItem[];
    expect(children.map((c) => c.id)).toEqual(['ctx-export-postman', 'ctx-export-har']);
    expect(children.map((c) => c.text)).toEqual(['Postman Collection v2.1…', 'HAR…']);
    expect(tauri.menus.at(-1)?.items).toContain(sub);

    await children[1].action?.('ctx-export-har');
    await flush();
    expect(ran).toEqual(['ctx-export-har']);
  });
});
