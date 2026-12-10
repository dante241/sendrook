// The New Workspace sheet over the main window, filled in: a name, the chosen folder (~/Projects) and
// the Demo requests template.
import { executeCommand } from '../../lib/commands';
import { openMainWindow, shown, typeInto } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'new-workspace-sheet',
  async setup(ctx) {
    ctx.mockIpc({ 'plugin:dialog|open': () => '/Users/demo/Projects' });
    await openMainWindow(ctx, { send: true });
    await executeCommand('new-workspace');
    typeInto(await shown('[data-testid="nw-name"]'), 'orders-api');
    (await shown('[data-testid="nw-choose"]'))?.click();
  },
} satisfies FixtureScreenModule;
