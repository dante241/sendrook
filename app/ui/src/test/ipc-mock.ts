// Typed IPC double for component tests: command handlers, a call log and backend events.

import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import type { CommandName } from '../lib/ipc';

let log = new Map<string, unknown[]>();

/**
 * Routes every command to `handlers` (a thrown value becomes the command's error) and resets the
 * call log. Commands without a handler fail with `engine.internal`.
 */
export function mockCommands(handlers: Partial<Record<CommandName, (args: any) => unknown>>) {
  log = new Map();
  mockIPC(
    (cmd, args) => {
      const payload = (args ?? {}) as Record<string, unknown>;
      log.set(cmd, [...(log.get(cmd) ?? []), payload]);
      const handler = handlers[cmd as CommandName];
      if (!handler) {
        throw { code: 'engine.internal', message: `unmocked command ${cmd}`, detail: { message: cmd } };
      }
      return handler(payload);
    },
    { shouldMockEvents: true },
  );
}

/** Arguments of every call of `cmd` since the last `mockCommands`, oldest first. */
export function calls(cmd: CommandName): unknown[] {
  return log.get(cmd) ?? [];
}

/** Delivers a backend event (`response://<tab>`, `workspace://changed`) to the app's listeners. */
export function emitEvent(name: string, payload: unknown): Promise<void> {
  return emit(name, payload);
}
