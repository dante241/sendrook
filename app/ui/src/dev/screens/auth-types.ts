// The main window on the Auth tab of `Post JSON`: its own OAuth 2.0 with the authorization code
// grant and `{{…}}` references, a valid access token in the token card, and the sent response on
// its Timeline. The plugin Cognito Auth is enabled, so the Type menu also offers its Amazon Cognito type.
import { cognitoEnabledPlugins } from '../fixture-data';
import { focusUrl, openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

/** 52 minutes after the screen opens, so the token reads as valid whenever it is shown. */
const soon = () => new Date(Date.now() + 52 * 60 * 1000).toISOString();

export default {
  root: 'auth-editor',
  async setup(ctx) {
    ctx.mockIpc({
      auth_oauth2_token_get: () => ({ token_type: 'Bearer', scope: 'openid profile orders:read', expires_at: soon(), has_refresh: true }),
      plugin_list: cognitoEnabledPlugins,
    });
    // The AuthTypes artboard shows the URL as `{{baseUrl}}/post`, with no query, in the focused field.
    const post = ctx.data.requests[ctx.data.ids.postJson];
    post.params = post.params?.map((p) => ({ ...p, enabled: false }));
    await openMainWindow(ctx, { tab: 'auth', send: true, response: 'timeline' });
    focusUrl();
  },
} satisfies FixtureScreenModule;
