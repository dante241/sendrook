// The ScriptsTests artboard: `Post JSON` on its Scripts tab (the Post-response block, four lines) and sent,
// the response on its Tests tab (3/3: two assertions and the script's `echoes name`), and the console opened
// under the panes with the script's `lastUser` line below its request, after the focus has left its filter.
import { focusUrl, openMainWindow, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'scripts-panel',
  async setup(ctx) {
    await openMainWindow(ctx, { tab: 'scripts', send: true, response: 'tests' });
    await shown('[data-testid="tests-row"]');
    (await shown('[data-testid="console-toggle"]'))?.click();
    (await shown<HTMLInputElement>('[data-testid="console-search"]'))?.blur();
    await shown('[data-testid="console-script-line"]');
    // As `main`: the mockup shows the URL field focused.
    focusUrl();
  },
} satisfies FixtureScreenModule;
