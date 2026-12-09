// The main window on first run: Login open and not sent yet, under the welcome panel that teaches the
// send shortcut, with the palette and shortcut sheet hints and Skip.
import App from '../../App.svelte';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'onboarding',
  async setup(ctx) {
    ctx.data.activeTab = ctx.data.ids.login;
    ctx.data.settings = { ...ctx.data.settings, onboarding_seen: false };
    ctx.mockIpc({});
    ctx.mount(App, {});
  },
} satisfies FixtureScreenModule;
