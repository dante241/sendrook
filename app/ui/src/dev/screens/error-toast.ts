// The main window with the panes stacked and an error card over it: `workspace.path_outside` for the
// client certificate, with Open Settings as its action, while the request's Settings tab is open and
// the response shows its Sent tab.
import { executeCommand } from '../../lib/commands';
import { notify } from '../../lib/stores/notify';
import { openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'error-card',
  async setup(ctx) {
    const settings = ctx.data.settings;
    ctx.data.settings = { ...settings, layout: { ...settings.layout, orientation: 'Horizontal' } };
    ctx.mockIpc({});
    await openMainWindow(ctx, { tab: 'settings', send: true, response: 'sent' });
    // The app clears notifications while it boots: raise the error once a request is open.
    notify.error(ctx.data.error, {
      action: { labelKey: 'palette-cmd-open-settings', run: () => void executeCommand('open-settings') },
    });
  },
} satisfies FixtureScreenModule;
