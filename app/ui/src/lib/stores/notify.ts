// Notifications: a small undoable action leaves one status message in the status bar (a newer one
// replaces it), an error leaves a card at the bottom right with its stable code. Views:
// `lib/ui/StatusMessage.svelte`, `lib/ui/ErrorCard.svelte`.

import { get, writable } from 'svelte/store';
import type { Diagnostic, ErrorInfo } from '../bindings';
import { errorInfo } from '../ipc';

/** How long a status message stays when nobody is looking at it. */
export const STATUS_MS = 8000;
/** Most error cards on screen; a newer one pushes the oldest out. */
const MAX_ERRORS = 3;

export interface StatusEntry {
  id: number;
  key: string;
  args: Record<string, string | number>;
  undo?: () => Promise<void>;
  /** Engine warnings, listed in the warnings sheet, each translated by its `code`. */
  warnings: Diagnostic[];
}

export interface ErrorAction {
  labelKey: string;
  run: () => void;
}

export interface ErrorEntry {
  id: number;
  error: ErrorInfo;
  action?: ErrorAction;
}

const statusStore = writable<StatusEntry | null>(null);
const errorStore = writable<ErrorEntry[]>([]);
let next = 1;
let timer: ReturnType<typeof setTimeout> | undefined;
/** The view is hovered or focused: the message waits for the user. */
let held = false;

function stopTimer() {
  clearTimeout(timer);
  timer = undefined;
}

function startTimer() {
  stopTimer();
  const entry = get(statusStore);
  if (!entry || held || entry.warnings.length > 0) return;
  timer = setTimeout(() => hide(entry.id), STATUS_MS);
}

function hide(id: number) {
  if (get(statusStore)?.id !== id) return;
  stopTimer();
  held = false;
  statusStore.set(null);
}

export const notify = {
  /** The status message on screen, if any. */
  current: { subscribe: statusStore.subscribe },
  /** The error cards on screen, oldest first. */
  errors: { subscribe: errorStore.subscribe },

  /** Shows message `key`, replacing the current one; `undo` adds an Undo, `warnings` a "N warnings" button. */
  status(
    key: string,
    args: Record<string, string | number> = {},
    opts: { undo?: () => Promise<void>; warnings?: Diagnostic[] } = {},
  ): void {
    // A new message is a new element: the pointer or focus on the old one no longer holds it.
    held = false;
    statusStore.set({ id: next++, key, args, undo: opts.undo, warnings: opts.warnings ?? [] });
    startTimer();
  },

  /** Shows an engine error translated by its `code`; `action` adds one button. */
  error(error: ErrorInfo, opts: { action?: ErrorAction } = {}): void {
    errorStore.update((all) => [...all, { id: next++, error, action: opts.action }].slice(-MAX_ERRORS));
  },

  /** Runs the current status message's Undo and hides it; false when there is none. */
  undoLatest(): boolean {
    const entry = get(statusStore);
    if (!entry?.undo) return false;
    hide(entry.id);
    entry.undo().catch((e) => notify.error(errorInfo(e)));
    return true;
  },

  /** Whether the current status message has an Undo. */
  canUndo(): boolean {
    return Boolean(get(statusStore)?.undo);
  },

  /** Hides status message `id` (when still current). */
  hideStatus: hide,

  /** Keeps the status message while the user points at or focuses it; the timer restarts after. */
  hold(on: boolean): void {
    held = on;
    if (on) stopTimer();
    else startTimer();
  },

  dismissError(id: number): void {
    errorStore.update((all) => all.filter((e) => e.id !== id));
  },

  /** Removes every message and card (workspace switch). */
  clear(): void {
    stopTimer();
    held = false;
    statusStore.set(null);
    errorStore.set([]);
  },
};
