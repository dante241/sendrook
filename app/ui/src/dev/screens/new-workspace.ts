// The New Workspace sheet over the main window, filled in: a name, the chosen folder and the Demo
// requests template.
import App from '../../App.svelte';
import { executeCommand } from '../../lib/commands';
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
  root: 'new-workspace-sheet',
  async setup(ctx) {
    ctx.mockIpc({ 'plugin:dialog|open': () => '/Users/demo/Projects/orders-api' });
    ctx.mount(App, {});
    await shown('[data-testid="tree-row"]');
    await executeCommand('new-workspace');
    const name = await shown('[data-testid="nw-name"]');
    if (name instanceof HTMLInputElement) {
      name.value = 'orders-api';
      name.dispatchEvent(new Event('input', { bubbles: true }));
    }
    (await shown('[data-testid="nw-choose"]'))?.click();
  },
} satisfies FixtureScreenModule;
