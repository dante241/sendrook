// The main window with `Post JSON` open on its body and nothing sent yet: the response pane shows its
// empty state with the send shortcut.
import { openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'resp-empty',
  async setup(ctx) {
    await openMainWindow(ctx);
  },
} satisfies FixtureScreenModule;
