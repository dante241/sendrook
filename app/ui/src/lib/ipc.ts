import { invoke } from '@tauri-apps/api/core';
import { listen as tauriListen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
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

/** Subscribes to a global backend event (`settings://changed`, `console://changed`); `cb` receives the payload. */
function listen<T>(event: string, cb: (payload: T) => void): Promise<Unlisten> {
  return tauriListen<T>(event, (e) => cb(e.payload));
}

export const ipc = { call, listen };

/**
 * Subscribes to an event the backend sends to this window only (`response://<tab>`, `workspace://changed`,
 * `window://detached`, `window://close-requested`): the listener targets the current webview window, so
 * the same event aimed at another window never reaches it.
 */
export function listenWindow<T>(event: string, cb: (payload: T) => void): Promise<() => void> {
  return getCurrentWebviewWindow().listen<T>(event, (e) => cb(e.payload));
}

/** A tab id, unique across windows and different from any request id. */
export function newTabId(): string {
  return crypto.randomUUID();
}

/** How far (CSS px) a pressed tab must move before it is being dragged. */
export const DETACH_THRESHOLD_PX = 24;

/** Whether `point` lies beyond `rect` (right and bottom edges excluded from the inside). */
export function isOutside(
  point: { x: number; y: number },
  rect: { left: number; top: number; right: number; bottom: number },
): boolean {
  return point.x < rect.left || point.x >= rect.right || point.y < rect.top || point.y >= rect.bottom;
}

export { bootstrapWindow, detachTab, openInNewWindow } from './windows';

/** Turns anything thrown by `ipc.call` into the error shape the UI shows. */
export function errorInfo(e: unknown): ErrorInfo {
  if (e instanceof IpcError) return e.info;
  const message = e instanceof Error ? e.message : String(e);
  return { code: 'engine.internal', message, detail: { message } };
}
