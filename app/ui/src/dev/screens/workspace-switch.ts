// The main window (as `main` shows it) with the workspace menu open from the sidebar head: the recent workspaces (the open
// one checked) whose folders still exist, New Workspace…, Open Folder…, Show in Finder and Workspace
// Settings….
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import main from './main';

export default {
  root: 'ws-menu',
  async setup(ctx) {
    // The engine leaves out folders that are gone; the mock answers from the settings object itself.
    ctx.data.settings.recent_workspaces = ctx.data.recent.filter((path) => !path.startsWith('/Volumes/'));
    await main.setup(ctx);
    (await shown('[data-testid="ws-button"]'))?.click();
  },
} satisfies FixtureScreenModule;
