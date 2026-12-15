import { waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, emitEvent, mockCommands, setWindowLabel } from '../../test/ipc-mock';
import type { PluginCatalog, PluginPreview, ThemeCatalog, ThemeInfo, TemplateInfo, TemplateList } from '../bindings';
import {
  exportTheme,
  followExtensions,
  installFromFile,
  installPlugin,
  installPreviewed,
  loadExtensions,
  loadTemplates,
  moveSelection,
  pluginReplace,
  resetExtensions,
  selectExtension,
  selected,
  templateList,
  themeCatalog,
} from './extensions';
import { followPlugins } from './plugins';

// The Extensions store: which row an asked item selects (waiting for both lists, unknown → the theme in
// use, `templates` → the first template), what replaces a row that left its list, ↑/↓ stopping at the
// ends, late answers after a reset, the installed theme selected before the catalog event brings it, and
// the suggested export file name of a built-in theme. Plugins: they lead the sidebar order, a plugin
// that leaves gives way to the first plugin left (else the first theme), and a `.wasm` or a folder is
// installed as a plugin, asking first when it replaces one.

const LABEL = 'extensions';
const theme = (id: string, name: string, file?: string): ThemeInfo => ({
  id,
  name,
  author: null,
  source: file ? { type: 'file', file } : { type: 'builtin' },
  light: true,
  dark: true,
  swatch: { side: null, main: null },
});
const DEFAULT = theme('builtin:sendrook-default', 'Sendrook Default');
const NORD = theme('builtin:nord', 'Nord');
const FROST = theme('file:frost', 'Frost', 'frost.sendrook-theme.json');
const tpl = (path: string, name: string): TemplateInfo => ({
  path,
  name,
  kind: 'request',
  method: 'GET',
  url: '/',
  request_kind: 'http',
  headers: 0,
  has_body: false,
  description: null,
});
const A = tpl('templates/a.req.yaml', 'A');
const B = tpl('templates/b.req.yaml', 'B');

const catalogOf = (themes: ThemeInfo[], active: ThemeInfo = DEFAULT): ThemeCatalog => ({
  themes,
  active: { info: active, def: { schema: 'sendrook.theme/1', name: active.name, author: null, light: null, dark: null }, forced: null },
  warnings: [],
});
const listOf = (items: TemplateInfo[]): TemplateList => ({ workspace: 'Shop', items, warnings: [] });
const plugin = (id: string) => ({ installed: { id, status: 'enabled' }, manifest: { id, name: id } });
const pluginsOf = (ids: string[]): PluginCatalog =>
  ({ plugins: ids.map(plugin), auth_types: [], functions: [], limits: { timeout_ms: 5000, memory_bytes: 67108864 }, warnings: [] }) as never;
const pluginPreview = (replaces: PluginPreview['replaces']): PluginPreview =>
  ({ manifest: { id: 'p', name: 'P', version: '1.1.0' }, file: 'p.wasm', sha256: '', requested: {}, replaces, warnings: [] }) as never;

let catalog = catalogOf([DEFAULT, NORD]);
let list = listOf([A, B]);
let plugins = pluginsOf([]);
let preview = pluginPreview(null);
let release: (() => void) | null = null;

beforeEach(() => {
  catalog = catalogOf([DEFAULT, NORD]);
  list = listOf([A, B]);
  plugins = pluginsOf([]);
  preview = pluginPreview(null);
  release = null;
  setWindowLabel(LABEL);
  mockCommands({
    theme_list: () => catalog,
    template_list: () => list,
    plugin_list: () => plugins,
    plugin_preview: () => preview,
    plugin_install: () => plugin('p'),
    theme_preview: () => ({ info: FROST, def: { schema: 'sendrook.theme/1', name: 'Frost' }, warnings: [], replaces: null }),
    theme_install: () => FROST,
    theme_export: () => null,
    ...({ 'plugin:dialog|save': () => '/out/nord.sendrook-theme.json' } as object),
  });
  resetExtensions();
});

