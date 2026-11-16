// Typed IPC double for component tests: command handlers, a call log, the current window label and
// backend events delivered by target like Tauri does.

import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import type { CommandName } from '../lib/ipc';

type Target = { kind: string; label?: string };
type Listener = { event: string; handler: number; target: Target };

let log = new Map<string, unknown[]>();
let listeners: Listener[] = [];
let windowLabel = 'main';

function internals(): any {
  return (window as any).__TAURI_INTERNALS__;
}

function deliver(event: string, payload: unknown, to: (l: Listener) => boolean) {
  for (const l of listeners.filter((l) => l.event === event && to(l))) {
    internals().runCallback(l.handler, { event, id: l.handler, payload });
  }
}

/** The event plugin: listeners keep their target; `emit` from the app reaches every listener. */
function eventPlugin(cmd: string, args: any): unknown {
  switch (cmd) {
    case 'plugin:event|listen':
      listeners.push({ event: args.event, handler: args.handler, target: args.target ?? { kind: 'Any' } });
      return args.handler;
    case 'plugin:event|unlisten':
      listeners = listeners.filter((l) => !(l.event === args.event && l.handler === args.eventId));
      return null;
    case 'plugin:event|emit':
      deliver(args.event, args.payload, () => true);
      return null;
    default:
      return null;
  }
}

/**
 * Routes every command to `handlers` (a thrown value becomes the command's error) and resets the
 * call log and the event listeners. Commands without a handler fail with `engine.internal`.
 */
export function mockCommands(handlers: Partial<Record<CommandName, (args: any) => unknown>>) {
  log = new Map();
  listeners = [];
  mockIPC((cmd, args) => {
    if (cmd.startsWith('plugin:event|')) return eventPlugin(cmd, args);
    const payload = (args ?? {}) as Record<string, unknown>;
    log.set(cmd, [...(log.get(cmd) ?? []), payload]);
    const handler = handlers[cmd as CommandName];
    if (!handler) {
      throw { code: 'engine.internal', message: `unmocked command ${cmd}`, detail: { message: cmd } };
    }
    return handler(payload);
  });
  (window as any).__TAURI_EVENT_PLUGIN_INTERNALS__ ??= {};
  (window as any).__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener = (event: string, id: number) => {
    listeners = listeners.filter((l) => !(l.event === event && l.handler === id));
    internals().unregisterCallback(id);
  };
  mockWindows(windowLabel);
}

/** Makes `label` the Tauri label of the window under test (what `getCurrentWebviewWindow()` reports). */
export function setWindowLabel(label: string) {
  windowLabel = label;
  mockWindows(label);
}

/** Arguments of every call of `cmd` since the last `mockCommands`, oldest first. */
export function calls(cmd: CommandName): unknown[] {
  return log.get(cmd) ?? [];
}

/**
 * Delivers a backend event (`response://<tab>`, `workspace://changed`) to the app's listeners. With
 * `target` (a window label) only listeners of that window and those listening on any target hear it,
 * like `emit_to`; without, every listener does.
 */
export async function emitEvent(name: string, payload: unknown, target?: string): Promise<void> {
  deliver(name, payload, (l) => target === undefined || l.target.kind === 'Any' || l.target.label === target);
  await Promise.resolve();
}

/** Targets of the listeners currently registered for event `name`, in registration order. */
export function listenerTargets(name: string): Array<{ kind: string; label?: string }> {
  return listeners.filter((l) => l.event === name).map((l) => l.target);
}
