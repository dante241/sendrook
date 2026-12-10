// The main window with `Post JSON` on its Body tab and the sheet asking for the values of its "ask
// when sending" variables: a one-time code typed in, the undefined trace id left as it is.
import { promptVariables } from '../../lib/components/prompt/PromptVariablesDialog.svelte';
import { foldResponseHeaders, openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'prompt-dialog',
  async setup(ctx) {
    await openMainWindow(ctx, { send: true });
    await foldResponseHeaders();
    // Never answered: the sheet stays up for as long as the screen is shown.
    void promptVariables([
      { key: 'otp', default: '482 913', description: 'One-time code from your authenticator' },
      { key: 'traceId', default: '', description: 'Undefined in Development' },
    ], ctx.data.requests[ctx.data.activeTab].name);
  },
} satisfies FixtureScreenModule;
