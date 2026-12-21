// The one command catalog: palette, shortcuts, menus and buttons all run a command by id through
// `executeCommand`, so they share its availability check, its re-entry guard and its error card.

import type { ErrorInfo } from './bindings';
import { notify } from './stores/notify';
// Shortcut bindings are part of the command contract (AC tests import them from here).
export { ariaKeyshortcuts, effectiveBindings, validateBinding } from './shortcuts';

export type CommandId =
  | 'send'
  | 'save'
  | 'new-request'
  | 'new-request-graphql'
  | 'new-request-websocket'
  | 'new-request-sse'
  | 'new-request-grpc'
  | 'new-request-mcp'
  | 'new-request-socketio'
  | 'new-request-mqtt'
  | 'new-request-soap'
  | 'close-tab'
  | 'focus-url'
  | 'cancel'
  | 'cheatsheet'
  | 'toggle-orientation'
  | 'toggle-sidebar'
  | 'toggle-inspector'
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
  | 'env-switch'
  | 'cookies-open'
  | 'import-open'
  | 'request-code'
  | 'undo'
  | 'duplicate'
  | 'copy-curl'
  | 'save-example'
  | 'toggle-environments'
  | 'toggle-history'
  | 'expand-all'
  | 'collapse-all'
  | 'new-workspace'
  | 'open-folder'
  | 'open-workspaces'
  | 'run-collection'
  | 'load-test'
  | 'monitors'
  | 'api-design'
  | 'git-open'
  | 'extensions-open'
  | 'template-save'
  | 'snippet-save-body'
  | 'snippet-insert'
  | 'toggle-assistant'
  | 'update-check';

export const COMMAND_IDS: readonly CommandId[] = [
  'send',
  'save',
  'new-request',
  'new-request-graphql',
  'new-request-websocket',
  'new-request-sse',
  'new-request-grpc',
  'new-request-mcp',
  'new-request-socketio',
  'new-request-mqtt',
  'new-request-soap',
  'close-tab',
  'focus-url',
  'cancel',
  'cheatsheet',
  'toggle-orientation',
  'toggle-sidebar',
  'toggle-inspector',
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
  'cookies-open',
  'import-open',
  'request-code',
  'undo',
  'duplicate',
  'copy-curl',
  'save-example',
  'toggle-environments',
  'toggle-history',
  'expand-all',
  'collapse-all',
  'new-workspace',
  'open-folder',
  'open-workspaces',
  'run-collection',
  'load-test',
  'monitors',
  'api-design',
  'git-open',
  'extensions-open',
  'template-save',
  'snippet-save-body',
  'snippet-insert',
  'toggle-assistant',
  'update-check',
];

export type Availability = { enabled: boolean; reasonKey?: string };

export interface CommandDefinition {
  id: CommandId;
  labelKey: string;
  keywords?: string[];
  available(): Availability;
  run(): void | Promise<unknown>;
}

export type Handler = { run: () => void | Promise<unknown>; available?: () => Availability };

/** Focus is in a text field or an editor, which keeps its own undo. */
function textFocused(): boolean {
  const el = document.activeElement;
  return Boolean(
    el &&
      (/^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName) ||
        el.closest('.cm-editor, [contenteditable]:not([contenteditable="false"])')),
  );
}

/** Commands the catalog answers itself, whatever map the app installs. */
const BUILT_IN: Partial<Record<CommandId, Handler>> = {
  undo: {
    run: () => void notify.undoLatest(),
    available: () =>
      notify.canUndo() && !textFocused() ? { enabled: true } : { enabled: false, reasonKey: 'notify-undo-none' },
  },
};

type Handlers = Partial<Record<CommandId, Handler>>;

let defined: Handlers = BUILT_IN;
/** Handlers added by `registerCommands`, oldest first. */
const registered: Handlers[] = [];
const running = new Set<CommandId>();

/** The handler of `id`: the latest registration that has one, else the defined one. */
function handlerOf(id: CommandId): Handler | undefined {
  for (let i = registered.length - 1; i >= 0; i--) {
    const handler = registered[i][id];
    if (handler) return handler;
  }
  return defined[id];
}

/** Whether command `id` can run now, and why not. */
export function availability(id: CommandId): Availability {
  const handler = handlerOf(id);
  if (!handler) return { enabled: false };
  return handler.available?.() ?? { enabled: true };
}

/** Installs the app's handlers; a command without one is listed but disabled. */
export function defineCommands(impl: Handlers): void {
  defined = { ...impl, ...BUILT_IN };
}

/**
 * Adds handlers over the defined ones (the latest registration of a command wins) for features that own
 * their commands; returns the function that removes them again.
 */
export function registerCommands(impl: Handlers): () => void {
  registered.push(impl);
  return () => {
    const at = registered.lastIndexOf(impl);
    if (at >= 0) registered.splice(at, 1);
  };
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

/** An IPC rejection (`{code, message, detail}`) or anything else thrown, as an error to show. */
function toError(e: unknown): ErrorInfo {
  const err = e as Partial<ErrorInfo> | null;
  if (err && typeof err.code === 'string') {
    return { code: err.code, message: err.message ?? '', detail: err.detail ?? {} };
  }
  const message = e instanceof Error ? e.message : String(e);
  return { code: 'engine.internal', message, detail: { message } };
}

/**
 * Runs command `id` if it is available and not already running; a failure becomes an error card.
 * Never rejects.
 */
export async function executeCommand(id: CommandId): Promise<void> {
  if (running.has(id) || !availability(id).enabled) return;
  running.add(id);
  try {
    await handlerOf(id)!.run();
  } catch (e) {
    notify.error(toError(e));
  } finally {
    running.delete(id);
  }
}
