// The main window under the keyboard shortcut sheet: the filter, the shortcuts grouped in two columns
// and the Customize in Settings… link.
import { executeCommand } from '../../lib/commands';
import { openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'cheatsheet-filter',
  async setup(ctx) {
    await openMainWindow(ctx, { send: true });
    await executeCommand('cheatsheet');
  },
} satisfies FixtureScreenModule;
