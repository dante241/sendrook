import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, mockCommands, setWindowLabel } from '../../../test/ipc-mock';
import type { PluginCatalog, PluginInfo } from '../../bindings';
import { setLang } from '../../i18n';
import PluginDetail from './PluginDetail.svelte';
import PluginInfoCard from './PluginInfoCard.svelte';

// The plugin components: Provides lists auth types, then functions, importers and themes, each kind by
// name; Limits follows the engine's limits; a disabled plugin's Switch turns it on; a plugin that is
// not new and declares no permission has no permission card.

const info = (status: 'new' | 'enabled' | 'disabled', manifest: Record<string, unknown> = {}): PluginInfo =>
  ({
    installed: { id: 'p', version: '1.0.0', sha256: '', status, grants: { network: false, variables: false, secrets: false }, source: '/x/p.wasm', installed_unix_ms: 0 },
    manifest: { schema: 'sendrook.plugin/1', abi: 1, id: 'p', name: 'P', version: '1.0.0', description: '', provides: {}, permissions: {}, ...manifest },
    file: 'p.wasm',
    source_display: '/x/p.wasm',
    requested: { network: false, variables: false, secrets: false },
    theme_ids: [],
  }) as PluginInfo;
const catalog = (plugins: PluginInfo[], timeout_ms = 5000, memory_bytes = 67108864): PluginCatalog => ({
  plugins,
  auth_types: [],
  functions: [],
  limits: { timeout_ms, memory_bytes },
  warnings: [],
});

const byId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

beforeEach(() => {
  setLang('en');
  setWindowLabel('extensions');
  mockCommands({ plugin_set_enabled: () => null });
});

afterEach(cleanup);

describe('PluginInfoCard', () => {
  it('lists each kind by name, auth types first and themes last', () => {
    const p = info('enabled', {
      provides: {
        themes: [{ name: 'Zed' }, { name: 'Aurora' }],
        importers: [{ label: 'Thunder', extensions: [] }],
        functions: ['x.b', 'x.a'],
        auth: [{ type: 't', label: 'Token', fields: [] }],
      },
    });
    render(PluginInfoCard, { info: p, limits: catalog([]).limits });
    const lines = Array.from(byId('ext-plugin-provides')!.querySelectorAll('.val > span')).map((x) => text(x));
    expect(lines).toEqual(['Auth type “Token”', 'Template function x.a', 'Template function x.b', 'Importer “Thunder”', 'Theme “Aurora”', 'Theme “Zed”']);
  });

  it('shows the engine limits', () => {
    render(PluginInfoCard, { info: info('enabled'), limits: catalog([], 2500, 134217728).limits });
    expect(text(byId('ext-plugin-limits'))).toContain('2.5 s per call · 128 MB memory');
  });
});

describe('PluginDetail', () => {
  it('turning a disabled plugin on enables it', async () => {
    const p = info('disabled');
    render(PluginDetail, { info: p, catalog: catalog([p]), themes: null });
    const sw = byId('ext-plugin-switch')!;
    expect(sw.getAttribute('aria-checked')).toBe('false');
    await fireEvent.click(sw);
    await waitFor(() => expect(calls('plugin_set_enabled')).toEqual([{ id: 'p', enabled: true }]));
  });

  it('a plugin that is not new and declares no permission has no permission card', () => {
    const p = info('enabled');
    render(PluginDetail, { info: p, catalog: catalog([p]), themes: null });
    expect(byId('ext-plugin-permissions')).toBeNull();
    expect(byId('ext-plugin-info')).not.toBeNull();
  });
});
