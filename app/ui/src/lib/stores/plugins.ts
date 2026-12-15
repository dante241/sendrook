import { writable } from 'svelte/store';
import type { PluginCatalog, PluginGrants } from '../bindings';
import { errorInfo, ipc } from '../ipc';
import { notify } from './notify';

// The installed plugins as the engine lists them (`plugin_list`, then every `plugins://changed`), for the
// Extensions window and the auth editor, and the commands that change one. A change comes back through
// `plugins://changed`; a failed command is reported. `resetPlugins` drops answers of reads sent before it.

export const PLUGINS_CHANGED = 'plugins://changed';

export const pluginCatalog = writable<PluginCatalog | null>(null);

export const pluginItem = (id: string) => `plugin:${id}`;

let generation = 0;

/** Reads the catalog; a failure is reported and keeps what is shown. */
export async function loadPlugins(): Promise<void> {
  const gen = generation;
  try {
    const next = await ipc.call('plugin_list');
    if (gen === generation) pluginCatalog.set(next);
  } catch (e) {
    if (gen === generation) notify.error(errorInfo(e));
  }
}

/** Follows `plugins://changed`; resolves with the function that stops it. */
export function followPlugins(): Promise<() => void> {
  return ipc.listen<PluginCatalog>(PLUGINS_CHANGED, (next) => pluginCatalog.set(next));
}

/** Forgets the catalog; late answers are dropped. */
export function resetPlugins(): void {
  generation++;
  pluginCatalog.set(null);
}

async function run(command: Promise<unknown>): Promise<void> {
  try {
    await command;
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Enables plugin `id` with `grants`. */
export function approvePlugin(id: string, grants: PluginGrants): Promise<void> {
  return run(ipc.call('plugin_approve', { id, grants }));
}

export function setPluginEnabled(id: string, enabled: boolean): Promise<void> {
  return run(ipc.call('plugin_set_enabled', { id, enabled }));
}

export function setPluginGrants(id: string, grants: PluginGrants): Promise<void> {
  return run(ipc.call('plugin_set_grants', { id, grants }));
}

/** Removes plugin `id`; what the engine could not do cleanly (no Trash) is reported. */
export async function removePlugin(id: string): Promise<void> {
  try {
    const removed = await ipc.call('plugin_remove', { id });
    for (const w of removed.warnings) notify.error({ code: w.code, message: w.message, detail: w.args ?? {} });
  } catch (e) {
    notify.error(errorInfo(e));
  }
}
