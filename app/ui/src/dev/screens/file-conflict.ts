// The main window asking which version to keep: `Post JSON` has unsaved edits and its file just
// changed on disk.
import { emitEvent } from '../../test/ipc-mock';
import { openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'conflict-alert',
  async setup(ctx) {
    const id = ctx.data.activeTab;
    await openMainWindow(ctx, { send: true });
    await emitEvent('workspace://changed', {
      tree: ctx.data.tree,
      changed: [id],
      removed: [],
      conflicts: [[id, 'ChangedOnDisk']],
      active_env: ctx.data.environments.active,
      vars_revision: ctx.data.environments.revision,
    });
  },
} satisfies FixtureScreenModule;
