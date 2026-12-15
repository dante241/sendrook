import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import ExtensionsWindow from './ExtensionsWindow.svelte';
import type { ThemeCatalog, ThemeInfo } from './lib/bindings';
import { setLang } from './lib/i18n';
import { setMenuBackend, type MenuEntry } from './lib/native-menu';
import { resetExtensions } from './lib/stores/extensions';
import { settings } from './lib/stores/settings';
import { calls, emitEvent, mockCommands, setWindowLabel } from './test/ipc-mock';

// The Extensions window: it opens on the URL's `item`, shows the detail of the selected row (theme or
// template) and moves to another one on `extensions://select`; Use Theme follows `themes://changed`
// without reading the catalog again; a theme file chosen through Install from File… → Files… that fails
// its preview leaves a coded error card.

const theme = (id: string, name: string): ThemeInfo => ({
  id,
  name,
  author: null,
  source: { type: 'builtin' },
  light: false,
  dark: true,
  swatch: { side: null, main: null },
});
const DEFAULT = theme('builtin:sendrook-default', 'Sendrook Default');
const NORD = theme('builtin:nord', 'Nord');
const catalog = (active: ThemeInfo): ThemeCatalog => ({
  themes: [DEFAULT, NORD],
  active: { info: active, def: { schema: 'sendrook.theme/1', name: active.name, author: null, light: null, dark: null }, forced: null },
  warnings: [],
});
const TEMPLATE = {
  path: 'templates/a.req.yaml',
  name: 'A',
  kind: 'request',
  method: 'GET',
  url: '/a',
  request_kind: 'http',
  headers: 0,
  has_body: false,
  description: null,
} as const;

const byId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

beforeEach(() => {
  setLang('en');
  settings.reset();
  resetExtensions();
  setWindowLabel('extensions');
  mockCommands({
    app_info: () => ({ platform: 'macos', system_locale: 'en', appearance: null, settings_error: null, color_theme: catalog(DEFAULT).active }),
    settings_get: () => ({ settings: { onboarding_seen: true }, revision: 1 }),
    settings_set: ({ settings: s }) => ({ settings: s, revision: 2 }),
    theme_list: () => catalog(DEFAULT),
    template_list: () => ({ workspace: 'Shop', items: [TEMPLATE], warnings: [] }),
    plugin_list: () => ({ plugins: [], auth_types: [], functions: [], limits: { timeout_ms: 5000, memory_bytes: 67108864 }, warnings: [] }),
    template_read: () => ({ kind: 'request', request: { id: '01HX0000000000000000000000', name: 'A', method: 'GET', url: '/a' } }),
    theme_preview: () => {
      throw { code: 'color_theme.no_variant', message: 'x', detail: {} };
    },
    ...({ 'plugin:dialog|open': () => '/in/bad.sendrook-theme.json', 'plugin:window|show': () => null } as object),
  });
});

afterEach(() => {
  cleanup();
  setMenuBackend(null);
  resetExtensions();
  window.history.replaceState(null, '', '/');
});

describe('the Extensions window', () => {
  it('opens on the URL item and follows extensions://select', async () => {
    window.history.replaceState(null, '', '/?view=extensions&item=theme%3Abuiltin%3Anord');
    render(ExtensionsWindow);
    await waitFor(() => expect(text(byId('ext-toolbar-title'))).toBe('Nord'));
    await emitEvent('extensions://select', { item: 'template:templates/a.req.yaml', workspace: 'Shop' }, 'extensions');
    await waitFor(() => expect(text(byId('ext-toolbar-subtitle'))).toBe('Request template · templates/a.req.yaml · Shop'));
  });

  it('Use Theme reads In Use once themes://changed brings the new catalog, without theme_list', async () => {
    window.history.replaceState(null, '', '/?view=extensions&item=theme%3Abuiltin%3Anord');
    render(ExtensionsWindow);
    await waitFor(() => expect(text(byId('ext-use-theme'))).toBe('Use Theme'));
    await waitFor(() => expect(calls('settings_get')).toHaveLength(1));
    const lists = calls('theme_list').length;
    await fireEvent.click(byId('ext-use-theme')!);
    await waitFor(() => expect(calls('settings_set')).toHaveLength(1));
    await emitEvent('themes://changed', catalog(NORD));
    await waitFor(() => expect(text(byId('ext-use-theme'))).toBe('In Use'));
    expect((byId('ext-use-theme') as HTMLButtonElement).disabled).toBe(true);
    expect(calls('theme_list')).toHaveLength(lists);
  });

  it('a theme file whose preview fails shows its coded error and no sheet', async () => {
    let menu: MenuEntry[] = [];
    setMenuBackend(async (items) => {
      menu = items;
    });
    render(ExtensionsWindow);
    await fireEvent.click(await waitFor(() => byId('ext-install')!));
    const files = await waitFor(() => {
      const e = menu.find((x) => 'id' in x && x.id === 'ext-install-files');
      if (!e || !('action' in e)) throw new Error('no Files… entry');
      return e;
    });
    await files.action();
    await waitFor(() => expect(document.querySelector('[data-testid="error-card"][data-code="color_theme.no_variant"]')).not.toBeNull());
    expect(byId('ext-preview-sheet')).toBeNull();
  });
});
