// The Extensions window with no plugin installed: an empty plugin catalog, the themes Sendrook Default
// (in use, selected) and Nord, the `Shop` templates and the Themes gallery.
import ExtensionsWindow from '../../ExtensionsWindow.svelte';
import { extensionsHandlers, pluginCatalog } from '../fixture-data';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'ext-gallery',
  async setup(ctx) {
    ctx.mockIpc({ ...extensionsHandlers(), plugin_list: () => pluginCatalog([]) });
    ctx.mount(ExtensionsWindow, {});
  },
} satisfies FixtureScreenModule;
