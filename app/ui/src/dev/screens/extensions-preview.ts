// The theme preview sheet over the Extensions window: Install from File… chose a newer file of the
// installed theme Frost, so the sheet offers Replace and lists the two warnings the engine found.
import ExtensionsWindow from '../../ExtensionsWindow.svelte';
import { installFromFile } from '../../lib/stores/extensions';
import { extensionsPreviewHandlers, PREVIEW_THEME_FILE } from '../fixture-data';
import type { FixtureScreenModule } from '../fixture';
import { shown } from '../main-window';

export default {
  root: 'ext-preview-sheet',
  async setup(ctx) {
    ctx.mockIpc(extensionsPreviewHandlers());
    ctx.mount(ExtensionsWindow, {});
    // The window forgets any preview while it mounts, so the file is chosen once it is on display.
    await shown('[data-testid="ext-gallery"]');
    await installFromFile(PREVIEW_THEME_FILE);
  },
} satisfies FixtureScreenModule;
