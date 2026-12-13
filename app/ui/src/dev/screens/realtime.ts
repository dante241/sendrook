// The main window on `Chat stream` (WebSocket), as the Realtime artboard shows it: the sidebar with Demo
// and Protocols, `Chat stream` the one open request, connected (its session open on `chat.v2` with the
// artboard's log played on `session://<tab>`), the `build #412 passed` message selected and the next
// message typed in the composer (no field focused, as the artboard draws them). The clock reads the log's open time while the session
// opens and the artboard's 23:15:02 after it, so the summary counts 4 minutes.
import { tick } from 'svelte';
import App from '../../App.svelte';
import { emitEvent } from '../../test/ipc-mock';
import { protocolWindow } from '../fixture-data';
import { shown, typeInto } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'request-pane',
  async setup(ctx) {
    const { chat } = ctx.data.ids;
    const { log, subprotocol, now } = ctx.data.protocols;
    protocolWindow(ctx.data, chat);
    ctx.mockIpc({});
    ctx.mount(App, {});
    // Connect listens on `session://<tab>` before `session_open`; the events follow it.
    (await shown('[data-testid="realtime-connect"]'))?.click();
    await shown('[data-testid="realtime-status"] > *');
    const event = `session://${chat}`;
    const url = 'wss://chat.cv.local/ws/chat?room=ops';
    // The page's clock moves on from the artboard's times instead of standing still.
    const real = Date.now.bind(Date);
    const setClock = (at: number) => {
      const shift = at - real();
      Date.now = () => real() + shift;
    };
    setClock(log[0].at_unix_us / 1000);
    await emitEvent(event, {
      type: 'open',
      handshake: {
        sent: { method: 'GET', url, version: 'HTTP/1.1', headers: [], body_size: 0 },
        status: 101,
        reason: 'Switching Protocols',
        headers: [
          ['upgrade', 'websocket'],
          ['connection', 'Upgrade'],
          ['sec-websocket-protocol', subprotocol],
        ],
        timing: { dns: 3_000, connect: 9_000, tls: 21_000, ttfb: 38_000, download: 0, total: 71_000 },
        tls: null,
        subprotocol,
        warnings: [],
      },
    });
    for (const message of log) await emitEvent(event, { type: 'message', ...message });
    setClock(now);
    // The summary reads the clock once a second.
    const summary = await shown('[data-testid="realtime-summary"]');
    const before = summary?.textContent;
    for (let i = 0; i < 40 && summary && summary.textContent === before; i++) {
      await new Promise((r) => setTimeout(r, 50));
    }
    (await shown('[data-testid="message-log-row"][data-seq="5"]'))?.click();
    await shown('[data-testid="message-detail"] .caption');
    const composer = await shown('[data-testid="composer-text"]');
    typeInto(composer, '{"type":"msg","text":"ok, rollout 20%"}');
    // Neither the log the click went through nor the composer keeps the focus: the artboard draws no ring.
    (document.activeElement as HTMLElement | null)?.blur();
    await tick();
  },
} satisfies FixtureScreenModule;
