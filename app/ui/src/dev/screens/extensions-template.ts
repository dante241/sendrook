// The Extensions window opened on the request template Paginated GET of the `Shop` workspace
// (`?item=template:<path>`): its toolbar with Rename… and Delete, and the read-only method and URL.
import ExtensionsWindow from '../../ExtensionsWindow.svelte';
import { templateItem } from '../../lib/stores/extensions';
import { extensionsHandlers } from '../fixture-data';
import type { FixtureScreenModule } from '../fixture';

export const TEMPLATE_PATH = 'templates/paginated-get.req.yaml';

export default {
  root: 'ext-template-preview',
  async setup(ctx) {
    ctx.mockIpc(extensionsHandlers());
    const url = new URL(window.location.href);
    url.searchParams.set('item', templateItem(TEMPLATE_PATH));
    window.history.replaceState(window.history.state, '', url);
    ctx.mount(ExtensionsWindow, {});
  },
} satisfies FixtureScreenModule;
