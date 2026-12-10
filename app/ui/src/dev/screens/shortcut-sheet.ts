// The main window (as `main` shows it) under the keyboard shortcut sheet: the filter, the shortcuts
// grouped in two columns and the Customize in Settings… link.
import { executeCommand } from '../../lib/commands';
import type { FixtureScreenModule } from '../fixture';
import main from './main';

export default {
  root: 'cheatsheet-filter',
  async setup(ctx) {
    await main.setup(ctx);
    await executeCommand('cheatsheet');
  },
} satisfies FixtureScreenModule;
