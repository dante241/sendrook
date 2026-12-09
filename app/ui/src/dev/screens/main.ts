// The main window with `List users` open and sent: the response pane shows its 200 response.
import App from '../../App.svelte';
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
  root: 'window',
  async setup(ctx) {
    ctx.mount(App, {});
    (await shown('send-button'))?.click();
    await shown('response-tabs');
  },
} satisfies FixtureScreenModule;
