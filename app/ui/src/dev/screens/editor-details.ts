// The Headers section of `Post JSON` as one table: the header inherited from the Demo collection, the
// request's own headers (one holding a plain-text API key, warned about under the table, one chaining
// another response), the automatic headers folded and header name suggestions under the key being
// typed in the add row. The response body is searched for `roles` and the status bar reports a
// pasted cURL command with its Undo.
import { API_KEY, fixtureIpc } from '../fixture-data';
import { foldResponseHeaders, openMainWindow, shown, typeInto } from '../main-window';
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
    await foldResponseHeaders();

    // ⌘F (Ctrl+F off macOS) opens the search over the response body.
    const mac = /Mac/i.test(navigator.platform);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'f', code: 'KeyF', metaKey: mac, ctrlKey: !mac, bubbles: true }));
    typeInto(await shown('[data-testid="resp-search"]'), 'roles');

    const add = await shown<HTMLInputElement>('[data-testid="kv-table"] tr[data-row]:not([data-testid]) input[data-field="key"]');
    add?.focus();
    typeInto(add, 'Acc');
    notify.status('notify-curl-imported', { method: 'POST', headers: 3, body: 'json' }, { undo: async () => {}, icon: 'check', tone: 'ok' });
  },
} satisfies FixtureScreenModule;
