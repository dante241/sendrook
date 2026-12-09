// The main window with an error card over it: `workspace.path_outside`, with Open Settings as its
// action, while the request's Settings tab is open.
import App from '../../App.svelte';
import { executeCommand } from '../../lib/commands';
import { notify } from '../../lib/stores/notify';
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
  root: 'error-card',
  async setup(ctx) {
    ctx.mount(App, {});
    // The app clears notifications while it boots: raise the error once a request is open.
    (await shown('req-tab-settings'))?.click();
    notify.error(ctx.data.error, {
      action: { labelKey: 'palette-cmd-open-settings', run: () => void executeCommand('open-settings') },
    });
  },
} satisfies FixtureScreenModule;
