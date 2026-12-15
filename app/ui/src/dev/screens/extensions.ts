// The Extensions window as in the Extensions artboard: the themes Sendrook Default (in use, selected) and
// Nord, the `Shop` workspace's templates Paginated GET and Tenant headers, and the Themes gallery of the
// selected theme. The artboard's Plugins section and plugin detail are not part of this window.
import ExtensionsWindow from '../../ExtensionsWindow.svelte';
import { extensionsHandlers } from '../fixture-data';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'ext-gallery',
  async setup(ctx) {
    ctx.mockIpc(extensionsHandlers());
    ctx.mount(ExtensionsWindow, {});
  },
} satisfies FixtureScreenModule;
