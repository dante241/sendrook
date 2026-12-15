// The native menu bar, built by the backend, seen from the UI: a clicked item arrives as
// `menu://command` on the focused window and runs through `executeCommand`; the effective shortcut of
// every command goes back as the item's accelerator. The menu only shows the keys: pressing them is
// handled by `bindShortcuts`, which stops the menu from running the command a second time.

import type { MenuBinding, MenuCommand, ShortcutBinding } from './bindings';
import { executeCommand, type CommandId } from './commands';
import { errorInfo, ipc, listenWindow } from './ipc';
import { effectiveBindings, type Overrides } from './shortcuts';
import { flushEditor, redoEditor, undoEditor } from './stores/apidesign';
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

/** The accelerator of the first binding of `command` a menu can show; null when it has none. */
export function commandAccelerator(command: CommandId, overrides: Overrides): string | null {
  return (effectiveBindings(overrides).get(command) ?? []).map(toAccelerator).find((a) => a !== null) ?? null;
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

/** Menu commands that act on the app, not on a request: the Runner hands them to its main window. */
const APP_COMMANDS: ReadonlySet<string> = new Set<CommandId>([
  'new-request',
  'new-workspace',
  'open-folder',
  'open-workspaces',
  'import-open',
  'open-settings',
]);

/** A menu item clicked in the Runner, which shows no request: request commands do nothing there. */
function runInRunner(command: string): Promise<unknown> | void {
  if (command === 'close-tab') return ipc.call('window_close');
  if (APP_COMMANDS.has(command)) return ipc.call('window_run_command', { command });
  if (command === 'undo') document.execCommand('undo');
}

/**
 * The Runner window's side of the menu: it only listens to `menu://command` (the main window sends the
 * bindings). Resolves with the function that stops listening.
 */
export function startRunnerMenuBridge(): Promise<() => void> {
  return listenWindow<MenuCommand>('menu://command', (e) => {
    void runInRunner(e.command)?.catch((err: unknown) => notify.error(errorInfo(err)));
  });
}

/**
 * A menu item clicked in the API Design window: Save writes the spec now, Undo / Redo act in the spec
 * editor's own history, Close closes the window and app commands go to the main window; request
 * commands do nothing there.
 */
function runInApiDesign(command: string): Promise<unknown> | void {
  if (command === 'save') return flushEditor();
  if (command === 'undo') return undoEditor();
  if (command === 'redo') return redoEditor();
  if (command === 'close-tab') return ipc.call('window_close');
  if (APP_COMMANDS.has(command)) return ipc.call('window_run_command', { command });
}

/**
 * The API Design window's side of the menu: like the Runner's, it only listens to `menu://command`.
 * Resolves with the function that stops listening.
 */
export function startApiDesignMenuBridge(): Promise<() => void> {
  return listenWindow<MenuCommand>('menu://command', (e) => {
    void runInApiDesign(e.command)?.catch((err: unknown) => notify.error(errorInfo(err)));
  });
}

/**
 * A menu item clicked in the Git or the Extensions window: Close closes the window, app commands go to
 * the main window, Undo / Redo act in the focused text (the commit message, a name being typed); request
 * commands do nothing there.
 */
function runInToolWindow(command: string): Promise<unknown> | void {
  if (command === 'close-tab') return ipc.call('window_close');
  if (APP_COMMANDS.has(command)) return ipc.call('window_run_command', { command });
  if (command === 'undo' || command === 'redo') document.execCommand(command);
}

/**
 * The Git window's side of the menu: like the Runner's, it only listens to `menu://command`.
 * Resolves with the function that stops listening.
 */
export function startGitMenuBridge(): Promise<() => void> {
  return listenWindow<MenuCommand>('menu://command', (e) => {
    void runInToolWindow(e.command)?.catch((err: unknown) => notify.error(errorInfo(err)));
  });
}

/**
 * The Extensions window's side of the menu: the Git window's, as it too shows no request.
 * Resolves with the function that stops listening.
 */
export function startExtensionsMenuBridge(): Promise<() => void> {
  return startGitMenuBridge();
}
