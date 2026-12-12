// The WorkspaceTrust artboard: the main window on `Post JSON`'s Scripts tab with its response, sent again
// in the cloned `payments-api` workspace whose scripts are not trusted yet. The engine refuses that send
// with `workspace.trust_required` and the trust Alert asks about its 14 scripts.
import { fixtureIpc } from '../fixture-data';
import { foldResponseHeaders, openMainWindow, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'trust-alert',
  async setup(ctx) {
    const { name, trust } = ctx.data.untrusted;
    const { census } = trust;
    const answer = fixtureIpc(ctx.data).request_send;
    let sends = 0;
    ctx.mockIpc({
      // The first send answers as everywhere else; the next one needs trust first.
      request_send: (a) => {
        if (sends++ === 0) return answer(a);
        throw {
          code: 'workspace.trust_required',
          message: 'trust this workspace to run its scripts',
          detail: {
            name,
            origin: trust.origin,
            total: String(census.total),
            collection: String(census.collection),
            folders: String(census.folders),
            requests: String(census.requests),
          },
        };
      },
    });
    await openMainWindow(ctx, { tab: 'scripts', send: true });
    await foldResponseHeaders();
    (await shown('[data-testid="send-button"]'))?.click();
  },
} satisfies FixtureScreenModule;
