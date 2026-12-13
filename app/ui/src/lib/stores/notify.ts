// Notifications: a small undoable action leaves one status message in the status bar (a newer one
// replaces it), an error leaves a card at the bottom right with its stable code. Views:
// `lib/ui/StatusMessage.svelte`, `lib/ui/ErrorCard.svelte`.

import { get, writable } from 'svelte/store';
import type { Diagnostic, ErrorInfo } from '../bindings';
import { errorInfo } from '../ipc';
import type { IconName } from '../ui/icons';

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
  /** Glyph of the message's tile (the undo arrow, or a warning sign with warnings, when not given). */
  icon?: IconName;
  /** `ok` paints the tile in the success colour (an action that worked, such as a pasted cURL). */
  tone?: 'ok';
}

export interface ErrorAction {
  labelKey: string;
  run: () => void;
}

export interface ErrorEntry {
  id: number;
  error: ErrorInfo;
  /** What failed, as a title above the translated error (the error itself is the title without it). */
  titleKey?: string;
  titleArgs?: Record<string, string>;
  action?: ErrorAction;
  /** A second button beside `action`. */
  secondary?: ErrorAction;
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

  /**
   * Shows message `key`, replacing the current one; `undo` adds an Undo, `warnings` a "N warnings"
   * button, `icon` and `tone` set its tile.
   */
  status(
    key: string,
    args: Record<string, string | number> = {},
    opts: { undo?: () => Promise<void>; warnings?: Diagnostic[]; icon?: IconName; tone?: 'ok' } = {},
  ): void {
    // A new message is a new element: the pointer or focus on the old one no longer holds it.
    held = false;
    statusStore.set({ id: next++, key, args, undo: opts.undo, warnings: opts.warnings ?? [], icon: opts.icon, tone: opts.tone });
    startTimer();
  },

  /**
   * Shows an engine error translated by its `code`; `titleKey` (with `titleArgs`) names what failed,
   * `action` and `secondary` add up to two buttons, each closing the card after it runs.
   */
  error(
    error: ErrorInfo,
    opts: { titleKey?: string; titleArgs?: Record<string, string>; action?: ErrorAction; secondary?: ErrorAction } = {},
  ): void {
    errorStore.update((all) => [...all, { id: next++, error, ...opts }].slice(-MAX_ERRORS));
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
