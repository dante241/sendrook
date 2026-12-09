// The sidebar mid-operation: two requests picked with ⌘-click besides the open one (a selection
// block), the status message of a delete with its Undo, and the open request with a multipart body
// while the response shows its Cookies tab.
import type { Request_Serialize } from '../../lib/bindings';
import App from '../../App.svelte';
import { rememberTab } from '../../lib/components/editor/request-tabs';
import { notify } from '../../lib/stores/notify';
import type { FixtureScreenModule } from '../fixture';

/** The element matching `selector` once the app has rendered it (null after a few seconds). */
async function shown(selector: string): Promise<HTMLElement | null> {
  for (let i = 0; i < 60; i++) {
    const el = document.querySelector<HTMLElement>(selector);
    if (el) return el;
    await new Promise((r) => setTimeout(r, 50));
  }
  return null;
}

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
          { name: 'name', value: { type: 'text', value: 'Lan Nguyen' } },
          { name: 'avatar', value: { type: 'file', path: '~/Pictures/avatar.png', content_type: 'image/png' } },
        ],
      },
    } as Request_Serialize;
    rememberTab(id, 'body');
    ctx.mount(App, {});

    await addToSelection(ctx.data.ids.create);
    await addToSelection(ctx.data.ids.user);
    (await shown('[data-testid="resp-tab-cookies"]'))?.click();
    // The app clears notifications while it boots: show the delete's message once it is up.
    notify.status('notify-moved-to-trash', { count: 1 }, { undo: async () => {} });
  },
} satisfies FixtureScreenModule;
