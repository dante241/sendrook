// The main window asking which version to keep: the open request has unsaved edits and the file
// behind it just changed on disk.
import App from '../../App.svelte';
import { tabs } from '../../lib/stores/tabs';
import { emitEvent } from '../../test/ipc-mock';
import type { FixtureScreenModule } from '../fixture';

/** Waits until the tab of request `id` is on screen (gives up after a few seconds). */
async function tabShown(id: string): Promise<void> {
  for (let i = 0; i < 60; i++) {
    if (document.querySelector(`[data-testid="tab"][data-request-id="${id}"]`)) return;
    await new Promise((r) => setTimeout(r, 50));
  }
}

export default {
  root: 'conflict-alert',
  async setup(ctx) {
    const id = ctx.data.activeTab;
    ctx.mockIpc({ workspace_dirty: () => [id] });
    ctx.mount(App, {});
    await tabShown(id);
    tabs.markDirty(id);
    await emitEvent('workspace://changed', {
      tree: ctx.data.tree,
      changed: [id],
      removed: [],
      conflicts: [[id, 'ChangedOnDisk']],
      active_env: null,
      vars_revision: 0,
    });
  },
} satisfies FixtureScreenModule;
