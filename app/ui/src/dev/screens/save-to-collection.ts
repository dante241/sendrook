// The History view with today's Login picked and its Save to Collection sheet open: the collection or
// folder to save into and the request name, proposed from the entry.
import App from '../../App.svelte';
import { historyMode, historyNow, historySelected } from '../../lib/stores/history-view';
import { historyText } from '../../lib/stores/history';
import { foldAuth, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'save-to-collection',
  async setup(ctx) {
    historyNow.set(ctx.data.history.now);
    historyText.set('');
    historySelected.set(null);
    historyMode.set('response');
    ctx.mount(App, {});
    await foldAuth(ctx);
    (await shown('[data-testid="sidebar-view-history"]'))?.click();
    (await shown('[data-testid="history-row"]'))?.click();
    (await shown('[data-testid="history-save"]'))?.click();
    await shown('[data-testid="stc-save"]');
  },
} satisfies FixtureScreenModule;
