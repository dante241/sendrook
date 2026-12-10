// The main window with the workspace menu open from the sidebar head: the recent workspaces (the open
// one checked) whose folders still exist, New Workspace…, Open Folder…, Show in Finder and Workspace
// Settings….
import { openMainWindow, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'ws-menu',
  async setup(ctx) {
    const recent = ctx.data.recent.filter((path) => !path.startsWith('/Volumes/'));
    ctx.data.settings = { ...ctx.data.settings, recent_workspaces: recent };
    ctx.mockIpc({});
    await openMainWindow(ctx, { send: true });
    (await shown('[data-testid="ws-button"]'))?.click();
  },
} satisfies FixtureScreenModule;
