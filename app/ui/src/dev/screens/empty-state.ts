// The main window with `Post JSON` open on its body and nothing sent yet: the response pane shows its
// empty state with the send shortcut, and the URL field has focus as the mockup draws it.
import { focusUrl, openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'resp-empty',
  async setup(ctx) {
    await openMainWindow(ctx);
    focusUrl();
  },
} satisfies FixtureScreenModule;
