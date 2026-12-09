// The sidebar filtered by `user`: only matching requests and their folders, the matched part of each
// name marked, and the number of matching requests in the field.
import App from '../../App.svelte';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'sidebar-tree',
  async setup(ctx) {
    ctx.mount(App, {});
    for (let i = 0; i < 60; i++) {
      const input = document.querySelector<HTMLInputElement>('[data-testid="sidebar-filter"]');
      if (input && document.querySelector('[data-testid="tree-row"]')) {
        input.value = 'user';
        input.dispatchEvent(new Event('input', { bubbles: true }));
        return;
      }
      await new Promise((r) => setTimeout(r, 50));
    }
  },
} satisfies FixtureScreenModule;
