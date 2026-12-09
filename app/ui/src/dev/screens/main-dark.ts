// The main window in the dark theme whatever `theme` asks for: the open request on its Auth tab
// (OAuth 2.0), Production as the active environment, sent, with the response on its Sent tab.
import authTypes from './auth-types';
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
    document.documentElement.dataset.theme = 'dark';
    ctx.data.settings = { ...ctx.data.settings, theme: 'Dark' };
    ctx.data.environments = { ...ctx.data.environments, active: ctx.data.ids.prod };
    await authTypes.setup(ctx);
    (await shown('send-button'))?.click();
    (await shown('resp-tab-sent'))?.click();
  },
} satisfies FixtureScreenModule;
