// The buffer of the spec open in the API Design editor: its text, the revision it was read or last
// written at, autosave `SAVE_DELAY_MS` after the last edit (or at once on `flush`), and what happens when
// the file changes on disk: a clean buffer reloads in place, edits not yet written ask (the changed /
// deleted bar), a refused save (`spec.changed_on_disk`) asks too; another failed save shows its error.
// The buffer follows `current` of the shared store; the editor component shows it and reports edits.

import { get, writable } from 'svelte/store';
import type { ErrorInfo, SpecChanged_Serialize, SpecText } from '../bindings';
import { errorInfo, ipc, listenWindow } from '../ipc';
import { current, openSpec, refreshSpecs, specs } from './apidesign';
import { notify } from './notify';

/** Milliseconds after the last edit before the buffer is written. */
export const SAVE_DELAY_MS = 800;

/**
 * The question shown over the editor: the file changed on disk (`revision` of that version, `null` while
 * unknown, i.e. a refused save before any `spec://changed`), or it was removed.
 */
export type DiskBar = { kind: 'changed'; revision: string | null } | { kind: 'deleted' };

export const bar = writable<DiskBar | null>(null);
/** The error of the last failed save (other than `spec.changed_on_disk`), until dismissed or a save succeeds. */
export const saveError = writable<ErrorInfo | null>(null);
/** The spec the editor shows; `id` changes for each newly opened document (a rename keeps it). */
export const opened = writable<{ id: number; path: string } | null>(null);

interface Buffer {
  path: string;
  text: string;
  /** What the file holds as far as this window knows; `null` when that is unknown (write it anyway). */
  saved: string | null;
  revision: string | null;
  /** Revision of the latest `spec://changed` for this file; `undefined` before any. */
  event?: string | null;
}

let buffer: Buffer | null = null;
/** The value this store gave `current` last, so its own updates are not taken for a newly opened spec. */
let mine: SpecText | null = null;
let ids = 0;
let timer: ReturnType<typeof setTimeout> | undefined;
/** The save in flight (resolved when none). */
let saving: Promise<void> = Promise.resolve();
let replaceText: ((text: string) => void) | null = null;

const dirty = (b: Buffer | null): boolean => b !== null && b.text !== b.saved;

current.subscribe((c) => {
  if (c === mine) return;
  mine = c;
  clearTimeout(timer);
  bar.set(null);
  saveError.set(null);
  if (!c) {
    buffer = null;
    opened.set(null);
  } else if (buffer && c.text === buffer.text) {
    // The same document under a new path or revision (a rename): the editor keeps it.
    buffer = { ...buffer, path: c.path, saved: c.text, revision: c.revision };
    opened.update((o) => o && { ...o, path: c.path });
  } else {
    buffer = { path: c.path, text: c.text, saved: c.text, revision: c.revision };
    opened.set({ id: ++ids, path: c.path });
  }
});

/** The text the editor starts with. */
export function bufferText(): string {
  return buffer?.text ?? '';
}

/** Installs the editor's way to replace its whole text in place; returns the function that removes it. */
export function attachEditor(replace: (text: string) => void): () => void {
  replaceText = replace;
  return () => {
    if (replaceText === replace) replaceText = null;
  };
}

/** The editor's text after an edit: written `SAVE_DELAY_MS` after the last one, unless a bar asks first. */
export function edit(text: string): void {
  if (!buffer) return;
  buffer.text = text;
  clearTimeout(timer);
  if (dirty(buffer) && !get(bar)) timer = setTimeout(() => void flush(), SAVE_DELAY_MS);
}

function adopt(b: Buffer, text: string, revision: string): void {
  b.saved = text;
  b.revision = revision;
  mine = { path: b.path, text, revision };
  current.set(mine);
}

