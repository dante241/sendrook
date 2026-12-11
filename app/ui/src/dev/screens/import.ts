// The main window (as `main` shows it) under the Import sheet at its Review step, opened the way the
// artboard says: the four files dropped from Finder on the window, previewed as one batch (six sources,
// their items, counts, secrets and warnings).
import { setDropBackend, type DropEvent } from '../../lib/import/drop';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import main from './main';

export default {
  root: 'import-step-review',
  async setup(ctx) {
    let drop = null as ((e: DropEvent) => void) | null;
    setDropBackend(async (handler) => {
      drop = handler;
      return () => {};
    });
    await main.setup(ctx);
    const paths = ctx.data.importPreview.dropped;
    drop?.({ type: 'enter', paths });
    drop?.({ type: 'drop', paths });
    await shown('[data-testid="import-row"]');
  },
} satisfies FixtureScreenModule;
