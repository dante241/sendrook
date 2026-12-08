import { writable } from 'svelte/store';
import type { Diagnostic, ErrorInfo } from '../bindings';

/** Button on an info toast: label = Fluent key, `testid` names it for tests. */
export interface ToastAction {
  label: string;
  testid: string;
  run: () => void;
}

export type Toast =
  | { id: number; kind: 'error'; error: ErrorInfo }
  | {
      id: number;
      kind: 'info';
      key: string;
      args: Record<string, string | number>;
      action?: ToastAction;
      /** Engine warnings listed under the message, each translated by its `code`. */
      warnings: Diagnostic[];
    };

/** Most toasts kept on screen; older ones drop off. */
const MAX = 4;
/** Info toasts disappear on their own; errors, and info toasts listing warnings, stay until dismissed
 *  so they can be read. */
const INFO_MS = 6000;

const store = writable<Toast[]>([]);
let next = 1;

function push(toast: Toast) {
  store.update((all) => [...all, toast].slice(-MAX));
  return toast.id;
}

function dismiss(id: number) {
  store.update((all) => all.filter((t) => t.id !== id));
}

export const toasts = {
  subscribe: store.subscribe,
  /** Shows an engine error translated by its `code`, with `detail` as the message arguments. */
  error(error: ErrorInfo): number {
    return push({ id: next++, kind: 'error', error });
  },
  /** Shows message `key`; `action` adds one button (e.g. Undo); `warnings` are listed under it. */
  info(
    key: string,
    args: Record<string, string | number> = {},
    action?: ToastAction,
    warnings: Diagnostic[] = [],
  ): number {
    const id = push({ id: next++, kind: 'info', key, args, action, warnings });
    if (warnings.length === 0) setTimeout(() => dismiss(id), INFO_MS);
    return id;
  },
  dismiss,
  clear() {
    store.set([]);
  },
};
