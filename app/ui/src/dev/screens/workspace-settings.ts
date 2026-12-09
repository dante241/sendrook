// The workspaces window on the open sample workspace: the recent workspaces in the sidebar (one open,
// one whose folder is gone) and the General, Request defaults and remove cards on the right.
import WorkspacesWindow from '../../WorkspacesWindow.svelte';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'workspaces-window',
  async setup(ctx) {
    const { root, tree, environments, requests } = ctx.data;
    const name = (path: string) => (path === root ? tree.name : (path.split('/').at(-1) ?? path));
    const missing = (path: string) => path.startsWith('/Users/demo/Sandbox/');
    const entries = ctx.data.recent.map((path) => ({ path, name: name(path), missing: missing(path), open: path === root }));
    ctx.mockIpc({
      workspaces_list: () => entries,
      workspaces_info: (a: { path: string }) => ({
        path: a.path,
        name: name(a.path),
        format_version: 1,
        request_count: a.path === root ? Object.keys(requests).length : 8,
        environments: environments.environments.map((e) => ({ id: e.id, name: e.name, color: e.color ?? null })),
        default_env: environments.environments[0]?.id ?? null,
        settings: { timeout_ms: 30000, follow_redirects: true, verify_tls: true },
        open: a.path === root,
      }),
    });
    ctx.mount(WorkspacesWindow, {});
  },
} satisfies FixtureScreenModule;
