// The workspaces window on the open sample workspace: the recent workspaces in the sidebar (one open,
// one whose folder is gone) and the General, Request defaults, Data on this Mac (1,204 sends, 18 MB)
// and remove cards on the right.
import WorkspacesWindow from '../../WorkspacesWindow.svelte';
import type { FixtureScreenModule } from '../fixture';

/** Names the recent workspaces give themselves in their `sendrook.yaml`. */
const NAMES: Record<string, string> = {
  '/Users/demo/Projects/cv/api': 'CV',
  '/Users/demo/Work/billing': 'Billing',
};

export default {
  root: 'workspaces-window',
  async setup(ctx) {
    const { root, environments } = ctx.data;
    const name = (path: string) => NAMES[path] ?? path.split('/').at(-1) ?? path;
    const missing = (path: string) => path.startsWith('/Volumes/');
    const entries = ctx.data.recent.map((path) => ({ path, name: name(path), missing: missing(path), open: path === root }));
    ctx.mockIpc({
      workspaces_list: () => entries,
      workspaces_info: (a: { path: string }) => ({
        path: a.path,
        name: name(a.path),
        format_version: 4,
        request_count: a.path === root ? 28 : 11,
        environments: environments.environments.map((e) => ({ id: e.id, name: e.name, color: e.color ?? null })),
        default_env: environments.environments[0]?.id ?? null,
        settings: { timeout_ms: 30000, follow_redirects: true, verify_tls: true },
        file_change: 'ask',
        reload_on_change: true,
        open: a.path === root,
        history: { entries: 1204, bytes: 18 * 1024 * 1024 },
      }),
    });
    ctx.mount(WorkspacesWindow, {});
  },
} satisfies FixtureScreenModule;
