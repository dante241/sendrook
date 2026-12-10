// The main window with `Post JSON` open on its JSON body and sent: the response pane shows the 200
// echo with its `headers` object folded.
import { openMainWindow, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

const FOLDS = '[data-testid="response-body"] button.fold[aria-expanded="true"]';

export default {
  root: 'window',
  async setup(ctx) {
    await openMainWindow(ctx, { send: true });
    await shown(FOLDS);
    const headers = [...document.querySelectorAll<HTMLElement>(FOLDS)].find((b) => b.parentElement?.textContent?.includes('"headers"'));
    headers?.click();
  },
} satisfies FixtureScreenModule;
