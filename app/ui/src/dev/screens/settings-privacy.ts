// The settings window on Privacy: the outside-workspace switch and the trusted workspaces table with
// two workspaces (trusted Nov 16 and Dec 2, as in the mockup) and Revoke Trust under it.
import SettingsWindow from '../../SettingsWindow.svelte';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'settings-window',
  async setup(ctx) {
    ctx.data.settings = {
      ...ctx.data.settings,
      trusted_workspaces: [
        { id: '01HXTRUST00000000000000CV1', root: '~/Projects/cv', trusted_unix_ms: Date.UTC(2025, 10, 16, 12) },
        { id: '01HXTRUST00000000000000PAY', root: '~/Projects/payments-api', trusted_unix_ms: Date.UTC(2025, 11, 2, 12) },
      ],
    };
    ctx.mockIpc({});
    ctx.mount(SettingsWindow, {});
    (await shown('[data-testid="settings-section-privacy"]'))?.click();
    await shown('[data-testid="settings-trusted-table"]');
  },
} satisfies FixtureScreenModule;
