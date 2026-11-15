import { invoke } from '@tauri-apps/api/core';
import { listen as tauriListen, type UnlistenFn } from '@tauri-apps/api/event';
import type { commands, ErrorInfo } from './bindings';

type Snake<S extends string> = S extends `${infer H}${infer T}`
  ? `${H extends Lowercase<H> ? H : `_${Lowercase<H>}`}${Snake<T>}`
  : S;
type Camel<S extends string> = S extends `${infer H}_${infer T}` ? `${H}${Capitalize<Camel<T>>}` : S;

/** Tauri command names (`workspace_open`, `request_send`, …) as generated in the bindings. */
export type CommandName = Snake<keyof typeof commands & string>;

/** What command `K` resolves with. */
export type CommandResult<K extends CommandName> = Awaited<ReturnType<(typeof commands)[Camel<K> & keyof typeof commands]>>;

export type Unlisten = UnlistenFn;

/** A failed command: the engine's stable `code`, an English `message` and the message arguments in `detail`. */
export class IpcError extends Error {
  readonly code: string;
  readonly detail: Record<string, string>;

  constructor(info: ErrorInfo) {
    super(info.message);
    this.name = 'IpcError';
    this.code = info.code;
    this.detail = info.detail ?? {};
  }

  get info(): ErrorInfo {
    return { code: this.code, message: this.message, detail: this.detail };
  }
}

function isErrorInfo(e: unknown): e is ErrorInfo {
  return typeof e === 'object' && e !== null && typeof (e as ErrorInfo).code === 'string';
}

async function call<K extends CommandName>(cmd: K, args: Record<string, unknown> = {}): Promise<CommandResult<K>> {
  try {
    return await invoke<CommandResult<K>>(cmd, args);
  } catch (e) {
    if (isErrorInfo(e)) throw new IpcError({ code: e.code, message: e.message ?? e.code, detail: e.detail ?? {} });
    const message = e instanceof Error ? e.message : String(e);
    throw new IpcError({ code: 'engine.internal', message, detail: { message } });
  }
}

/** Subscribes to a backend event; `cb` receives the payload. */
function listen<T>(event: string, cb: (payload: T) => void): Promise<Unlisten> {
  return tauriListen<T>(event, (e) => cb(e.payload));
}

export const ipc = { call, listen };

/** Turns anything thrown by `ipc.call` into the error shape the UI shows. */
export function errorInfo(e: unknown): ErrorInfo {
  if (e instanceof IpcError) return e.info;
  const message = e instanceof Error ? e.message : String(e);
  return { code: 'engine.internal', message, detail: { message } };
}
