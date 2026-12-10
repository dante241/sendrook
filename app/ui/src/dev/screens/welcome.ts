// The main window with no workspace open: Welcome with New Workspace…, Open Folder… and the recent
// workspaces whose folders still exist. Nothing is reopened at start, so the recent list comes only
// from `workspace_recent`.
import App from '../../App.svelte';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'welcome',
  async setup(ctx) {
    const recent = ctx.data.recent.filter((path) => !path.startsWith('/Volumes/'));
    ctx.data.settings = { ...ctx.data.settings, recent_workspaces: [] };
    ctx.mockIpc({ workspace_recent: () => recent });
    ctx.mount(App, {});
  },
} satisfies FixtureScreenModule;
