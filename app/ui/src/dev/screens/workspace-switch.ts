// The main window (as `main` shows it) with the workspace popover open from the sidebar head: the search
// field, the recent workspaces by the names their `sendrook.yaml` gives them (the open one marked, the gone
// folder listed but disabled), New Workspace…, Open Folder…, Show in Finder and Manage Workspaces….
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import main from './main';

/** Names the recent workspaces give themselves in their `sendrook.yaml`. */
const NAMES: Record<string, string> = {
  '/Users/demo/Projects/cv/api': 'CV',
  '/Users/demo/Work/billing': 'Billing',
};

export default {
  root: 'ws-menu',
  async setup(ctx) {
    ctx.mockIpc({
      workspaces_list: () =>
        ctx.data.recent.map((path) => ({ path, name: NAMES[path] ?? path.split('/').at(-1) ?? path, missing: path.startsWith('/Volumes/'), open: false })),
    });
    await main.setup(ctx);
    (await shown('[data-testid="ws-button"]'))?.click();
  },
} satisfies FixtureScreenModule;
