// The Extensions window as in the Extensions artboard (`?item=plugin:cognito-auth`): the plugins Cognito Auth
// (new, selected), Faker Functions and Thunder Importer (off), the themes Sendrook Default (in use) and Nord,
// the `Shop` workspace's templates Paginated GET and Tenant headers; on the right the Cognito Auth detail
// (permission request, Provides / Limits / Source) above the Themes gallery.
import ExtensionsWindow from '../../ExtensionsWindow.svelte';
import { pluginItem } from '../../lib/stores/plugins';
import { extensionsHandlers } from '../fixture-data';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'ext-plugin-permissions',
  async setup(ctx) {
    ctx.mockIpc(extensionsHandlers());
    const url = new URL(window.location.href);
    url.searchParams.set('item', pluginItem('cognito-auth'));
    window.history.replaceState(window.history.state, '', url);
    ctx.mount(ExtensionsWindow, {});
  },
} satisfies FixtureScreenModule;
