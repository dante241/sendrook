// The Save Load Test sheet over the load test window of the mockup: opened from the sidebar's save
// button with `Checkout spike` chosen, so its name is proposed.
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import { loadTestWindow } from './loadtest';

export default {
  root: 'loadtest-save-sheet',
  async setup(ctx) {
    await loadTestWindow(ctx);
    (await shown('[data-testid="loadtest-sidebar-tests"] .sec button'))?.click();
  },
} satisfies FixtureScreenModule;
