// The main window on `Chat stream` (WebSocket), as the Realtime artboard shows it: the sidebar with Demo
// and Protocols, `Chat stream` the one open request, its session open on `chat.v2` with the artboard's
// log played on `session://<tab>`.
import App from '../../App.svelte';
import { emitEvent } from '../../test/ipc-mock';
import { protocolWindow } from '../fixture-data';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'request-pane',
  async setup(ctx) {
    const { chat } = ctx.data.ids;
    const { log, subprotocol } = ctx.data.protocols;
    protocolWindow(ctx.data, chat);
    ctx.mount(App, {});
    await shown('[data-testid="request-pane"]');
    const event = `session://${chat}`;
    const url = 'wss://chat.cv.local/ws/chat?room=ops';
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
  },
} satisfies FixtureScreenModule;
