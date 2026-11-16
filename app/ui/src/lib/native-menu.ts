// Native context menus: one adapter around `@tauri-apps/api/menu`. Callers pass already translated
// labels; tests and the fixture mode swap the backend with `setMenuBackend`.

import { LogicalPosition } from '@tauri-apps/api/dpi';
import { Menu } from '@tauri-apps/api/menu';

export type MenuEntry =
  | { id: string; label: string; enabled?: boolean; action: () => void | Promise<unknown> }
  | { separator: true };

export type MenuBackend = (items: MenuEntry[], at: { x: number; y: number }) => Promise<void>;

let backend: MenuBackend | null = null;
// `popup()` resolves as soon as the menu is shown, so the resource stays alive until an item runs,
// another menu opens or the owner unmounts.
let open: Menu | null = null;

function release(menu: Menu) {
  if (open === menu) open = null;
  void menu.close().catch(() => {});
}

const tauriBackend: MenuBackend = async (items, at) => {
  let menu: Menu | null = null;
  menu = await Menu.new({
    items: items.map((entry) =>
      'separator' in entry
        ? { item: 'Separator' as const }
        : {
            id: entry.id,
            text: entry.label,
            enabled: entry.enabled ?? true,
            action: () => {
              if (menu) release(menu);
              void entry.action();
            },
          },
    ),
  });
  disposeContextMenus();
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
  if (open) release(open);
}

/** `contextmenu` handler: suppress the webview menu and show `items` at the pointer. */
export function openContextMenu(e: MouseEvent, items: MenuEntry[]): Promise<void> {
  e.preventDefault();
  return showContextMenu(items, { x: e.clientX, y: e.clientY });
}