afterEach(() => resetExtensions());

describe('selecting', () => {
  it('waits for both lists before resolving an asked item', async () => {
    selectExtension('template:templates/b.req.yaml');
    expect(get(selected)).toBeNull();
    await loadExtensions('template:templates/b.req.yaml');
    expect(get(selected)).toBe('template:templates/b.req.yaml');
  });

  it('an unknown item, or templates without any, selects the theme in use', async () => {
    catalog = catalogOf([DEFAULT, NORD], NORD);
    await loadExtensions('template:templates/zzz.req.yaml');
    expect(get(selected)).toBe('theme:builtin:nord');
    list = listOf([]);
    await loadTemplates();
    selectExtension('templates');
    expect(get(selected)).toBe('theme:builtin:nord');
  });

  it('a template that left the list gives way to the first template, a theme to the first theme', async () => {
    await loadExtensions('template:templates/b.req.yaml');
    list = listOf([A]);
    await loadTemplates();
    expect(get(selected)).toBe('template:templates/a.req.yaml');

    const stop = await followExtensions();
    selectExtension('theme:builtin:nord');
    await emitEvent('themes://changed', catalogOf([DEFAULT]));
    expect(get(selected)).toBe('theme:builtin:sendrook-default');
    stop();
  });

  it('arrow moves cross from themes into templates and stop at the ends', async () => {
    await loadExtensions('theme:builtin:nord');
    moveSelection(1);
    expect(get(selected)).toBe('template:templates/a.req.yaml');
    moveSelection(-1);
    moveSelection(-1);
    moveSelection(-1);
    expect(get(selected)).toBe('theme:builtin:sendrook-default');
  });

  it('drops a list read sent before a reset', async () => {
    mockCommands({
      theme_list: () => catalog,
      template_list: () => new Promise((r) => (release = () => r(list))),
    });
    const loading = loadExtensions(null);
    await Promise.resolve();
    resetExtensions();
    release?.();
    await loading;
    expect(get(themeCatalog)).toBeNull();
    expect(get(selected)).toBeNull();
  });
});

describe('plugins', () => {
  it('lead the arrow order; plugins and an unknown plugin select the first plugin', async () => {
    plugins = pluginsOf(['a', 'b']);
    await loadExtensions('plugin:zz');
    expect(get(selected)).toBe('plugin:a');
    moveSelection(1);
    moveSelection(1);
    expect(get(selected)).toBe('theme:builtin:sendrook-default');
    selectExtension('plugins');
    expect(get(selected)).toBe('plugin:a');
  });

  it('a plugin asked before plugin_list answers waits for it', async () => {
    plugins = pluginsOf(['a', 'b']);
    mockCommands({ theme_list: () => catalog, template_list: () => list, plugin_list: () => new Promise((r) => (release = () => r(plugins))) });
    const loading = loadExtensions('plugin:b');
    await Promise.resolve();
    expect(get(selected)).toBeNull();
    release?.();
    await loading;
    expect(get(selected)).toBe('plugin:b');
  });

  it('a plugin that left gives way to the first plugin left, then to the first theme', async () => {
    plugins = pluginsOf(['a', 'b']);
    await loadExtensions('plugin:b');
    const stop = await followPlugins();
    await emitEvent('plugins://changed', pluginsOf(['a']));
    expect(get(selected)).toBe('plugin:a');
    await emitEvent('plugins://changed', pluginsOf([]));
    expect(get(selected)).toBe('theme:builtin:sendrook-default');
    stop();
  });

  it('a .wasm or a folder installs as a plugin and is selected before the catalog event lists it', async () => {
    await loadExtensions(null);
    await installFromFile('/in/p.wasm');
    await installFromFile('/in/p-folder');
    expect(calls('plugin_preview')).toEqual([{ path: '/in/p.wasm' }, { path: '/in/p-folder' }]);
    expect(calls('plugin_install')).toEqual([
      { path: '/in/p.wasm', replace: false },
      { path: '/in/p-folder', replace: false },
    ]);
    expect(calls('theme_preview')).toEqual([]);
    expect(get(selected)).toBe('plugin:p');
  });

  it('a plugin that replaces an installed one waits for the answer', async () => {
    preview = pluginPreview({ id: 'p', version: '1.0.0', widens: true });
    await loadExtensions(null);
    await installFromFile('/in/p.wasm');
    expect(calls('plugin_install')).toEqual([]);
    expect(get(pluginReplace)?.path).toBe('/in/p.wasm');
    await installPlugin('/in/p.wasm', true);
    expect(calls('plugin_install')).toEqual([{ path: '/in/p.wasm', replace: true }]);
    expect(get(pluginReplace)).toBeNull();
  });
});

