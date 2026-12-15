// The Git window as in the Git artboard: `feature/orders-v2` (↑1 ↓2) merging two commits from origin, the
// `create-order` conflict picked with its four fields kept Mine, Mine, (none), Theirs, the four changes with
// `post-json` and `create-user` staged, the message `feat: add create-user request` and the three recent commits.
import GitWindow from '../../GitWindow.svelte';
import { gitWindowHandlers } from '../fixture-data';
import { shown, typeInto } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

/** Side kept per conflict field, as the artboard shows the choices. */
const KEEP: Record<string, 'mine' | 'theirs'> = {
  url: 'mine',
  'headers.Idempotency-Key': 'mine',
  'settings.timeout': 'theirs',
};

export default {
  root: 'git-window',
  async setup(ctx) {
    ctx.mockIpc(gitWindowHandlers(true));
    ctx.mount(GitWindow, {});
    await shown('[data-testid="git-log-row"]');
    await shown('[data-testid="git-conflict-field"]');
    for (const [field, side] of Object.entries(KEEP)) {
      document.querySelector<HTMLElement>(`[data-testid="git-conflict-field"][data-field="${field}"] [data-testid="git-keep-${side}"]`)?.click();
    }
    typeInto(await shown('[data-testid="git-commit-message"]'), 'feat: add create-user request');
  },
} satisfies FixtureScreenModule;
