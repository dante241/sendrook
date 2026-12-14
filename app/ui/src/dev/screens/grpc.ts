// The main window on `Greeter.SayHello` (gRPC), as the Grpc artboard shows it: the sidebar with Demo and
// Protocols, `Greeter.SayHello` the one open request on `helloworld.Greeter/SayHelloStream` over server
// reflection, invoked: its three replies and the `OK` status played on `session://<tab>`, 1.2 s in all.
import { tick } from 'svelte';
import App from '../../App.svelte';
import { emitEvent } from '../../test/ipc-mock';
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
    // Invoke listens on `session://<tab>` before `session_open`; the events follow it.
    // The editor draws its Invoke with itself, so it is looked up once the editor shows.
    if (await shown('[data-testid="grpc-editor"]')) document.querySelector<HTMLElement>('[data-testid="grpc-invoke"]')?.click();
    await tick();
    const event = `session://${greeter}`;
    const opened = log[0]!.at_unix_us / 1000 - 402;
    // The page's clock reads the call's times, so its duration is the artboard's 1.2 s.
    const real = Date.now.bind(Date);
    const setClock = (at: number) => {
      const shift = at - real();
      Date.now = () => real() + shift;
    };
    setClock(opened);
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
      },
    });
    for (const message of log) await emitEvent(event, { type: 'message', ...message });
    setClock(log[log.length - 1]!.at_unix_us / 1000);
    await emitEvent(event, { type: 'status', ...status });
    await emitEvent(event, { type: 'closed', code: 0, reason: null, by: { kind: 'server' } });
    await tick();
  },
} satisfies FixtureScreenModule;
