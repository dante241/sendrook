// The Headers section of the open request as one table: the request's own headers (one holding a
// plain-text API key, its leak quick fix open), a header inherited from the `Users` collection, the
// automatic headers unfolded, and header name suggestions under the key being typed in the add row.
import App from '../../App.svelte';
import { rememberTab } from '../../lib/components/editor/request-tabs';
import { fixtureIpc } from '../fixture-data';
import type { FixtureScreenModule } from '../fixture';

const API_KEY = 'sk_live_51Hx9qTzR8vK2mWp';

/** The element matching `selector` once the app has rendered it (null after a few seconds). */
async function shown(selector: string): Promise<HTMLElement | null> {
  for (let i = 0; i < 60; i++) {
    const el = document.querySelector<HTMLElement>(selector);
    if (el) return el;
    await new Promise((r) => setTimeout(r, 50));
  }
  return null;
}

export default {
  root: 'kv-table',
  async setup(ctx) {
    const id = ctx.data.activeTab;
    const request = ctx.data.requests[id];
    request.headers = [...(request.headers ?? []), { key: 'X-Api-Key', value: API_KEY, enabled: true }];
    const leak = request.headers.length - 1;
    const base = fixtureIpc(ctx.data);
    ctx.mockIpc({
      request_inherited_headers: () => [
        { name: 'X-Tenant', value: 'storefront', origin: { kind: 'collection', id: ctx.data.ids.users, name: 'Users' }, state: 'active' },
      ],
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
    rememberTab(id, 'headers');
    ctx.mount(App, {});

    (await shown('[data-testid="auto-headers-toggle"][aria-expanded="false"]'))?.click();
    (await shown('[data-testid="template-overlay"] [data-template-state="leak"]'))?.click();
    const add = await shown('[data-testid="kv-table"] tr[data-row]:not([data-testid]) input[data-field="key"]');
    if (add instanceof HTMLInputElement) {
      add.value = 'Acc';
      add.dispatchEvent(new Event('input', { bubbles: true }));
    }
  },
} satisfies FixtureScreenModule;
