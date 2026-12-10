// The New Workspace sheet over the main window (as `main` shows it), filled in: a name, the folder it
// is created inside (~/Projects), the Demo requests template, Git and .gitignore on, and the files it
// will create.
import { executeCommand } from '../../lib/commands';
import { shown, typeInto } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import main from './main';

export default {
  root: 'new-workspace-sheet',
  async setup(ctx) {
    ctx.mockIpc({ 'plugin:dialog|open': () => '/Users/demo/Projects' });
    await main.setup(ctx);
    await executeCommand('new-workspace');
    typeInto(await shown('[data-testid="nw-name"]'), 'orders-api');
    (await shown('[data-testid="nw-choose"]'))?.click();
    await shown('[data-testid="nw-tree"]');
    (document.activeElement as HTMLElement | null)?.blur();
  },
} satisfies FixtureScreenModule;
