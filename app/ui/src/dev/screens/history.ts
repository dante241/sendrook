// The main window switched to the History view: the sidebar searched for `token` (Today: Login,
// Refresh token, Me; Yesterday: Login, Revoke token), today's Login picked and compared with
// yesterday's Login (Body, Unified, "+2 −2", one header changed), counted from 11 December 23:30.
import { get } from 'svelte/store';
import App from '../../App.svelte';
import { historyMode, historyNow, historySelected } from '../../lib/stores/history-view';
import { historyLoading, historyText } from '../../lib/stores/history';
import { foldAuth, shown, typeInto } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'history-view',
  async setup(ctx) {
    historyNow.set(ctx.data.history.now);
    historyText.set('');
    historySelected.set(null);
    historyMode.set('response');
    ctx.mount(App, {});
    await foldAuth(ctx);
    (await shown('[data-testid="sidebar-view-history"]'))?.click();
    typeInto(await shown<HTMLInputElement>('input[data-testid="history-search"]'), 'token');
    // The list searches 150 ms after the last keystroke; wait for that search to answer.
    await new Promise((r) => setTimeout(r, 200));
    for (let i = 0; i < 60 && get(historyLoading); i++) await new Promise((r) => setTimeout(r, 50));
    document.querySelector<HTMLElement>('[data-testid="history-row"]')?.click();
    (await shown('[data-testid="history-mode-compare"]'))?.click();
    await shown('[data-testid="compare-summary"]');
    await shown('[data-testid="diff-row"]');
    // The artboard draws the window unfocused: no focus ring on the clicked list or segment.
    (document.activeElement as HTMLElement | null)?.blur();
  },
} satisfies FixtureScreenModule;
