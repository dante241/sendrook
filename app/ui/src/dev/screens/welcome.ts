// The main window with no workspace open: Welcome with New Workspace…, Open Folder…, Import…, the
// "show at start" choice and the recent workspaces whose folders still exist, by the names their
// `sendrook.yaml` gives them. Nothing is reopened at start.
import App from '../../App.svelte';
import type { FixtureScreenModule } from '../fixture';

/** Names the recent workspaces give themselves in their `sendrook.yaml`. */
const NAMES: Record<string, string> = {
  '/Users/demo/Projects/cv/api': 'CV',
  '/Users/demo/Work/billing': 'Billing',
};

export default {
  root: 'welcome',
  async setup(ctx) {
    ctx.data.settings = { ...ctx.data.settings, recent_workspaces: [], show_welcome: true };
    ctx.mockIpc({
      workspaces_list: () =>
        ctx.data.recent.map((path) => ({ path, name: NAMES[path] ?? path.split('/').at(-1) ?? path, missing: path.startsWith('/Volumes/'), open: false })),
    });
    ctx.mount(App, {});
  },
} satisfies FixtureScreenModule;
