// The main window switched to the Environments view: Globals and the environments with their colour
// dots and the active mark on the side, Production (red) chosen with its variables, its secret
// hidden, the colour pop-up and Use This Environment above them.
import App from '../../App.svelte';
import type { FixtureScreenModule } from '../fixture';

const sleep = () => new Promise((r) => setTimeout(r, 50));
const byTestId = (id: string) => Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));

export default {
  root: 'environments-view',
  async setup(ctx) {
    ctx.mount(App, {});
    for (let i = 0; i < 60; i++) {
      const view = byTestId('sidebar-view-environments')[0];
      if (view) {
        view.click();
        break;
      }
      await sleep();
    }
    for (let i = 0; i < 60; i++) {
      const prod = byTestId('env-list-item').find((e) => e.textContent?.includes('Production'));
      if (prod) {
        prod.click();
        return;
      }
      await sleep();
    }
  },
} satisfies FixtureScreenModule;
