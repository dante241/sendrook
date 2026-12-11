// The settings window on Data: the data folder (shown as the mockup writes it, under `~`), history
// kept 30 days or 5000 entries, 10 responses per request, the body size kept, Cookies and Clear history.
import SettingsWindow from '../../SettingsWindow.svelte';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'settings-window',
  async setup(ctx) {
    ctx.mockIpc({
      app_info: () => ({
        version: '0.1.0',
        system_locale: ctx.lang === 'vi' ? 'vi-VN' : 'en-US',
        settings_path: '~/Library/Application Support/Sendrook/settings.json',
        data_dir: '~/Library/Application Support/Sendrook',
        startup_ms: 84,
        settings_error: null,
        data_dir_warnings: [],
        history_error: null,
        platform: 'macos',
        appearance: null,
      }),
    });
    ctx.mount(SettingsWindow, {});
    (await shown('[data-testid="settings-section-data"]'))?.click();
    await shown('[data-testid="settings-history-days"]');
  },
} satisfies FixtureScreenModule;
