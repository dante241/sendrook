// The Headers section of `Post JSON` as one table: the header inherited from the Demo collection, the
// request's own headers (one holding a plain-text API key, its leak quick fix open, one chaining
// another response), the automatic headers unfolded and header name suggestions under the key being
// typed in the add row. The response body is searched for `roles` and the status bar reports a
// pasted curl command.
import { API_KEY, fixtureIpc } from '../fixture-data';
import { openMainWindow, shown, typeInto } from '../main-window';
import { notify } from '../../lib/stores/notify';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'kv-table',
  async setup(ctx) {
    const request = ctx.data.requests[ctx.data.activeTab];
    const leak = (request.headers ?? []).findIndex((h) => h.value === API_KEY);
    const base = fixtureIpc(ctx.data);
    ctx.mockIpc({
      vars_context: (a) => ({
        ...(base.vars_context!(a) as object),
        issues: [
          {
            field: { type: 'header', index: leak, part: 'value' },
            start: 0,
            end: API_KEY.length,
            diagnostic: { code: 'secret.plaintext', args: { kind: 'api_key', field: 'header' }, message: 'secret.plaintext' },
          },
        ],
      }),
    });
    await openMainWindow(ctx, { tab: 'headers', send: true });

    // ⌘F (Ctrl+F off macOS) opens the search over the response body.
    const mac = /Mac/i.test(navigator.platform);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'f', code: 'KeyF', metaKey: mac, ctrlKey: !mac, bubbles: true }));
    typeInto(await shown('[data-testid="resp-search"]'), 'roles');

    (await shown('[data-testid="auto-headers-toggle"][aria-expanded="false"]'))?.click();
    (await shown('[data-testid="template-overlay"] [data-template-state="leak"]'))?.click();
    const add = await shown<HTMLInputElement>('[data-testid="kv-table"] tr[data-row]:not([data-testid]) input[data-field="key"]');
    typeInto(add, 'Acc');
    notify.status('notify-curl-imported', {}, { undo: async () => {} });
  },
} satisfies FixtureScreenModule;
