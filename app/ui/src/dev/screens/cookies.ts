// The main window with the Cookies sheet over it: the workspace jar in one table, the second row
// selected and edited in the card below, + / − under the table, Import JSON… / Export… and Clear All in
// the foot; the response behind shows its Cookies tab. The mockup lists the jar unsorted with `theme`
// second; the app sorts it by domain (AC-16.b), so the row selected is the one in that place.
import { openMainWindow, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'cookie-row',
  async setup(ctx) {
    await openMainWindow(ctx, { send: true, response: 'cookies' });
    (await shown('[data-testid="cookies-open"]'))?.click();
    await shown('[data-testid="cookies-dialog"] [data-testid="cookie-row"]');
    document.querySelectorAll<HTMLElement>('[data-testid="cookies-dialog"] [data-testid="cookie-row"]')[1]?.click();
    // A click on a row moves the focus off the search field, without a ring.
    (document.activeElement as HTMLElement | null)?.blur();
  },
} satisfies FixtureScreenModule;
