// Native context menus: one adapter around `@tauri-apps/api/menu`. Callers pass already translated
// labels; tests and the fixture mode swap the backend with `setMenuBackend`.

import { LogicalPosition } from '@tauri-apps/api/dpi';
import { CheckMenuItem, Menu } from '@tauri-apps/api/menu';

/** An entry with `checked` becomes a native check item showing that state; others are plain items. */
export type MenuEntry =
  | { id: string; label: string; enabled?: boolean; checked?: boolean; action: () => void | Promise<unknown> }
  | { separator: true };

export type MenuBackend = (items: MenuEntry[], at: { x: number; y: number }) => Promise<void>;

let backend: MenuBackend | null = null;
// `popup()` resolves as soon as the menu is shown, so the resource stays alive until an item runs,
// another menu opens or the owner unmounts.
let open: Menu | null = null;
// Check items are separate native resources; they are dropped together with their menu.
const checks = new WeakMap<Menu, CheckMenuItem[]>();
// Bumped by every show and every dispose: a show whose creation awaits were overtaken drops its
// menu instead of popping it up over (or after) the newer state.
let generation = 0;

function closeChecks(items: CheckMenuItem[]) {
  for (const item of items) void item.close().catch(() => {});
}

function release(menu: Menu) {
  if (open === menu) open = null;
  void menu.close().catch(() => {});
  closeChecks(checks.get(menu) ?? []);
  checks.delete(menu);
}

const tauriBackend: MenuBackend = async (items, at) => {
  const mine = ++generation;
  let menu: Menu | null = null;
  const owned: Promise<CheckMenuItem>[] = [];
  const native = await Promise.all(
    items.map((entry) => {
      if ('separator' in entry) return { item: 'Separator' as const };
      const opts = {
        id: entry.id,
        text: entry.label,
        enabled: entry.enabled ?? true,
        action: () => {
          if (menu) release(menu);
          void entry.action();
        },
      };
      if (entry.checked === undefined) return opts;
      const check = CheckMenuItem.new({ ...opts, checked: entry.checked });
      owned.push(check);
      return check;
    }),
  );
  if (mine !== generation) {
    closeChecks(await Promise.all(owned));
    return;
  }
  const created = await Menu.new({ items: native });
  checks.set(created, await Promise.all(owned));
  if (mine !== generation) {
    release(created);
    return;
  }
  menu = created;
  if (open) release(open);
  open = menu;
  await menu.popup(new LogicalPosition(at.x, at.y));
};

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
