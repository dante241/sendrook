// The main window in the dark theme whatever `theme` asks for: `Post JSON` on its Auth tab
// (OAuth 2.0), Production as the active environment, sent, with the response on its Sent tab and
// the URL field focused.
import { openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

/** 52 minutes after the screen opens, so the token reads as valid whenever it is shown. */
const soon = () => new Date(Date.now() + 52 * 60 * 1000).toISOString();

export default {
  root: 'window',
  async setup(ctx) {
    document.documentElement.dataset.theme = 'dark';
    ctx.data.settings = { ...ctx.data.settings, theme: 'Dark' };
    ctx.data.environments = { ...ctx.data.environments, active: ctx.data.ids.prod };
    ctx.mockIpc({
      auth_oauth2_token_get: () => ({ token_type: 'Bearer', scope: 'openid profile orders:read', expires_at: soon(), has_refresh: true }),
    });
    await openMainWindow(ctx, { tab: 'auth', send: true, response: 'sent' });
    // The mockup shows the URL field focused.
    document.querySelector<HTMLInputElement>('[data-testid="url-input"]')?.focus();
  },
} satisfies FixtureScreenModule;
