// Native context menus: one adapter around `@tauri-apps/api/menu`. Callers pass already translated
// labels; tests and the fixture mode swap the backend with `setMenuBackend`.

import { LogicalPosition } from '@tauri-apps/api/dpi';
import { CheckMenuItem, Menu, PredefinedMenuItem, Submenu } from '@tauri-apps/api/menu';
import { t } from './i18n';

/** Edit commands the system runs on the focused text field itself (a paste replaces its selection). */
export type EditCommand = 'Cut' | 'Copy' | 'Paste' | 'SelectAll';

/**
 * An entry with `checked` becomes a native check item showing that state, one with `items` a submenu,
 * one with `predefined` the system's own edit command; others are plain items. `accelerator` (Tauri
 * form, `CmdOrCtrl+N`) only shows the keys beside the label.
 */
export type MenuEntry =
  | {
      id: string;
      label: string;
      enabled?: boolean;
      checked?: boolean;
      accelerator?: string | null;
      action: () => void | Promise<unknown>;
    }
  | { id: string; label: string; enabled?: boolean; items: MenuEntry[] }
  | { predefined: EditCommand; label: string }
  | { separator: true };

export type MenuBackend = (items: MenuEntry[], at: { x: number; y: number }) => Promise<void>;

/** A native resource created for one menu (check item, submenu, edit command), closed together with it. */
type Owned = CheckMenuItem | Submenu | PredefinedMenuItem;

let backend: MenuBackend | null = null;
// `popup()` resolves as soon as the menu is shown, so the resource stays alive until an item runs,
// another menu opens or the owner unmounts.
let open: Menu | null = null;
// Check items and submenus are separate native resources; they are dropped together with their menu.
const owners = new WeakMap<Menu, Owned[]>();
// Bumped by every show and every dispose: a show whose creation awaits were overtaken drops its
// menu instead of popping it up over (or after) the newer state.
let generation = 0;

function closeOwned(items: Owned[]) {
  for (const item of items) void item.close().catch(() => {});
}

function release(menu: Menu) {
  if (open === menu) open = null;
  void menu.close().catch(() => {});
  closeOwned(owners.get(menu) ?? []);
  owners.delete(menu);
}

const tauriBackend: MenuBackend = async (items, at) => {
  const mine = ++generation;
  let menu: Menu | null = null;
  const owned: Owned[] = [];
  const build = (entries: MenuEntry[]) =>
    Promise.all(
      entries.map(async (entry) => {
        if ('separator' in entry) return { item: 'Separator' as const };
        if ('predefined' in entry) {
          const command = await PredefinedMenuItem.new({ item: entry.predefined, text: entry.label });
          owned.push(command);
          return command;
        }
        const base = { id: entry.id, text: entry.label, enabled: entry.enabled ?? true };
        if ('items' in entry) {
          const sub = await Submenu.new({ ...base, items: await build(entry.items) });
          owned.push(sub);
          return sub;
        }
        const opts = {
          ...base,
          ...(entry.accelerator ? { accelerator: entry.accelerator } : {}),
          action: () => {
            if (menu) release(menu);
            void entry.action();
          },
        };
        if (entry.checked === undefined) return opts;
        const check = await CheckMenuItem.new({ ...opts, checked: entry.checked });
        owned.push(check);
        return check;
      }),
    );
  const native = await build(items);
  if (mine !== generation) {
    closeOwned(owned);
    return;
  }
  const created = await Menu.new({ items: native });
  owners.set(created, owned);
  if (mine !== generation) {
    release(created);
    return;
  }
  menu = created;
  if (open) release(open);
  open = menu;
  await menu.popup(new LogicalPosition(at.x, at.y));
};

/** Cut, Copy, Paste and Select All for a menu replacing the webview's own on a text field. */
export function editCommands(): MenuEntry[] {
  return [
    { predefined: 'Cut', label: t('menu-edit-cut') },
    { predefined: 'Copy', label: t('menu-edit-copy') },
    { predefined: 'Paste', label: t('menu-edit-paste') },
    { separator: true },
    { predefined: 'SelectAll', label: t('menu-edit-select-all') },
  ];
}

export function setMenuBackend(next: MenuBackend | null): void {
  backend = next;
}

export function showContextMenu(items: MenuEntry[], at: { x: number; y: number }): Promise<void> {
  return (backend ?? tauriBackend)(items, at);
}

export function disposeContextMenus(): void {
  generation++;
  if (open) release(open);
}

/** `contextmenu` handler: suppress the webview menu and show `items` at the pointer. */
export function openContextMenu(e: MouseEvent, items: MenuEntry[]): Promise<void> {
  e.preventDefault();
  return showContextMenu(items, { x: e.clientX, y: e.clientY });
}
