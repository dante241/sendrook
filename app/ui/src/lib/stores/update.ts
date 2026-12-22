// App updates in the main window: the update found at launch (read once with `update_pending`, then
// `update://available`), Check for Updates… (`update_check`, whatever the switch says), Install and
// Relaunch with its download progress, Skip This Version and Remind Me Later. `UpdateSheet` shows it.

import { Channel } from '@tauri-apps/api/core';
import { get, writable } from 'svelte/store';
import type { ErrorInfo, UpdateInfo_Serialize, UpdateProgress_Deserialize } from '../bindings';
import { errorInfo, ipc, listenWindow } from '../ipc';
import { settings } from './settings';

export type UpdatePhase = 'idle' | 'checking' | 'available' | 'up-to-date' | 'downloading' | 'error';
export type UpdateInfo = UpdateInfo_Serialize;
export type UpdateProgress = UpdateProgress_Deserialize;

export const UPDATE_AVAILABLE = 'update://available';

export const phase = writable<UpdatePhase>('idle');
/** The update the sheet offers; `null` while no sheet is open. */
export const update = writable<UpdateInfo | null>(null);
/** Download progress of the running install. */
export const progress = writable<UpdateProgress | null>(null);
/** The failed check or install shown in phase `error`. */
export const updateError = writable<ErrorInfo | null>(null);
/** This app's version, for the up-to-date notice. */
export const currentVersion = writable<string | null>(null);

function offer(info: UpdateInfo): void {
  update.set(info);
  progress.set(null);
  updateError.set(null);
  phase.set('available');
}

function fail(e: unknown): void {
  progress.set(null);
  updateError.set(errorInfo(e));
  phase.set('error');
}

/**
 * Shows the update found before this window listened (`update_pending`), then each `update://available`
 * sent to this window. Returns the function that stops listening and drops what was shown.
 */
export function startUpdateListener(): () => void {
  let stopped = false;
  let unlisten: (() => void) | undefined;
  void listenWindow<UpdateInfo>(UPDATE_AVAILABLE, offer).then((stop) => (stopped ? stop() : (unlisten = stop)));
  // Like the launch check itself, a failed read is only logged: nobody asked for it.
  ipc
    .call('update_pending')
    .then((info) => {
      if (!stopped && info) offer(info);
    })
    .catch((e) => console.warn('update_pending failed', e));
  return () => {
    stopped = true;
    unlisten?.();
    remindLater();
  };
}

/** Checks now, even with automatic checks off or the version skipped. */
export async function checkNow(): Promise<void> {
  // A running download keeps the sheet as it is; checking again would re-enable Install.
  if (get(phase) === 'downloading') return;
  phase.set('checking');
  try {
    const info = await ipc.call('update_check');
    if (info) return offer(info);
    const app = await ipc.call('app_info');
    update.set(null);
    currentVersion.set(app.version);
    phase.set('up-to-date');
  } catch (e) {
    fail(e);
  }
}

/** Downloads, verifies and installs the offered update; the app relaunches when it succeeds. */
export async function installUpdate(): Promise<void> {
  // One download at a time: a second Install (Return on the default button) while one runs does nothing.
  if (get(phase) === 'downloading') return;
  const onProgress = new Channel<UpdateProgress>();
  onProgress.onmessage = (p) => progress.set(p);
  progress.set({ downloaded: 0, total: null });
  updateError.set(null);
  phase.set('downloading');
  try {
    await ipc.call('update_install', { onProgress });
  } catch (e) {
    fail(e);
  }
}

/** Closes the sheet or notice; the next due check may offer the update again. */
export function remindLater(): void {
  update.set(null);
  progress.set(null);
  updateError.set(null);
  phase.set('idle');
}

/** Closes the sheet and saves the offered version as skipped, so it is not offered again. */
export async function skipVersion(): Promise<void> {
  const version = get(update)?.version;
  remindLater();
  if (version === undefined) return;
  await settings.update((s) => ({ ...s, updates: { check: s.updates?.check ?? true, skipped_version: version } }));
}

/** Leaves the error: back to the open sheet when there is one, else nothing shown. */
export function dismissError(): void {
  updateError.set(null);
  phase.set(get(update) ? 'available' : 'idle');
}
