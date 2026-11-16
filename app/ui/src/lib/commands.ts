// The one command catalog (D1): palette, shortcuts, menus and buttons all run a command by id through
// `executeCommand`, so they share its availability check, its re-entry guard and its error toast.

import type { ErrorInfo } from './bindings';
import { toasts } from './stores/toasts';
// Shortcut bindings are part of the command contract (AC tests import them from here).
export { ariaKeyshortcuts, effectiveBindings, validateBinding } from './shortcuts';

export type CommandId =
  | 'send'
  | 'save'
  | 'new-request'
  | 'close-tab'
  | 'focus-url'
  | 'cancel'
  | 'cheatsheet'
  | 'toggle-orientation'
  | 'toggle-sidebar'
  | `tab-${1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9}`
  | 'palette'
  | 'theme-light'
  | 'theme-dark'
  | 'theme-system'
  | 'open-settings'
  | 'edit-shortcuts'
  | 'toggle-console'
  | 'open-window'
  | 'detach-tab'
  | 'open-beside'
  | 'collection-docs'
  | 'compare-previous'
  | 'env-switch';

export const COMMAND_IDS: readonly CommandId[] = [
  'send',
  'save',
  'new-request',
  'close-tab',
  'focus-url',
  'cancel',
  'cheatsheet',
  'toggle-orientation',
  'toggle-sidebar',
  'tab-1',
  'tab-2',
  'tab-3',
  'tab-4',
  'tab-5',
  'tab-6',
  'tab-7',
  'tab-8',
  'tab-9',
  'palette',
  'theme-light',
  'theme-dark',
  'theme-system',
  'open-settings',
  'edit-shortcuts',
  'toggle-console',
  'open-window',
  'detach-tab',
  'open-beside',
  'collection-docs',
  'compare-previous',
  'env-switch',
];

export type Availability = { enabled: boolean; reasonKey?: string };

export interface CommandDefinition {
  id: CommandId;
  labelKey: string;
  keywords?: string[];
  available(): Availability;
  run(): void | Promise<unknown>;
}

type Handler = { run: () => void | Promise<unknown>; available?: () => Availability };

let handlers: Partial<Record<CommandId, Handler>> = {};
const running = new Set<CommandId>();

/** Environments arrive in M3: the command is listed but never runs. */
const ENV_UNAVAILABLE: Availability = { enabled: false, reasonKey: 'palette-env-unavailable' };

/** Whether command `id` can run now, and why not. */
export function availability(id: CommandId): Availability {
  if (id === 'env-switch') return ENV_UNAVAILABLE;
  const handler = handlers[id];
  if (!handler) return { enabled: false };
  return handler.available?.() ?? { enabled: true };
}

/** Installs the app's handlers; a command without one is listed but disabled. */
export function defineCommands(impl: Partial<Record<CommandId, Handler>>): void {
  handlers = impl;
}

/** Every catalog command, in catalog order. */
export function commandList(): CommandDefinition[] {
  return COMMAND_IDS.map((id) => ({
    id,
    labelKey: `palette-cmd-${id}`,
    available: () => availability(id),
    run: () => executeCommand(id),
  }));
}

/** An IPC rejection (`{code, message, detail}`) or anything else thrown, as a toastable error. */
function toError(e: unknown): ErrorInfo {
  const err = e as Partial<ErrorInfo> | null;
  if (err && typeof err.code === 'string') {
    return { code: err.code, message: err.message ?? '', detail: err.detail ?? {} };
  }
  const message = e instanceof Error ? e.message : String(e);
  return { code: 'engine.internal', message, detail: { message } };
}

/**
 * Runs command `id` if it is available and not already running; a failure becomes an error toast.
 * Never rejects.
 */
export async function executeCommand(id: CommandId): Promise<void> {
  if (running.has(id) || !availability(id).enabled) return;
  running.add(id);
  try {
    await handlers[id]!.run();
  } catch (e) {
    toasts.error(toError(e));
  } finally {
    running.delete(id);
  }
}
