// The main window (as `main` shows it) under the command palette searching `dang nhap` without its
// accents: the two Auth requests named in Vietnamese (method, name, path, collection), the first row
// highlighted.
import { executeCommand } from '../../lib/commands';
import { shown, typeInto } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import main from './main';

export default {
  root: 'palette-input',
  async setup(ctx) {
    await main.setup(ctx);
    await executeCommand('palette');
    typeInto(await shown('[data-testid="palette-input"]'), 'dang nhap');
  },
} satisfies FixtureScreenModule;
