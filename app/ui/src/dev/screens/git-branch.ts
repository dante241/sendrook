// The New Branch sheet over the Git window: New Branch… picked from the branch pop-up, with a branch
// name longer than the field typed in.
import GitWindow from '../../GitWindow.svelte';
import { gitWindowHandlers } from '../fixture-data';
import { shown, typeInto } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

/** A branch name longer than the sheet's field is wide. */
export const LONG_BRANCH = 'feature/quan-ly-don-hang-va-thanh-toan-cua-cua-hang-demo-v2';

export default {
  root: 'prompt-dialog',
  async setup(ctx) {
    ctx.mockIpc(gitWindowHandlers(true));
    ctx.mount(GitWindow, {});
    await shown('[data-testid="git-log-row"]');
    const pick = await shown<HTMLSelectElement>('[data-testid="git-branch"]');
    if (pick) {
      pick.value = ' new';
      pick.dispatchEvent(new Event('change', { bubbles: true }));
    }
    typeInto(await shown('[data-testid="prompt-dialog-input"]'), LONG_BRANCH);
  },
} satisfies FixtureScreenModule;
