// The main window with the Cookies sheet over it: the workspace jar in one table, the `theme` cookie
// selected and edited in the card below, + / − under the table and Clear All in the foot; the
// response behind shows its Cookies tab.
import { openMainWindow, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'cookie-row',
  async setup(ctx) {
    await openMainWindow(ctx, { send: true, response: 'cookies' });
    (await shown('[data-testid="cookies-open"]'))?.click();
    await shown('[data-testid="cookie-row"]');
    const theme = [...document.querySelectorAll<HTMLElement>('[data-testid="cookie-row"]')].find((r) => r.textContent?.includes('theme'));
    theme?.click();
  },
} satisfies FixtureScreenModule;
