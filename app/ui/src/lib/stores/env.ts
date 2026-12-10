import { get, writable, type Readable } from 'svelte/store';
import type {
  EnvDeleteReceipt,
  EnvSources,
  Environment,
  EnvironmentSnapshot,
  Variable,
  WorkspaceEvent,
} from '../bindings';
import { errorInfo, ipc, listenWindow } from '../ipc';
import { notify } from './notify';

// Environments, globals and the active environment of the open workspace (`env_list`). Writes are
// compare-and-swap: each sends the revision of the snapshot shown; a `vars.stale_revision` answer is
// shown as an error card and the snapshot reloaded, never retried over someone else's change.

/** While subscribed, follows `workspace://changed` from any window. */
const store = writable<EnvironmentSnapshot | null>(null, (_set) => {
  const unlisten = listenWindow<WorkspaceEvent>('workspace://changed', changed);
  return () => void unlisten.then((stop) => stop());
});

function changed(e: WorkspaceEvent) {
  const snap = get(store);
  if (!snap) return;
  // Variables or environments changed elsewhere: read them again. Only the selection: take it as sent.
  if (e.vars_revision > snap.revision) void load();
  else if (e.active_env !== undefined && e.active_env !== snap.active) store.set({ ...snap, active: e.active_env });
}

async function load(): Promise<void> {
  try {
    store.set(await ipc.call('env_list'));
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Runs one command answering a snapshot; failures become an error card, a stale revision a reload too. */
async function apply(run: () => Promise<EnvironmentSnapshot>): Promise<void> {
  try {
    store.set(await run());
  } catch (e) {
    const info = errorInfo(e);
    notify.error(info);
    if (info.code === 'vars.stale_revision') await load();
  }
}

const revision = () => get(store)?.revision ?? 0;

/** Deletes environment `id` and shows the snapshot after it; the receipt carries the undo, `null` on failure. */
async function remove(id: string): Promise<EnvDeleteReceipt | null> {
  let receipt: EnvDeleteReceipt | null = null;
  await apply(async () => {
    receipt = await ipc.call('env_delete', { id, expectedRevision: revision() });
    return receipt.snapshot;
  });
  return receipt;
}

/** Answer of a read-only command; a failure becomes an error card and `null`. */
async function read<T>(run: () => Promise<T>): Promise<T | null> {
  try {
    return await run();
  } catch (e) {
    notify.error(errorInfo(e));
    return null;
  }
}

/** Copies environment `id` as "<name> copy" and shows the list holding it; the copy, `null` on failure. */
async function duplicate(id: string): Promise<Environment | null> {
  const copy = await read(() => ipc.call('env_duplicate', { id }));
  if (copy) await load();
  return copy;
}

export const env: {
  snapshot: Readable<EnvironmentSnapshot | null>;
  load(): Promise<void>;
  select(id: string | null): Promise<void>;
  create(name: string): Promise<void>;
  save(e: Environment): Promise<void>;
  remove(id: string): Promise<EnvDeleteReceipt | null>;
  restore(undo: number): Promise<void>;
  setGlobals(v: Variable[]): Promise<void>;
  duplicate(id: string): Promise<Environment | null>;
  /** Requests using a variable of environment `id`, or only variable `name`. */
  usage(id: string, name?: string): Promise<number | null>;
  setLocal(envId: string, name: string, value: string | null): Promise<void>;
  sources(): Promise<EnvSources | null>;
  yaml(id: string): Promise<string | null>;
} = {
  snapshot: { subscribe: store.subscribe },
  load,
  select: (id) => apply(() => ipc.call('env_select', { id })),
  create: (name) => apply(() => ipc.call('env_create', { name, expectedRevision: revision() })),
  save: (environment) => apply(() => ipc.call('env_save', { environment, expectedRevision: revision() })),
  remove,
  restore: (undo) => apply(() => ipc.call('env_restore', { undo })),
  setGlobals: (variables) => apply(() => ipc.call('globals_set', { variables, expectedRevision: revision() })),
  duplicate,
  usage: (id, name) => read(() => ipc.call('env_usage', { id, name: name ?? null })),
  setLocal: (envId, name, value) => apply(() => ipc.call('env_set_local', { envId, name, value })),
  sources: () => read(() => ipc.call('env_sources')),
  yaml: (id) => read(() => ipc.call('env_yaml', { id })),
};
