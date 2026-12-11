import { cleanup, render, waitFor } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';
import type { UserSettings_Serialize } from '../../bindings';
import { settings } from '../../stores/settings';
import { mockCommands } from '../../../test/ipc-mock';
import SettingsScreen from './SettingsScreen.svelte';

// A new `locales/fr/` directory only adds `fr` to the runtime's languages.
vi.mock('../../i18n', async (importOriginal) => {
  const real = await importOriginal<typeof import('../../i18n')>();
  return { ...real, available: [...real.available, 'fr'] };
});
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));

afterEach(() => cleanup());

it('offers every available language, named in its own language', async () => {
  mockCommands({
    settings_get: () => ({
      settings: {
        language: null,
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
      } satisfies UserSettings_Serialize,
      revision: 0,
    }),
    app_info: () => ({ version: '0.1.0', system_locale: null, settings_path: '/d/settings.json', data_dir: '/d', startup_ms: 1, data_dir_warnings: [], history_error: null }),
  });
  await settings.load(null);
  render(SettingsScreen, {});

  const select = await waitFor(() => {
    const el = document.querySelector<HTMLSelectElement>('[data-testid="settings-language"]');
    expect(el).not.toBeNull();
    return el!;
  });
  const options = Object.fromEntries([...select.options].map((o) => [o.value, o.textContent?.trim()]));
  expect(options).toMatchObject({ en: 'English', vi: 'Tiếng Việt', fr: 'français' });
});
