// The main window with the workspace menu open from the sidebar head: the recent workspaces (the open
// one checked), New Workspace…, Open Folder…, Show in Finder and Workspace Settings….
import App from '../../App.svelte';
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

export default {
  root: 'ws-menu',
  async setup(ctx) {
    ctx.mount(App, {});
    // The tree shows once the workspace has opened; the button names it from then on.
    await shown('[data-testid="tree-row"]');
    (await shown('[data-testid="ws-button"]'))?.click();
  },
} satisfies FixtureScreenModule;
