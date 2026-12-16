// The main window on the Auth tab of `Post JSON` whose auth is the `cognito` type of the plugin
// `cognito-auth`, which is not installed: the Type menu names it "(not installed)", its one field
// `client_id` stays editable and a banner offers to open the Extensions window.
import { openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'auth-plugin-banner',
  async setup(ctx) {
    const post = ctx.data.requests[ctx.data.ids.postJson];
    post.auth = { type: 'plugin', plugin: 'cognito-auth', auth_type: 'cognito', fields: { client_id: 'abc' } };
    await openMainWindow(ctx, { tab: 'auth' });
  },
} satisfies FixtureScreenModule;