async function save(): Promise<void> {
  const b = buffer;
  if (!b || !dirty(b) || get(bar)) return;
  const { path, text, revision } = b;
  try {
    const next = await ipc.call('spec_save', { path, text, expectedRevision: revision });
    saveError.set(null);
    if (buffer === b) adopt(b, text, next);
    await refreshSpecs();
  } catch (e) {
    const info = errorInfo(e);
    if (buffer !== b) return;
    if (info.code !== 'spec.changed_on_disk') saveError.set(info);
    else if (b.event === null) bar.set({ kind: 'deleted' });
    else bar.set({ kind: 'changed', revision: b.event ?? null });
  }
}

/**
 * Writes the buffer now if it has edits not yet written (after the save in flight). A failure is shown
 * by the bar or `saveError`, never thrown; nothing is written while a bar asks.
 */
export function flush(): Promise<void> {
  clearTimeout(timer);
  saving = saving.then(save);
  return saving;
}

/** Replaces the buffer with the file's text (dropping edits not yet written), the cursor kept by the editor. */
async function reload(b: Buffer): Promise<void> {
  const read = await ipc.call('spec_read', { path: b.path });
  if (buffer !== b) return;
  clearTimeout(timer);
  b.text = read.text;
  adopt(b, read.text, read.revision);
  bar.set(null);
  replaceText?.(read.text);
}

/** The open spec changed on disk (`revision: null`: removed); another spec's change is the window's. */
async function onChanged(e: SpecChanged_Serialize): Promise<void> {
  if (buffer?.path !== e.path) return;
  buffer.event = e.revision;
  // A save in flight learns its revision first: its own change on disk is then ignored.
  await saving;
  const b = buffer;
  if (b?.path !== e.path || e.revision === b.revision) return;
  void refreshSpecs();
  clearTimeout(timer);
  if (e.revision === null) bar.set({ kind: 'deleted' });
  else if (dirty(b)) bar.set({ kind: 'changed', revision: e.revision });
  else await reload(b);
}

async function guard(run: () => Promise<unknown>): Promise<void> {
  try {
    await run();
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** The changed bar's Reload: the file's text replaces the edits. */
export function reloadFromDisk(): Promise<void> {
  return guard(async () => {
    if (buffer) await reload(buffer);
  });
}

/** The changed bar's Keep Mine: the edits overwrite the version on disk. */
export function keepMine(): Promise<void> {
  return guard(async () => {
    const b = buffer;
    const shown = get(bar);
    if (!b || shown?.kind !== 'changed') return;
    const revision = shown.revision ?? (await ipc.call('spec_read', { path: b.path })).revision;
    if (buffer !== b) return;
    b.revision = revision;
    b.saved = null;
    bar.set(null);
    await flush();
  });
}

/** The deleted bar's Save Again: the edits write the file anew. */
export function saveAgain(): Promise<void> {
  const b = buffer;
  if (!b) return Promise.resolve();
  b.revision = null;
  b.saved = null;
  bar.set(null);
  return flush();
}

/** The deleted bar's Close: the buffer is dropped; another spec opens, or the window closes when none is left. */
export function closeDeleted(): Promise<void> {
  return guard(async () => {
    const path = buffer?.path;
    buffer = null;
    bar.set(null);
    const other = get(specs).find((s) => s.path !== path);
    if (other) await openSpec(other.path);
    else await ipc.call('window_close');
  });
}

/** The window is closing: write the buffer, then close unless edits are still not written. */
async function onCloseRequested(): Promise<void> {
  await flush();
  if (dirty(buffer)) return;
  await guard(() => ipc.call('window_close'));
}

/** Listens to the window's `spec://changed` and `window://close-requested`; resolves with the function that stops. */
export async function startSpecEditor(): Promise<() => void> {
  const stops = await Promise.all([
    listenWindow<SpecChanged_Serialize>('spec://changed', (e) => void onChanged(e)),
    listenWindow<string[]>('window://close-requested', () => void onCloseRequested()),
  ]);
  return () => {
    for (const stop of stops) stop();
  };
}
