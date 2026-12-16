import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppInfo_Serialize, UserSettings_Serialize } from '../../bindings';
import { setLang, t } from '../../i18n';
import { settings } from '../../stores/settings';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import SettingsWindow from '../../../SettingsWindow.svelte';

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));

// Assistant comes last (M12A AC-27.a).
const SECTIONS = ['general', 'appearance', 'language', 'network', 'privacy', 'shortcuts', 'data', 'assistant'];

const info: AppInfo_Serialize = {
  version: '0.1.0',
  system_locale: null,
  settings_path: '/d/settings.json',
  data_dir: '/d',
  startup_ms: 1,
  settings_error: null,
  data_dir_warnings: [],
  history_error: null,
  platform: 'macos',
  appearance: null,
  color_theme: {
    info: { id: 'builtin:sendrook-default', name: 'Sendrook Default', author: null, source: { type: 'builtin' }, light: true, dark: true, swatch: { side: '#e6e6ea', main: '#ffffff' } },
    def: { schema: 'sendrook.theme/1', name: 'Sendrook Default', light: { colors: {} }, dark: { colors: {} } },
    forced: null,
  },
};

function initial(language: string | null = 'en'): UserSettings_Serialize {
  return {
    language,
    theme: 'Light',
    editor_font: null,
    editor_font_size: 12,
    ui_zoom_pct: 100,
    layout: { orientation: 'Horizontal', sidebar_visible: true, sidebar_px: 260, split_ratio: null, request_split_ratio: null },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2 * 1024 * 1024,
    allow_outside_workspace: false,
    recent_workspaces: [],
    onboarding_seen: true,
    show_welcome: true,
    http: { decompress: true },
    file_change: 'ask',
    network: { proxy_mode: 'system', proxy_url: null, no_proxy: '', pac_url: null, ca_cert_paths: [], client_certs: [] },
    history: { max_days: 30, max_entries: 5000, max_body_bytes: 1_048_576, per_request: 10 },
  } as UserSettings_Serialize;
}

/** Mounts the window on `/<search>` over a mocked engine that saves what `settings_set` sends. */
async function open(search = '', language: string | null = 'en') {
  let current = initial(language);
  let revision = 0;
  mockCommands({
    app_info: () => info,
    window_has_main: () => true,
    settings_get: () => ({ settings: current, revision }),
    settings_set: (a) => {
      current = a.settings;
      revision += 1;
      return { settings: current, revision };
    },
  });
  window.history.replaceState(null, '', `/${search}`);
  render(SettingsWindow);
  window.history.replaceState(null, '', '/');
  await waitFor(() => expect(document.querySelector('[data-testid="settings-theme"], [data-testid="settings-timeout"], [data-testid="shortcut-editor"]')).not.toBeNull());
}

const byId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const listed = () => [...document.querySelectorAll<HTMLElement>('[data-testid^="settings-section-"]')].map((b) => b.dataset.testid!.slice('settings-section-'.length));
const selected = () => document.querySelector<HTMLElement>('[data-testid^="settings-section-"][aria-current="page"]')?.dataset.testid;
const title = () => document.querySelector('.tbar .title')?.textContent?.trim();

async function search(text: string) {
  await fireEvent.input(byId('settings-search')!, { target: { value: text } });
}

beforeEach(() => {
  settings.reset();
  setLang('en');
});

afterEach(() => {
  cleanup();
  document.documentElement.removeAttribute('data-theme');
});

