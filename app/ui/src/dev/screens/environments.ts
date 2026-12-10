// The main window switched to the Environments view: Globals and the environments with their colour
// dots and the active mark on the side, Development (green, active) chosen with its variables (a
// secret one hidden, one asked when sending, one turned off) and Use This Environment above them.
import App from '../../App.svelte';
import { foldAuth, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'environments-view',
  async setup(ctx) {
    ctx.mount(App, {});
    await foldAuth(ctx);
    (await shown('[data-testid="sidebar-view-environments"]'))?.click();
    await shown('[data-testid="env-list-item"]');
    const dev = [...document.querySelectorAll<HTMLElement>('[data-testid="env-list-item"]')].find((e) => e.textContent?.includes('Development'));
    dev?.click();
  },
} satisfies FixtureScreenModule;
