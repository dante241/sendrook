// The sidebar mid-operation: Create user, Update user and Rename user picked with ⌘-click besides
// the open request (a selection block), the status message of a delete with its Undo, and the open
// request with a multipart body while the response shows its Cookies tab.
import type { Request_Serialize } from '../../lib/bindings';
import { notify } from '../../lib/stores/notify';
import { openMainWindow, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

/** ⌘-click (Ctrl-click off macOS) on the sidebar row of `id`. */
async function addToSelection(id: string) {
  const row = await shown(`[data-testid="tree-row"][data-id="${id}"]`);
  const mac = /Mac/i.test(navigator.platform);
  row?.dispatchEvent(new MouseEvent('click', { bubbles: true, metaKey: mac, ctrlKey: !mac }));
}

export default {
  root: 'sidebar-tree',
  async setup(ctx) {
    const id = ctx.data.activeTab;
    ctx.data.requests[id] = {
      ...ctx.data.requests[id],
      body: {
        type: 'multipart',
        parts: [
          { name: 'name', value: { type: 'text', value: 'Sendrook' } },
          { name: 'avatar', value: { type: 'file', path: 'fixtures/avatar.png', content_type: 'image/png' } },
        ],
      },
    } as Request_Serialize;
    await openMainWindow(ctx, { send: true, response: 'cookies' });

    const { ids } = ctx.data;
    for (const pick of [ids.create, ids.update, ids.rename]) await addToSelection(pick);
    // The app clears notifications while it boots: show the delete's message once it is up.
    notify.status('notify-moved-to-trash', { count: 2 }, { undo: async () => {} });
  },
} satisfies FixtureScreenModule;
