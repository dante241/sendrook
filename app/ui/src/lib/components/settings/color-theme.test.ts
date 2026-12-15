import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import type { ActiveTheme_Serialize, ThemeCatalog_Serialize, ThemeInfo_Serialize, UserSettings_Serialize } from '../../bindings';
import { settings } from '../../stores/settings';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import SettingsScreen from './SettingsScreen.svelte';

function info(id: string, name: string, light: boolean, dark: boolean): ThemeInfo_Serialize {
  return { id, name, author: null, source: { type: 'builtin' }, light, dark, swatch: { side: '#333333', main: '#222222' } };
}

const DEFAULT = info('builtin:sendrook-default', 'Sendrook Default', true, true);
const NORD = info('builtin:nord', 'Nord', false, true);
const FROST = info('file:frost', 'Frost', true, true);

function active(theme: ThemeInfo_Serialize, forced: 'Light' | 'Dark' | null = null): ActiveTheme_Serialize {
  return { info: theme, def: { schema: 'sendrook.theme/1', name: theme.name, dark: { colors: {} } }, forced } as ActiveTheme_Serialize;
}

function catalog(themes: ThemeInfo_Serialize[], inUse: ActiveTheme_Serialize = active(DEFAULT)): ThemeCatalog_Serialize {
  return { themes, active: inUse, warnings: [] };
}

function stored(patch: Partial<UserSettings_Serialize> = {}): UserSettings_Serialize {
  return {
    language: 'en',
    theme: 'Light',
    editor_font: null,
    editor_font_size: 12,
    ui_zoom_pct: 100,
    layout: { orientation: 'Horizontal', sidebar_visible: true, sidebar_px: 260, split_ratio: null },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2 * 1024 * 1024,
    allow_outside_workspace: false,
    recent_workspaces: [],
    history: { max_days: 30, max_entries: 5000, max_body_bytes: 1_048_576, per_request: 10 },
    ...patch,
  } as UserSettings_Serialize;
}

/** The Appearance pane over an engine listing `list` and saving what `settings_set` sends. */
async function appearance(list: ThemeCatalog_Serialize, saved = stored()) {
  let current = saved;
  let revision = 0;
  mockCommands({
    settings_get: () => ({ settings: current, revision }),
    settings_set: (a) => {
      current = a.settings;
      revision += 1;
      return { settings: current, revision };
    },
    app_info: () => ({ data_dir: '/data', data_dir_warnings: [], history_error: null }),
    window_has_main: () => true,
    theme_list: () => list,
    window_open_extensions: () => null,
  });
  await settings.load(null);
  render(SettingsScreen, { section: 'appearance' });
  await waitFor(() => expect(names()).toEqual(list.themes.map((t) => t.name)));
}

function select(testid: string): HTMLSelectElement {
  const el = document.querySelector<HTMLSelectElement>(`[data-testid="${testid}"]`);
  if (!el) throw new Error(`no ${testid}`);
  return el;
}

function names(): string[] {
  return [...select('settings-color-theme').options].map((o) => o.textContent?.trim() ?? '');
}

function labelOf(el: HTMLElement): string {
  return document.getElementById(el.getAttribute('aria-labelledby') ?? '')?.textContent?.trim() ?? '';
}

function savedTheme(): string | null | undefined {
  return (calls('settings_set').at(-1) as { settings: UserSettings_Serialize }).settings.color_theme;
}

afterEach(() => cleanup());

describe('Settings › Appearance › Theme', () => {
  it('labels both rows, captions the theme row and lists the catalog in order', async () => {
    await appearance(catalog([DEFAULT, NORD]));
    expect(labelOf(select('settings-theme'))).toBe('Appearance');
    expect(labelOf(select('settings-color-theme'))).toBe('Theme');
    expect(document.body.textContent).toContain('Installed from a theme file or plugin');
    expect(select('settings-color-theme').selectedOptions[0].textContent?.trim()).toBe('Sendrook Default');
  });

  it('saves the picked theme id, and null for the default theme', async () => {
    await appearance(catalog([DEFAULT, NORD]));
    await fireEvent.change(select('settings-color-theme'), { target: { value: NORD.id } });
    await waitFor(() => expect(calls('settings_set')).toHaveLength(1));
    expect(savedTheme()).toBe(NORD.id);
    await fireEvent.change(select('settings-color-theme'), { target: { value: DEFAULT.id } });
    await waitFor(() => expect(calls('settings_set')).toHaveLength(2));
    expect(savedTheme() ?? null).toBeNull();
  });

  it('shows the theme the engine reports in use, not the saved id', async () => {
    await appearance(catalog([DEFAULT, NORD], active(NORD)), stored({ color_theme: 'file:gone' }));
    expect(select('settings-color-theme').value).toBe(NORD.id);
  });

  it('Manage… opens the Extensions window on its themes', async () => {
    await appearance(catalog([DEFAULT, NORD]));
    const manage = document.querySelector<HTMLElement>('[data-testid="settings-color-theme-manage"]')!;
    expect(manage.textContent?.trim()).toBe('Manage…');
    await fireEvent.click(manage);
    await waitFor(() => expect(calls('window_open_extensions')).toEqual([{ item: 'themes' }]));
  });

  it('a theme with one version disables Appearance, keeps the saved mode and says why', async () => {
    await appearance(catalog([DEFAULT, NORD], active(NORD, 'Dark')), stored({ theme: 'Light', color_theme: NORD.id }));
    const mode = select('settings-theme');
    await waitFor(() => expect(mode.disabled).toBe(true));
    expect(mode.value).toBe('Light');
    expect(document.querySelector('[data-testid="settings-theme-forced"]')?.textContent?.trim()).toBe('Nord has only a dark version');
  });

  it('Appearance stays enabled without a forced mode', async () => {
    await appearance(catalog([DEFAULT, NORD]));
    expect(select('settings-theme').disabled).toBe(false);
    expect(document.querySelector('[data-testid="settings-theme-forced"]')).toBeNull();
  });

  it('a themes change while open updates the list', async () => {
    await appearance(catalog([DEFAULT, NORD]));
    await emitEvent('themes://changed', catalog([DEFAULT, NORD, FROST]));
    await waitFor(() => expect(names()).toEqual(['Sendrook Default', 'Nord', 'Frost']));
  });

  it('follows the theme in use when the engine reports a new one', async () => {
    await appearance(catalog([DEFAULT, NORD]));
    await emitEvent('themes://changed', catalog([DEFAULT, NORD], active(NORD)));
    await waitFor(() => expect(select('settings-color-theme').value).toBe(NORD.id));
  });
});
