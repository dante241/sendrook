// The main window under the command palette searching `user`: the matching requests (method,
// name, path, folder) and commands with their keys, the first row highlighted.
import App from '../../App.svelte';
import { executeCommand } from '../../lib/commands';
import type { FixtureScreenModule } from '../fixture';

/** The element matching `selector` once the app has rendered it (null after a few seconds). */
async function shown<T extends HTMLElement>(selector: string): Promise<T | null> {
  for (let i = 0; i < 60; i++) {
    const el = document.querySelector<T>(selector);
    if (el) return el;
    await new Promise((r) => setTimeout(r, 50));
  }
  return null;
}

export default {
  root: 'palette-input',
  async setup(ctx) {
    ctx.mount(App, {});
    // The palette lists the workspace's requests once the tree has loaded.
    await shown('[data-testid="tree-row"]');
    await executeCommand('palette');
    const input = await shown<HTMLInputElement>('[data-testid="palette-input"]');
    if (!input) return;
    input.value = 'user';
    input.dispatchEvent(new Event('input', { bubbles: true }));
  },
} satisfies FixtureScreenModule;
