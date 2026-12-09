// The main window with the Cookies sheet over it: the workspace jar in one table, the first cookie
// selected and edited in the card below, + / − under the table and Clear All in the foot.
import App from '../../App.svelte';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'cookie-row',
  async setup(ctx) {
    ctx.mount(App, {});
    for (let i = 0; i < 60; i++) {
      const open = document.querySelector<HTMLElement>('[data-testid="cookies-open"]');
      if (open) {
        open.click();
        return;
      }
      await new Promise((r) => setTimeout(r, 50));
    }
  },
} satisfies FixtureScreenModule;
