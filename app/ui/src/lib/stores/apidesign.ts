// The API Design window's shared state: the spec files of the sidebar, the spec open in the editor,
// its live lint, the Editor / Docs Preview switch, the problem chosen in the gutter or the Problems
// panel and the position to reveal in the editor. The editor registers its flush / undo / redo here,
// so the menu bridge and a spec switch reach it without importing it.

import { get, writable } from 'svelte/store';
import type { SpecEntry_Serialize, SpecLint_Serialize, SpecProblem, SpecText } from '../bindings';
import { errorInfo, ipc } from '../ipc';
import { notify } from './notify';

export type ApiDesignView = 'editor' | 'docs';

/** What the editor does for the window: write its pending edits now, undo / redo in its own history. */
export interface EditorHooks {
  flush: () => Promise<void>;
  undo: () => void;
  redo: () => void;
}

export const specs = writable<SpecEntry_Serialize[]>([]);
export const current = writable<SpecText | null>(null);
export const lint = writable<SpecLint_Serialize | null>(null);
export const view = writable<ApiDesignView>('editor');
export const selectedProblem = writable<SpecProblem | null>(null);
/** The last position asked for by `reveal`; a new object each time, so the same place reveals again. */
export const revealed = writable<{ line: number; column: number } | null>(null);

let editor: EditorHooks | null = null;

/** Installs the editor's hooks; returns the function that removes them again. */
export function registerEditor(hooks: EditorHooks): () => void {
  editor = hooks;
  return () => {
    if (editor === hooks) editor = null;
  };
}

/** Writes the editor's pending edits (nothing when no editor is mounted). */
export async function flushEditor(): Promise<void> {
  await editor?.flush();
}

export function undoEditor(): void {
  editor?.undo();
}

export function redoEditor(): void {
  editor?.redo();
}

/** Asks the editor to put the cursor on `line`, `column` (1-based) and scroll it into view. */
export function reveal(line: number, column: number): void {
  revealed.set({ line, column });
}

/** Reloads the sidebar's list (`spec_list`); a failure is shown and keeps the old list. */
export async function refreshSpecs(): Promise<void> {
  try {
    specs.set(await ipc.call('spec_list'));
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

function show(text: SpecText | null): void {
  current.set(text);
  lint.set(null);
  selectedProblem.set(null);
}

/** Opens the spec at `path` after the editor wrote the edits of the one open before. */
export async function openSpec(path: string): Promise<void> {
  try {
    await flushEditor();
    show(await ipc.call('spec_read', { path }));
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Creates a spec named `name` and opens it; rejects with the engine's error (e.g. `spec.exists`). */
export async function createSpec(name: string): Promise<void> {
  await flushEditor();
  const text = await ipc.call('spec_create', { name });
  show(text);
  await refreshSpecs();
}

/** Renames the spec at `path` to `name`; the open spec follows its new path. Rejects with the engine's error. */
export async function renameSpec(path: string, name: string): Promise<void> {
  if (get(current)?.path === path) await flushEditor();
  const renamed = await ipc.call('spec_rename', { path, name });
  current.update((c) => (c?.path === path ? { ...c, path: renamed } : c));
  await refreshSpecs();
}

/** Moves the spec at `path` to the trash; the editor closes it when it was open. Rejects with the engine's error. */
export async function deleteSpec(path: string): Promise<void> {
  await ipc.call('spec_delete', { path });
  if (get(current)?.path === path) show(null);
  await refreshSpecs();
}
