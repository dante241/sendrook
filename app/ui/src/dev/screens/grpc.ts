// The main window on `Greeter.SayHello` (gRPC), as the Grpc artboard shows it: the sidebar with Demo and
// Protocols, `Greeter.SayHello` the one open request on `helloworld.Greeter/SayHelloStream` over server
// reflection, its services loaded, invoked: its three replies and the `OK` status played on `session://<tab>`,
// 1.2 s in all.
import { tick } from 'svelte';
import App from '../../App.svelte';
import { calls, emitEvent } from '../../test/ipc-mock';
import { protocolWindow } from '../fixture-data';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'request-pane',
  async setup(ctx) {
    const { greeter } = ctx.data.ids;
    const { log, status } = ctx.data.protocols.grpc;
    protocolWindow(ctx.data, greeter);
    ctx.mockIpc({});
    ctx.mount(App, {});
    // Load services fills the Services aside and the method pop-up; Invoke listens on `session://<tab>`
    // before `session_open`, and the events follow it. The editor draws both buttons itself, so they are
    // looked up once it shows.
    if (await shown('[data-testid="grpc-editor"]')) {
      (await shown('[data-testid="grpc-services-load"]'))?.click();
      await shown('[data-testid="grpc-method-row"]');
      (await shown('[data-testid="grpc-invoke"]:not(:disabled)'))?.click();
    }
    // Invoke flushes the message and starts listening before `session_open`: the events wait for that call.
    for (let i = 0; i < 60 && calls('session_open').length === 0; i++) await new Promise((r) => setTimeout(r, 10));
    await tick();
    const event = `session://${greeter}`;
    // The handshake completed 402 ms before the first reply; the status comes 1.2 s after it.
    const opened = log[0]!.at_unix_us - 402_000;
    await emitEvent(event, {
      type: 'open',
      handshake: {
        sent: { method: 'POST', url: 'https://grpc.cv.local/helloworld.Greeter/SayHelloStream', version: 'HTTP/2', headers: [], body_size: 0 },
        status: 200,
        reason: 'OK',
        headers: [['content-type', 'application/grpc']],
        timing: { dns: 2_000, connect: 8_000, tls: 19_000, ttfb: 34_000, download: 0, total: 63_000 },
        tls: null,
        subprotocol: null,
        warnings: [],
        at_unix_us: opened,
      },
    });
    for (const message of log) await emitEvent(event, { type: 'message', ...message });
    await emitEvent(event, { type: 'status', ...status });
    await emitEvent(event, { type: 'closed', code: 0, reason: null, by: { kind: 'server' } });
    await tick();
  },
} satisfies FixtureScreenModule;
