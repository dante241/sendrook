// The native menu bar, built by the backend, seen from the UI: a clicked item arrives as
// `menu://command` on the focused window and runs through `executeCommand`; the effective shortcut of
// every command goes back as the item's accelerator. The menu only shows the keys: pressing them is
// handled by `bindShortcuts`, which stops the menu from running the command a second time.

import type { MenuBinding, MenuCommand, ShortcutBinding } from './bindings';
import { executeCommand, type CommandId } from './commands';
import { ipc, listenWindow } from './ipc';
import { effectiveBindings, type Overrides } from './shortcuts';
import { notify } from './stores/notify';
import { settings } from './stores/settings';

/** The key of `b` as a Tauri accelerator names it, or null when it has no name there (`?` typed by character). */
function acceleratorKey(b: ShortcutBinding): string | null {
  if (b.code) return b.code.replace(/^(Key|Digit)(?=.$)/, '');
  if ([...b.key].length > 1 || /^[a-z0-9]$/i.test(b.key)) return b.key.toUpperCase();
  return null;
}

/** `b` as a Tauri accelerator (`CmdOrCtrl+D`, `Ctrl+E`), or null when it cannot be one. */
function toAccelerator(b: ShortcutBinding): string | null {
  const key = acceleratorKey(b);
  if (key === null) return null;
  return [b.ctrl ? 'Ctrl' : '', b.mod_key ? 'CmdOrCtrl' : '', b.alt ? 'Alt' : '', b.shift ? 'Shift' : '', key]
    .filter(Boolean)
    .join('+');
}

/** Every command with the accelerator of its first binding a menu can show (none when disabled). */
function menuBindings(overrides: Overrides): MenuBinding[] {
  return [...effectiveBindings(overrides)].map(([command, bindings]) => ({
    command,
    accelerator: bindings.map(toAccelerator).find((a) => a !== null) ?? null,
  }));
}

/**
 * Runs a menu item. Edit › Undo stands in for the OS item: it runs the status message Undo when there is
 * one, even with focus in a text field, and otherwise undoes the focused text.
 */
function run(command: CommandId) {
  if (command !== 'undo') void executeCommand(command);
  else if (notify.canUndo()) void notify.undoLatest();
  else document.execCommand('undo');
}

/**
 * Runs the menu items clicked while this window has focus, and sends the menu the effective bindings now
 * and whenever the settings change. Resolves with the function that stops both.
 */
export async function startMenuBridge(): Promise<() => void> {
  let sent = '';
  const unsubscribe = settings.subscribe((s) => {
    const bindings = menuBindings(s?.shortcuts ?? {});
    const key = JSON.stringify(bindings);
    if (key === sent) return;
    sent = key;
    // The menu only mirrors the shortcuts, which work without it: a failed update leaves the old labels.
    ipc.call('menu_set_bindings', { bindings }).catch(() => {});
  });
  const unlisten = await listenWindow<MenuCommand>('menu://command', (e) => run(e.command as CommandId));
  return () => {
    unsubscribe();
    unlisten();
  };
}