describe('following the bound workspace', () => {
  it('another workspace reads its templates and selects the asked template of that list', async () => {
    await loadExtensions('template:templates/a.req.yaml');
    const stop = await followExtensions();
    const reads = calls('template_list').length;
    list = { workspace: 'Billing', items: [tpl('templates/c.req.yaml', 'C')], warnings: [] };
    await emitEvent('extensions://select', { item: 'template:templates/c.req.yaml', workspace: 'Billing' }, LABEL);
    await waitFor(() => expect(get(selected)).toBe('template:templates/c.req.yaml'));
    expect(calls('template_list')).toHaveLength(reads + 1);
    expect(get(templateList)?.workspace).toBe('Billing');
    stop();
  });

  it('a theme asked with the bound workspace is selected once its templates are read again', async () => {
    await loadExtensions(null);
    const stop = await followExtensions();
    await emitEvent('extensions://select', { item: 'theme:builtin:nord', workspace: 'Shop' }, LABEL);
    await waitFor(() => expect(get(selected)).toBe('theme:builtin:nord'));
    stop();
  });

  it('no workspace left empties the templates at once and leaves a template selection', async () => {
    await loadExtensions('template:templates/a.req.yaml');
    const stop = await followExtensions();
    const reads = calls('template_list').length;
    await emitEvent('extensions://select', { item: null, workspace: null }, LABEL);
    expect(get(templateList)).toEqual({ workspace: null, items: [], warnings: [] });
    expect(get(selected)).toBe('theme:builtin:sendrook-default');
    expect(calls('template_list')).toHaveLength(reads);
    stop();
  });

  it('a workspace with the same name reads its templates again', async () => {
    await loadExtensions(null);
    const stop = await followExtensions();
    const reads = calls('template_list').length;
    list = { workspace: 'Shop', items: [tpl('templates/c.req.yaml', 'C')], warnings: [] };
    await emitEvent('extensions://select', { item: 'template:templates/c.req.yaml', workspace: 'Shop' }, LABEL);
    await waitFor(() => expect(get(selected)).toBe('template:templates/c.req.yaml'));
    expect(calls('template_list')).toHaveLength(reads + 1);
    expect(get(templateList)?.items.map((i) => i.path)).toEqual(['templates/c.req.yaml']);
    stop();
  });
});

describe('installing and exporting', () => {
  it('selects the installed theme before the catalog event lists it', async () => {
    await loadExtensions(null);
    await installFromFile('/in/frost.sendrook-theme.json');
    await installPreviewed(false);
    expect(calls('theme_install')).toEqual([{ path: '/in/frost.sendrook-theme.json', replace: false }]);
    expect(get(selected)).toBe('theme:file:frost');
  });

  it('suggests the id as file name for a built-in theme', async () => {
    await exportTheme(NORD);
    const options = (calls('plugin:dialog|save' as never)[0] as { options: { defaultPath: string } }).options;
    expect(options.defaultPath).toBe('nord.sendrook-theme.json');
    expect(calls('theme_export')).toEqual([{ id: 'builtin:nord', path: '/out/nord.sendrook-theme.json' }]);
  });
});
