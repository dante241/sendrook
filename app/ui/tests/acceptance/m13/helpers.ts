// Helpers of the update acceptance files: the updater backend as mocked IPC. `update_pending` answers the
// pending update (null by default), `update_check` answers or rejects with a queued value, and
// `update_install` stays pending until a test resolves or rejects it, after pushing progress through the
// channel the UI passed (`onProgress`). Other helpers boot the main window, a workspace window and the
// Settings window on Privacy. Components load when a test runs, so these files compile before they exist.
// Lookups use `data-testid`, role and Fluent text only.

import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { expect } from 'vitest';
import { WINDOW_LABEL, appInfo, arg, boot, bootWorkspace, callCount, calls, emitEvent, errorInfo, lastCall, listenerTargets, one, shown, tr, userSettings, type Json } from '../harness';
import { find, load, settle, text } from '../m4r/helpers';

export { WINDOW_LABEL, arg, callCount, emitEvent, errorInfo, find, lastCall, load, one, settle, shown, text, tr, type Json };

export const NEW = '9.9.9';
export const CURRENT = '0.1.0';
export const NOTES = 'Faster sends.\n- Fixed a crash on close';
export const AVAILABLE = 'update://available';

export function updateInfo(patch: Json = {}): Json {
  return { version: NEW, current_version: CURRENT, notes: NOTES, date: '2026-12-20T00:00:00Z', ...patch };
}

export function updates(check = true, skipped: string | null = null): Json {
  return { check, skipped_version: skipped };
}

// ---------------------------------------------------------------- backend

type Pending = { channel: Json; resolve: (v: null) => void; reject: (e: Json) => void };

export interface UpdateBackend {
  pending: Json | null;
  /** What `update_check` answers; an `{ error }` wrapper rejects with it. */
  check: Json | null | { error: Json };
  install: Pending | null;
}

export const backend: UpdateBackend = { pending: null, check: null, install: null };

export function resetUpdate(patch: Partial<UpdateBackend> = {}): void {
  backend.pending = null;
  backend.check = null;
  backend.install = null;
  Object.assign(backend, patch);
}

export function updateHandlers(): Record<string, (a: Json) => unknown> {
  return {
    update_pending: () => backend.pending,
    update_check: () => {
      const c = backend.check;
      if (c && typeof c === 'object' && 'error' in c) throw c.error;
      return c;
    },
    update_install: (a) =>
      new Promise((resolve, reject) => {
        backend.install = { channel: arg(a, 'on_progress'), resolve, reject };
      }),
    window_has_main: () => true,
  };
}

/** The pending `update_install`. */
export async function installCall(): Promise<Pending> {
  return waitFor(() => {
    if (!backend.install) throw new Error('update_install not called');
    return backend.install;
  });
}

/** Pushes a progress message through the channel of the pending install. */
export async function progress(downloaded: number, total: number | null): Promise<void> {
  const call = await installCall();
  const ch = call.channel;
  if (!ch || typeof ch.onmessage !== 'function') throw new Error(`update_install got no channel: ${String(ch)}`);
  ch.onmessage({ downloaded, total });
  await settle();
}

export async function finishInstall(error?: Json): Promise<void> {
  const call = await installCall();
  backend.install = null;
  if (error) call.reject(error);
  else call.resolve(null);
  await settle();
}

// ---------------------------------------------------------------- windows

export interface BootOptions {
  updates?: Json;
  lang?: string;
  pending?: Json | null;
  check?: UpdateBackend['check'];
}

function settingsOf(opts: BootOptions): Json {
  return userSettings({ language: opts.lang ?? 'en', ...(opts.updates === undefined ? {} : { updates: opts.updates }) });
}

/** Boots the main window with the default workspace and waits for its update listener. */
export async function openMain(opts: BootOptions = {}): Promise<void> {
  resetUpdate({ pending: opts.pending ?? null, check: opts.check ?? null });
  await bootWorkspace({ settings: settingsOf(opts), info: appInfo({ version: CURRENT }), handlers: updateHandlers() });
  await waitFor(() => expect(callCount('update_pending')).toBeGreaterThan(0));
  await waitFor(() => expect(listenerTargets(AVAILABLE).length).toBeGreaterThan(0));
}

/** Boots a workspace window (not `main`). */
export async function openWorkspaceWindow(opts: BootOptions = {}): Promise<void> {
  resetUpdate({ pending: opts.pending ?? null, check: opts.check ?? null });
  await bootWorkspace({
    label: WINDOW_LABEL,
    windowKey: WINDOW_LABEL,
    bootWorkspace: '/w',
    settings: settingsOf(opts),
    info: appInfo({ version: CURRENT }),
    handlers: updateHandlers(),
  });
}

/** Opens the update sheet in `main` through `update://available`. */
export async function openSheet(opts: BootOptions = {}, info: Json = updateInfo()): Promise<HTMLElement> {
  await openMain(opts);
  await emitEvent(AVAILABLE, info, 'main');
  return find('update-sheet');
}

/** Boots the Settings window on its Privacy section. */
export async function openPrivacy(opts: BootOptions = {}): Promise<HTMLElement> {
  resetUpdate();
  const { default: SettingsWindow } = await load<{ default: Json }>('SettingsWindow.svelte');
  window.history.replaceState(null, '', '/?view=settings');
  await boot(
    { label: 'settings', windowKey: 'settings', settings: settingsOf(opts), info: appInfo({ platform: 'macos', version: CURRENT }), handlers: updateHandlers() },
    { app: SettingsWindow },
  );
  await find('settings-window');
  await fireEvent.click(await find('settings-section-privacy'));
  return find('settings-update-check');
}

export async function closeAll(): Promise<void> {
  cleanup();
  window.history.replaceState(null, '', '/');
  resetUpdate();
  await settle();
}

// ---------------------------------------------------------------- lookups

/** The checkbox / switch input of `el` (itself or inside it). */
export function inputOf(el: HTMLElement): HTMLInputElement {
  const c = el.matches('input') ? el : el.querySelector<HTMLElement>('input');
  if (!c) throw new Error(`${el.dataset.testid} has no input`);
  return c as HTMLInputElement;
}

export function isDisabled(el: HTMLElement): boolean {
  const c = el.matches('button, input') ? el : (el.querySelector<HTMLElement>('button, input') ?? el);
  return (c as HTMLButtonElement).disabled === true || c.getAttribute('aria-disabled') === 'true' || el.getAttribute('aria-disabled') === 'true';
}

/** The `settings` of every `settings_set` since the last boot. */
export function settingsWrites(): Json[] {
  return (callsOf('settings_set') as Json[]).map((a) => a.settings);
}

export function callsOf(cmd: string): Json[] {
  return calls(cmd as never) as Json[];
}

/** The en/vi text of error `code` (`errors.ftl`, first `.` → `-`). */
export function codeText(lang: string, code: string, args: Record<string, string | number> = {}): string {
  return tr(lang, code.replace('.', '-'), args);
}

export async function waitGone(testid: string): Promise<void> {
  await waitFor(() => expect(one(testid)).toBeNull());
}
