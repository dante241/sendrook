// The main window with the open request's Body tab and the sheet asking for the values of its
// "ask when sending" variables: a one-time code typed in, a trace id left to its default.
import App from '../../App.svelte';
import { promptVariables } from '../../lib/components/prompt/PromptVariablesDialog.svelte';
import type { FixtureScreenModule } from '../fixture';

/** The element `testid` once the app has rendered it (null after a few seconds). */
async function shown(testid: string): Promise<HTMLElement | null> {
  for (let i = 0; i < 60; i++) {
    const el = document.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
    if (el) return el;
    await new Promise((r) => setTimeout(r, 50));
  }
  return null;
}

export default {
  root: 'prompt-dialog',
  async setup(ctx) {
    ctx.mount(App, {});
    (await shown('req-tab-body'))?.click();
    // Never answered: the sheet stays up for as long as the screen is shown.
    void promptVariables([
      { key: 'otp', default: '482 913', description: 'One-time code from your authenticator' },
      { key: 'traceId', default: '', description: 'Undefined in Development' },
    ]);
  },
} satisfies FixtureScreenModule;
