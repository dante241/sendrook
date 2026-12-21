// Settings window › Privacy update check: a Switch that follows `settings.updates.check`, a hint naming the only
// address it calls, turning it off saves through `settings_set` with the revision while keeping the skipped
// version, the settings search finds it, and en + vi strings.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppInfo_Serialize, UpdateSettings_Serialize, UserSettings_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import { notify } from '../../stores/notify';
import { settings } from '../../stores/settings';
import { calls, mockCommands } from '../../../test/ipc-mock';
import SettingsWindow from '../../../SettingsWindow.svelte';
import { SECTIONS } from './SettingsScreen.svelte';

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));

type Json = any;

const ftl = import.meta.glob('../../../../../../locales/*/settings.ftl', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;

/** `id = value` pairs of `locales/<language>/settings.ftl`. */
function messages(language: string): Map<string, string> {
  const text = Object.entries(ftl).find(([path]) => path.split('/').at(-2) === language)?.[1] ?? '';
  return new Map([...text.matchAll(/^([A-Za-z][\w-]*)\s*=\s*(.*)$/gm)].map((m) => [m[1], m[2].trim()]));
}

const REVISION = 4;

function userSettings(updates: UpdateSettings_Serialize, language = 'en'): UserSettings_Serialize {
  return {
    language,
    theme: 'Light',
    editor_font: null,
    editor_font_size: 12,
    ui_zoom_pct: 100,
    layout: { orientation: 'Horizontal', sidebar_visible: true, sidebar_px: 260, split_ratio: null, request_split_ratio: null },
    defaults: { timeout_ms: 30000 },
    ca_cert_path: null,
    display_limit_bytes: 2 * 1024 * 1024,
    allow_outside_workspace: true,
    recent_workspaces: [],
    onboarding_seen: true,
    show_welcome: true,
    http: { decompress: true },
    file_change: 'ask',
    network: { proxy_mode: 'system', proxy_url: null, no_proxy: '', pac_url: null, ca_cert_paths: [], client_certs: [] },
    history: { max_days: 30, max_entries: 5000, max_body_bytes: 1_048_576, per_request: 10 },
    trusted_workspaces: [],
    updates,
  } as UserSettings_Serialize;
}

const info = {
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
} as AppInfo_Serialize;

const ON: UpdateSettings_Serialize = { check: true, skipped_version: null };

const byId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const listed = () => [...document.querySelectorAll<HTMLElement>('[data-testid^="settings-section-"]')].map((b) => b.dataset.testid!.slice('settings-section-'.length));
const saved = () => calls('settings_set') as Json[];

/** Mounts the settings window over a mocked engine that stores what `settings_set` sends. */
async function mount(updates: UpdateSettings_Serialize, language = 'en') {
  let current = userSettings(updates, language);
  let revision = REVISION;
  mockCommands({
    settings_get: () => ({ settings: current, revision }),
    settings_set: (a) => {
      current = a.settings;
      revision += 1;
      return { settings: current, revision };
    },
    app_info: () => info,
    window_has_main: () => true,
  });
  render(SettingsWindow);
  await waitFor(() => expect(byId('settings-section-privacy')).not.toBeNull());
}

/** Mounts the window and opens Privacy; resolves with the update-check switch. */
async function openPrivacy(updates: UpdateSettings_Serialize = ON, language = 'en'): Promise<HTMLInputElement> {
  await mount(updates, language);
  await fireEvent.click(byId('settings-section-privacy')!);
  return waitFor(() => (byId('settings-update-check') as HTMLInputElement | null) ?? Promise.reject(new Error('no settings-update-check')));
}

/** The settings row holding `el`: the nearest ancestor that also holds the hint text. */
function rowText(el: HTMLElement, hint: string): string {
  let node: HTMLElement | null = el;
  while (node && !node.textContent?.includes(hint)) node = node.parentElement;
  return node?.textContent ?? '';
}

async function search(text: string) {
  await fireEvent.input(byId('settings-search')!, { target: { value: text } });
}

beforeEach(() => {
  setLang('en');
  notify.clear();
  settings.reset();
});

afterEach(() => cleanup());

describe('update check switch', () => {
  it('ac08_a_switch_in_privacy_checked_by_default', async () => {
    const sw = await openPrivacy(ON);
    expect(byId('settings-section-privacy')!.getAttribute('aria-current')).toBe('page');
    expect(sw.checked).toBe(true);
    const label = 'Check for updates automatically';
    expect(messages('en').get('settings-updates-check')).toBe(label);
    expect(rowText(sw, messages('en').get('settings-updates-check-hint') ?? '\u0000')).toContain(label);
  });

  it('ac08_a_switch_follows_updates_check_off', async () => {
    const sw = await openPrivacy({ check: false, skipped_version: null });
    expect(sw.checked).toBe(false);
  });

  it('ac08_b_hint_names_release_host', async () => {
    const hint = messages('en').get('settings-updates-check-hint');
    expect(hint).toBeTruthy();
    expect(hint).toContain('github.com/dante241/sendrook');
    const sw = await openPrivacy(ON);
    expect(rowText(sw, hint!)).toContain('github.com/dante241/sendrook');
  });

  it('ac08_c_off_saves_check_false_keeping_skipped_version', async () => {
    const sw = await openPrivacy({ check: true, skipped_version: '1.2.0' });
    await fireEvent.click(sw);
    await waitFor(() => expect(saved()).toHaveLength(1));
    const [call] = saved();
    expect(call.expectedRevision).toBe(REVISION);
    expect(call.settings.updates).toEqual({ check: false, skipped_version: '1.2.0' });
    // the rest of the settings is sent unchanged
    expect(call.settings.allow_outside_workspace).toBe(true);
    expect(call.settings.history).toEqual({ max_days: 30, max_entries: 5000, max_body_bytes: 1_048_576, per_request: 10 });
    await waitFor(() => expect((byId('settings-update-check') as HTMLInputElement).checked).toBe(false));
  });

  it('ac08_c_on_again_saves_check_true_keeping_skipped_version', async () => {
    const sw = await openPrivacy({ check: false, skipped_version: '2.0.1' });
    await fireEvent.click(sw);
    await waitFor(() => expect(saved()).toHaveLength(1));
    expect(saved()[0].settings.updates).toEqual({ check: true, skipped_version: '2.0.1' });
  });
});

describe('search', () => {
  it('ac08_d_privacy_rows_list_the_update_check', () => {
    const privacy = SECTIONS.find((s) => s.id === 'privacy');
    expect(privacy?.rows).toContain('settings-updates-check');
  });

  it('ac08_d_search_update_keeps_privacy', async () => {
    await mount(ON);
    await search('update');
    expect(listed()).toContain('privacy');
  });
});

describe('strings', () => {
  it('ac08_e_keys_in_en_and_vi', () => {
    const en = messages('en');
    const vi = messages('vi');
    for (const key of ['settings-updates-check', 'settings-updates-check-hint']) {
      expect(en.get(key), `en ${key}`).toBeTruthy();
      expect(vi.get(key), `vi ${key}`).toBeTruthy();
    }
    expect(vi.get('settings-updates-check')).toBe('Tự động kiểm tra cập nhật');
  });

  it('ac08_e_vi_label_and_hint_from_vi_file', async () => {
    const vi = messages('vi');
    const label = vi.get('settings-updates-check')!;
    const hint = vi.get('settings-updates-check-hint')!;
    const sw = await openPrivacy(ON, 'vi');
    await waitFor(() => expect(rowText(sw, hint)).toContain(label));
    expect(sw.checked).toBe(true);
    expect(document.body.textContent).not.toContain('Check for updates automatically');
    expect(document.body.textContent ?? '').not.toMatch(/settings-updates-check/);
  });
});
