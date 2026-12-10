// The main window (as `main` shows it) under the Import sheet at its Review step: the `Team API`
// Postman collection pasted in, its counts, where it will go, its secrets and examples, and the
// warnings the preview found with their location.
import { availability, executeCommand } from '../../lib/commands';
import { shown, typeInto } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import main from './main';

export default {
  root: 'import-step-review',
  async setup(ctx) {
    await main.setup(ctx);
    if (!availability('import-open').enabled) return;
    await executeCommand('import-open');
    const text = await shown('[data-testid="import-text"]');
    if (!text) return;
    typeInto(text, JSON.stringify({ info: { name: ctx.data.importPreview.name } }));
    (await shown('[data-testid="import-preview-text"]'))?.click();
  },
} satisfies FixtureScreenModule;
