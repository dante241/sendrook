// The Import sheet at its Review step: the `Team API` Postman collection pasted in, its counts, the
// warnings the preview found and where it will go.
import { availability, executeCommand } from '../../lib/commands';
import { openMainWindow, shown, typeInto } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'import-step-review',
  async setup(ctx) {
    await openMainWindow(ctx, { send: true });
    if (!availability('import-open').enabled) return;
    await executeCommand('import-open');
    const text = await shown('[data-testid="import-text"]');
    if (!text) return;
    typeInto(text, JSON.stringify({ info: { name: ctx.data.importPreview.name } }));
    (await shown('[data-testid="import-preview-text"]'))?.click();
  },
} satisfies FixtureScreenModule;
