// The main window on the Auth tab of the open request: OAuth 2.0 with the authorization code grant,
// its fields with `{{…}}` references, and a valid access token in the token card.
import type { Request_Serialize } from '../../lib/bindings';
import App from '../../App.svelte';
import { rememberTab } from '../../lib/components/editor/request-tabs';
import type { FixtureScreenModule } from '../fixture';

/** An hour after the screen opens, so the token reads as valid whenever it is shown. */
const inAnHour = () => new Date(Date.now() + 60 * 60 * 1000).toISOString();

export default {
  root: 'auth-editor',
  async setup(ctx) {
    const id = ctx.data.activeTab;
    const request = ctx.data.requests[id];
    ctx.data.requests[id] = {
      ...request,
      auth: {
        type: 'oauth2',
        grant: 'authorization_code',
        auth_url: '{{authHost}}/oauth/authorize',
        token_url: '{{authHost}}/oauth/token',
        client_id: 'sendrook-desktop',
        client_secret: '{{clientSecret}}',
        scope: 'openid profile orders:read',
        pkce: true,
        client_auth: 'basic',
        add_to: 'header',
        auto_refresh: true,
      },
    } as Request_Serialize;
    ctx.mockIpc({
      auth_oauth2_token_get: () => ({ token_type: 'Bearer', scope: 'openid profile orders:read', expires_at: inAnHour(), has_refresh: true }),
    });
    rememberTab(id, 'auth');
    ctx.mount(App, {});
  },
} satisfies FixtureScreenModule;
