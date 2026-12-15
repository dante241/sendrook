// The Move to Trash sheet of the API Design window, asked from the context menu of a spec whose file
// name runs longer than the sheet is wide.
import { setMenuBackend } from '../../lib/native-menu';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import { apiDesignWindow, USERS_FILE } from './apidesign';
import { LONG_FILE } from './apidesign-name';

export default {
  root: 'spec-delete-sheet',
  async setup(ctx) {
    // The native menu of the row picks Move to Trash at once.
    setMenuBackend(async (items) => {
      for (const item of items) if ('action' in item && item.id === 'spec-delete') void item.action();
    });
    await apiDesignWindow(ctx, [USERS_FILE, LONG_FILE]);
    const row = await shown(`[data-testid="spec-row"][data-path="${LONG_FILE.entry.path}"]`);
    row?.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    await shown('[data-testid="spec-delete-ok"]');
  },
} satisfies FixtureScreenModule;
