// The main window with the console opened under the panes through the status bar toggle, listing the
// session's completed and failed requests.
import { openMainWindow, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'console-panel',
  async setup(ctx) {
    await openMainWindow(ctx, { send: true });
    (await shown('[data-testid="console-toggle"]'))?.click();
  },
} satisfies FixtureScreenModule;
