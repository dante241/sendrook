// The settings window on Assistant with a gateway: its base URL, bearer key saved, the `X-Tenant` routing
// header, two models (the first the default) and the 60 s idle timeout. Nothing is listed or tested: those
// commands run only when their buttons are pressed.
import SettingsWindow from '../../SettingsWindow.svelte';
import { gatewaySettings } from '../fixture-data';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'settings-assistant',
  async setup(ctx) {
    ctx.data.settings = { ...ctx.data.settings, ai: gatewaySettings() };
    ctx.mockIpc({ ai_key_state: () => true });
    ctx.mount(SettingsWindow, {});
    (await shown('[data-testid="settings-section-assistant"]'))?.click();
    await shown('[data-testid="settings-assistant-key-saved"]');
  },
} satisfies FixtureScreenModule;
