// The workspaces window's state: the recent workspaces (`workspaces_list`), which one is selected and
// its details (`workspaces_info`). Every change is one `workspaces_*` command followed by a reload, so
// the list and the details always show what the engine has; a failed command leaves both as they were
// and shows its error card.

import { get, writable } from 'svelte/store';
import type { FileChangePolicy, Id, RequestSettings_Deserialize, WorkspaceEntry, WorkspaceInfo_Serialize, WorkspacesSelect } from '../bindings';
import { errorInfo, ipc, listenWindow } from '../ipc';
import { notify } from './notify';

export interface WorkspacesState {
  entries: WorkspaceEntry[];
  /** Path of the selected workspace; null when the list is empty. */
  selected: string | null;
  /** Details of the selected workspace; null while they load or when its folder is missing. */
  info: WorkspaceInfo_Serialize | null;
}

/** Sent by the backend when the window, already open, is asked to show another workspace. */
export const WORKSPACES_SELECT = 'workspaces://select';

const store = writable<WorkspacesState>({ entries: [], selected: null, info: null });
/** Bumped by every list / details request, so an older answer arriving late is dropped. */
let listGen = 0;
let infoGen = 0;

/**
 * The selection after a reload: the same workspace when still listed, else the one that took the
 * removed row's place (the next, or the last when the removed one was last), else the first.
 */
function keep(entries: WorkspaceEntry[], selected: string | null, before: WorkspaceEntry[]): string | null {
  if (entries.some((e) => e.path === selected)) return selected;
  const at = before.findIndex((e) => e.path === selected);
  const next = at < 0 ? undefined : (before.slice(at + 1).find((e) => entries.some((x) => x.path === e.path)) ?? entries.at(-1));
  return (next ?? entries[0])?.path ?? null;
}

async function showInfo(path: string | null): Promise<void> {
  const gen = ++infoGen;
  const entry = get(store).entries.find((e) => e.path === path);
  store.update((s) => ({ ...s, info: entry && !entry.missing && s.info?.path === path ? s.info : null }));
  if (!entry || entry.missing) return;
  try {
    const info = await ipc.call('workspaces_info', { path: entry.path });
    if (gen === infoGen && get(store).selected === entry.path) store.update((s) => ({ ...s, info }));
  } catch (e) {
    if (gen === infoGen) notify.error(errorInfo(e));
  }
}

/** Reloads the list, keeps (or moves) the selection and reloads its details. */
async function load(): Promise<void> {
  const gen = ++listGen;
  let entries: WorkspaceEntry[];
  try {
    entries = await ipc.call('workspaces_list');
  } catch (e) {
    notify.error(errorInfo(e));
    return;
  }
  if (gen !== listGen) return;
  const s = get(store);
  store.set({ ...s, entries, selected: keep(entries, s.selected, s.entries) });
  await showInfo(get(store).selected);
}

/** Runs one command and reloads; on failure shows its error and changes nothing. */
async function run<T>(command: () => Promise<T>, then?: (result: T) => void): Promise<boolean> {
  try {
    const result = await command();
    then?.(result);
  } catch (e) {
    notify.error(errorInfo(e));
    return false;
  }
  await load();
  return true;
}

const selectPath = (path: string) => store.update((s) => ({ ...s, selected: path }));

export const workspaces = {
  subscribe: store.subscribe,

  /** Starts over with `selected` preselected (the first row once loaded when null or not listed). */
  reset(selected: string | null = null): void {
    listGen++;
    infoGen++;
    store.set({ entries: [], selected, info: null });
  },

  load,

  select(path: string): void {
    if (get(store).selected === path) return;
    selectPath(path);
    void showInfo(path);
  },

  /** Selects what the backend's `workspaces://select` names, after a reload (it may be new to the list). */
  listen(): Promise<() => void> {
    return listenWindow<WorkspacesSelect>(WORKSPACES_SELECT, ({ path }) => {
      selectPath(path);
      void load();
    });
  },

  rename: (path: string, name: string) => run(() => ipc.call('workspaces_rename', { path, name })),

  /** Moves the folder to `to` and keeps it selected there. */
  move: (path: string, to: string) => run(() => ipc.call('workspaces_move', { path, to }), (info) => selectPath(info.path)),

  setDefaultEnv: (path: string, env: Id | null) => run(() => ipc.call('workspaces_set_default_env', { path, env })),

  setDefaults: (path: string, settings: RequestSettings_Deserialize) =>
    run(() => ipc.call('workspaces_set_defaults', { path, settings })),

  /** What this checkout does when an open request changes on disk; `null` follows the user setting. */
  setFileChange: (path: string, policy: FileChangePolicy | null) =>
    run(() => ipc.call('workspaces_set_file_change', { path, policy })),

  /** Whether this checkout reloads open requests that change on disk. */
  setReload: (path: string, reload: boolean) => run(() => ipc.call('workspaces_set_reload', { path, reload })),

  forget: (path: string) => run(() => ipc.call('workspaces_forget', { path })),

  /** Points a missing workspace at the folder it now lives in and keeps it selected. */
  relocate: (path: string, to: string) => run(() => ipc.call('workspaces_relocate', { path, to }), (entry) => selectPath(entry.path)),

  trash: (path: string) => run(() => ipc.call('workspaces_trash', { path })),

  reveal: (path: string) => run(() => ipc.call('workspaces_reveal', { path })),

  open: (path: string) => run(() => ipc.call('workspaces_open', { path })),
};
