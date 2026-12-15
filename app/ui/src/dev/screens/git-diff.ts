// The Git window with no merge running: the four changes of the Git artboard, `demo/post-json.req.yaml`
// picked with its staged two-hunk diff, and the three recent commits under it.
import GitWindow from '../../GitWindow.svelte';
import { gitWindowHandlers } from '../fixture-data';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'git-window',
  async setup(ctx) {
    ctx.mockIpc(gitWindowHandlers(false));
    ctx.mount(GitWindow, {});
    await shown('[data-testid="git-log-row"]');
    await shown('[data-testid="git-diff"]');
  },
} satisfies FixtureScreenModule;
