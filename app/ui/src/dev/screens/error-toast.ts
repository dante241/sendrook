// The main window with the panes stacked and an error card over it: `workspace.path_outside` for the
// client certificate, titled with what failed and with Open Settings as its action, while the request's
// Settings tab is open, the response shows its Sent tab and the URL field has focus.
import { executeCommand } from '../../lib/commands';
import { notify } from '../../lib/stores/notify';
import { focusUrl, openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'error-card',
  async setup(ctx) {
    const settings = ctx.data.settings;
    // The request pane takes 368 of the 737 px under the URL bar, so the response pane starts on a whole
    // pixel as in the mockup (a fractional start shifts its text rows by a pixel).
    ctx.data.settings = { ...settings, layout: { ...settings.layout, orientation: 'Horizontal', split_ratio: 368 / 737 } };
    ctx.mockIpc({});
    await openMainWindow(ctx, { tab: 'settings', send: true, response: 'sent' });
    // The app clears notifications while it boots: raise the error once a request is open.
    notify.error(ctx.data.error, {
      titleKey: 'notify-cert-unreadable',
      action: { labelKey: 'notify-open-settings', run: () => void executeCommand('open-settings') },
    });
    focusUrl();
  },
} satisfies FixtureScreenModule;
