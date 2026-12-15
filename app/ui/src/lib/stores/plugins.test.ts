import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../test/ipc-mock';
import type { PluginCatalog } from '../bindings';
import { notify } from './notify';
import { followPlugins, loadPlugins, pluginCatalog, removePlugin, resetPlugins, setPluginGrants } from './plugins';

// The plugin store: the catalog `plugin_list` reads and `plugins://changed` replaces, an answer sent
// before a reset dropped, and a failed command or a removal warning shown as an error card.

const catalog = (ids: string[]): PluginCatalog =>
  ({ plugins: ids.map((id) => ({ installed: { id } })), auth_types: [], functions: [], limits: { timeout_ms: 5000, memory_bytes: 67108864 }, warnings: [] }) as never;

let release: (() => void) | null = null;

beforeEach(() => {
  release = null;
  notify.clear();
  resetPlugins();
  mockCommands({ plugin_list: () => catalog(['a']) });
});

afterEach(() => resetPlugins());

describe('the catalog', () => {
  it('is read by loadPlugins and replaced by plugins://changed', async () => {
    await loadPlugins();
    expect(get(pluginCatalog)?.plugins.map((p) => p.installed.id)).toEqual(['a']);
    const stop = await followPlugins();
    await emitEvent('plugins://changed', catalog(['b', 'c']));
    expect(get(pluginCatalog)?.plugins.map((p) => p.installed.id)).toEqual(['b', 'c']);
    stop();
  });

  it('drops a read sent before a reset', async () => {
    mockCommands({ plugin_list: () => new Promise((r) => (release = () => r(catalog(['a'])))) });
    const loading = loadPlugins();
    await Promise.resolve();
    resetPlugins();
    release?.();
    await loading;
    expect(get(pluginCatalog)).toBeNull();
  });
});

describe('commands', () => {
  it('a failed command shows its coded error', async () => {
    mockCommands({
      plugin_set_grants: () => {
        throw { code: 'plugin.not_installed', message: 'x', detail: { plugin: 'zz' } };
      },
    });
    await setPluginGrants('zz', { network: true, variables: false, secrets: false });
    expect(calls('plugin_set_grants')).toEqual([{ id: 'zz', grants: { network: true, variables: false, secrets: false } }]);
    expect(get(notify.errors).map((e) => e.error.code)).toEqual(['plugin.not_installed']);
  });

  it('a removal that could not use the Trash says so', async () => {
    mockCommands({ plugin_remove: () => ({ warnings: [{ code: 'workspace.trash_unavailable', message: 'x', args: {} }], settings: null }) });
    await removePlugin('a');
    expect(calls('plugin_remove')).toEqual([{ id: 'a' }]);
    expect(get(notify.errors).map((e) => e.error.code)).toEqual(['workspace.trash_unavailable']);
  });
});