describe('settings window', () => {
  it('lists the eight sections in order and opens on General without a section in the URL', async () => {
    await open('?view=settings');
    expect(byId('settings-window')).not.toBeNull();
    expect(listed()).toEqual(SECTIONS);
    expect(selected()).toBe('settings-section-general');
    expect(title()).toBe(t('settings-section-general'));
    expect(byId('settings-timeout')).not.toBeNull();
    expect(byId('settings-theme')).toBeNull();
    // every section has its icon tile
    for (const id of SECTIONS) expect(byId(`settings-section-${id}`)!.querySelector('.tile svg')).not.toBeNull();
  });

  it('opens on the section the URL names, and on General when it names none it knows', async () => {
    await open('?view=settings&section=shortcuts');
    expect(selected()).toBe('settings-section-shortcuts');
    expect(title()).toBe(t('settings-section-shortcuts'));
    expect(byId('shortcut-editor')).not.toBeNull();
    cleanup();
    settings.reset();
    await open('?view=settings&section=nope');
    expect(selected()).toBe('settings-section-general');
  });

  it('asked for a section while open, it shows that section and clears a search hiding it', async () => {
    await open('?view=settings');
    await search('proxy');
    await emitEvent('settings://section', { section: 'shortcuts' });
    await waitFor(() => expect(selected()).toBe('settings-section-shortcuts'));
    expect(listed()).toEqual(SECTIONS);
    expect(byId('shortcut-editor')).not.toBeNull();
    await emitEvent('settings://section', { section: 'nope' });
    expect(selected()).toBe('settings-section-shortcuts');
  });

  it('a section click shows its pane in place of the previous one', async () => {
    await open('?view=settings');
    await fireEvent.click(byId('settings-section-privacy')!);
    expect(selected()).toBe('settings-section-privacy');
    expect(title()).toBe(t('settings-section-privacy'));
    expect(byId('settings-allow-outside')).not.toBeNull();
    expect(byId('settings-timeout')).toBeNull();
  });

  it('the search keeps the sections whose name or row labels contain the text, ignoring case and accents', async () => {
    await open('?view=settings');
    await search('THEME');
    expect(listed()).toEqual(['appearance']);
    await search('proxy');
    expect(listed()).toEqual(['network']);
    await search('net');
    expect(listed()).toEqual(['network']);
    await search('zzz-nothing');
    expect(listed()).toEqual([]);
    expect(byId('settings-window')!.textContent).toContain(t('settings-search-none'));
    await search('');
    expect(listed()).toEqual(SECTIONS);
  });

  it('the search reads the labels in the shown language', async () => {
    await open('?view=settings', 'vi');
    await waitFor(() => expect(title()).toBe(t('settings-section-general')));
    // "Giao diện" typed without its accents
    await search('giao dien');
    expect(listed()).toEqual(['appearance']);
  });

  it('choosing Dark saves it once at once, applies it to the window and offers no Save button', async () => {
    await open('?view=settings&section=appearance');
    const theme = byId('settings-theme') as HTMLSelectElement;
    expect(theme.tagName).toBe('SELECT');
    await fireEvent.change(theme, { target: { value: 'Dark' } });
    await waitFor(() => expect(calls('settings_set')).toHaveLength(1));
    expect((calls('settings_set')[0] as { settings: UserSettings_Serialize }).settings.theme).toBe('Dark');
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('dark'));
    const labels = [...document.querySelectorAll('button')].map((b) => b.textContent?.trim());
    expect(labels).not.toContain('Save');
    expect(byId('settings-save')).toBeNull();
  });

  it('zoom is a pop-up of percentages that saves the chosen one', async () => {
    await open('?view=settings&section=appearance');
    const zoom = byId('settings-zoom') as HTMLSelectElement;
    expect([...zoom.options].map((o) => o.value)).toEqual(['75', '90', '100', '110', '125', '150', '175', '200']);
    expect(zoom.selectedOptions[0].textContent).toBe('100%');
    await fireEvent.change(zoom, { target: { value: '125' } });
    await waitFor(() => expect(calls('settings_set')).toHaveLength(1));
    expect((calls('settings_set')[0] as { settings: UserSettings_Serialize }).settings.ui_zoom_pct).toBe(125);
  });

  it('turning Decompress responses off saves http.decompress false at once', async () => {
    await open('?view=settings');
    const el = byId('settings-decompress')!;
    const box = (el instanceof HTMLInputElement ? el : el.querySelector('input'))!;
    expect(box.checked).toBe(true);
    await fireEvent.click(box);
    await waitFor(() => expect(calls('settings_set')).toHaveLength(1));
    expect((calls('settings_set')[0] as { settings: UserSettings_Serialize }).settings.http).toEqual({ decompress: false });
  });

  it('the file change pop-up offers ask, reload if clean and keep mine and saves the chosen policy', async () => {
    await open('?view=settings');
    const policy = byId('settings-file-change') as HTMLSelectElement;
    expect(policy.tagName).toBe('SELECT');
    expect([...policy.options].map((o) => o.value).sort()).toEqual(['ask', 'keep_mine', 'reload_if_clean']);
    expect(policy.value).toBe('ask');
    await fireEvent.change(policy, { target: { value: 'keep_mine' } });
    await waitFor(() => expect(calls('settings_set')).toHaveLength(1));
    expect((calls('settings_set')[0] as { settings: UserSettings_Serialize }).settings.file_change).toBe('keep_mine');
  });
});
