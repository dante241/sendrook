// The main window on `Countries` (GraphQL) with operation `subscription OnPrice` chosen and subscribed:
// the sidebar with Demo and Protocols, `Countries` the one open request, its session open on
// `graphql-transport-ws` and three `next` messages of operation `1` played on `session://<tab>`, so Run
// reads Stop and the result pane is the subscription's message log.
import { tick } from 'svelte';
import App from '../../App.svelte';
import { calls, emitEvent } from '../../test/ipc-mock';
import { protocolWindow } from '../fixture-data';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'request-pane',
  async setup(ctx) {
    const { countries } = ctx.data.ids;
    const { operation, subprotocol, log } = ctx.data.protocols.subscribe;
    protocolWindow(ctx.data, countries);
    const request = ctx.data.requests[countries]!;
    const body = request.body;
    if (body?.type === 'graphql') request.body = { ...body, operation_name: operation };
    ctx.mockIpc({});
    ctx.mount(App, {});
    // Subscribe listens on `session://<tab>` before `session_open`; the events wait for that call.
    (await shown('[data-testid="graphql-run"]'))?.click();
    for (let i = 0; i < 60 && calls('session_open').length === 0; i++) await new Promise((r) => setTimeout(r, 10));
    await tick();
    const event = `session://${countries}`;
    await emitEvent(event, {
      type: 'open',
      handshake: {
        sent: { method: 'GET', url: 'wss://countries.trevorblades.com/graphql', version: 'HTTP/1.1', headers: [], body_size: 0 },
        status: 101,
        reason: 'Switching Protocols',
        headers: [
          ['upgrade', 'websocket'],
          ['connection', 'Upgrade'],
          ['sec-websocket-protocol', subprotocol],
        ],
        timing: { dns: 3_000, connect: 9_000, tls: 21_000, ttfb: 36_000, download: 0, total: 69_000 },
        tls: null,
        subprotocol,
        warnings: [],
        at_unix_us: log[0]!.at_unix_us - 1_000_000,
      },
    });
    for (const message of log) await emitEvent(event, { type: 'message', ...message });
    (document.activeElement as HTMLElement | null)?.blur();
    await tick();
  },
} satisfies FixtureScreenModule;
