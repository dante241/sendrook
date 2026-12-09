// The main window with the console opened under the panes through the status bar toggle, listing the
// session's completed and failed requests.
import App from '../../App.svelte';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'console-panel',
  async setup(ctx) {
    ctx.mount(App, {});
    for (let i = 0; i < 60; i++) {
      const toggle = document.querySelector<HTMLElement>('[data-testid="console-toggle"]');
      if (toggle) {
        toggle.click();
        return;
      }
      await new Promise((r) => setTimeout(r, 50));
    }
  },
} satisfies FixtureScreenModule;
