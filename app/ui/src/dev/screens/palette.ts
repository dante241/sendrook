// The main window under the command palette searching `dang nhap` without its accents: the two Auth
// requests named in Vietnamese (method, name, path, collection), the first row highlighted.
import { executeCommand } from '../../lib/commands';
import { openMainWindow, shown, typeInto } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'palette-input',
  async setup(ctx) {
    await openMainWindow(ctx, { send: true });
    await executeCommand('palette');
    typeInto(await shown('[data-testid="palette-input"]'), 'dang nhap');
  },
} satisfies FixtureScreenModule;
