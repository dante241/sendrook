// The main window on first run: `Post JSON` open and not sent yet, under the welcome panel that
// teaches the send shortcut, with the palette and shortcut sheet hints and Skip.
import { openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'onboarding',
  async setup(ctx) {
    ctx.data.settings = { ...ctx.data.settings, onboarding_seen: false };
    ctx.mockIpc({});
    await openMainWindow(ctx);
  },
} satisfies FixtureScreenModule;
