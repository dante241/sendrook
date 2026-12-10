// The sidebar filtered by `user`: only matching requests and their collections, the matched part of
// each name marked, and the number of matching requests in the field; `Post JSON` stays open on
// its Params.
import { openMainWindow, shown, typeInto } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'sidebar-tree',
  async setup(ctx) {
    await openMainWindow(ctx, { tab: 'params', send: true });
    typeInto(await shown('[data-testid="sidebar-filter"]'), 'user');
  },
} satisfies FixtureScreenModule;
