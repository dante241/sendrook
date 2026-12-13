// The New Monitor sheet over the load test window of the mockup: opened from New Monitor… with the
// window's target (`Team API › Orders`) and environment (Staging), named `Orders smoke`.
import { shown, typeInto } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import { loadTestWindow } from './loadtest';

export default {
  root: 'monitor-sheet',
  async setup(ctx) {
    await loadTestWindow(ctx);
    (await shown('[data-testid="monitor-new"]'))?.click();
    typeInto(await shown('[data-testid="monitor-sheet"] input'), 'Orders smoke');
  },
} satisfies FixtureScreenModule;
