// The main window with the Assistant open while it is off (no provider chosen): the set-up prompt in the
// panel and no composer.
import { assistantOpen } from '../../lib/stores/assistant';
import { openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'assistant-off',
  async setup(ctx) {
    await openMainWindow(ctx, { send: true });
    assistantOpen.set(true);
  },
} satisfies FixtureScreenModule;
