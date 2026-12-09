// The main window under the keyboard shortcut sheet: the filter, the shortcuts grouped in two columns
// and the Customize in Settings… link.
import App from '../../App.svelte';
import { executeCommand } from '../../lib/commands';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'cheatsheet-filter',
  async setup(ctx) {
    ctx.mount(App, {});
    for (let i = 0; i < 60 && !document.querySelector('[data-testid="window"]'); i++) await new Promise((r) => setTimeout(r, 50));
    await executeCommand('cheatsheet');
  },
} satisfies FixtureScreenModule;
