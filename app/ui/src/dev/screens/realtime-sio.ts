// The main window on `SIO Notifications` (Socket.IO), the Realtime window for a Socket.IO request: the
// sidebar with Demo and Protocols, `SIO Notifications` the one open request, connected (its session open
// on `/admin` as sid `s-1`, its log played on `session://<tab>`: `join` emitted with ack 1, the ack and a
// `notify`), and the saved `Join ops` picked into the composer (event `join`, args `["ops"]`, Ack on).
import { tick } from 'svelte';
import App from '../../App.svelte';
import { calls, emitEvent } from '../../test/ipc-mock';
import { protocolWindow } from '../fixture-data';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'request-pane',
  async setup(ctx) {
    const { sio } = ctx.data.ids;
    const { log } = ctx.data.protocols.sio;
    protocolWindow(ctx.data, sio);
    ctx.mockIpc({});
    ctx.mount(App, {});
    // Connect listens on `session://<tab>` before `session_open`; the events wait for that call.
    if (await shown('[data-testid="realtime-editor"]')) (await shown('[data-testid="realtime-connect"]'))?.click();
    for (let i = 0; i < 60 && calls('session_open').length === 0; i++) await new Promise((r) => setTimeout(r, 10));
    await tick();
    const event = `session://${sio}`;
    // The page's clock reads the log's open time, then the protocol artboards' 23:15:02.
    const real = Date.now.bind(Date);
    const setClock = (at: number) => {
      const shift = at - real();
      Date.now = () => real() + shift;
    };
    setClock(log[0]!.at_unix_us / 1000);
    await emitEvent(event, {
      type: 'open',
      handshake: {
        sent: {
          method: 'GET',
          url: 'wss://sio.cv.local/socket.io/?EIO=4&transport=websocket',
          version: 'HTTP/1.1',
          headers: [],
          body_size: 0,
        },
        status: 101,
        reason: 'Switching Protocols',
        headers: [
          ['upgrade', 'websocket'],
          ['connection', 'Upgrade'],
        ],
        timing: { dns: 2_000, connect: 7_000, tls: 18_000, ttfb: 31_000, download: 0, total: 58_000 },
        tls: null,
        subprotocol: null,
        warnings: [],
        at_unix_us: log[0]!.at_unix_us,
      },
    });
    for (const message of log) await emitEvent(event, { type: 'message', ...message });
    setClock(ctx.data.protocols.now);
    // Picking the saved emit fills the composer's event, args and Ack.
    const saved = document.querySelector<HTMLSelectElement>('select[data-testid="composer-saved"]');
    const option = Array.from(saved?.options ?? []).find((o) => o.textContent?.trim() === 'Join ops');
    if (saved && option) {
      saved.value = option.value;
      saved.dispatchEvent(new Event('change', { bubbles: true }));
    }
    (document.activeElement as HTMLElement | null)?.blur();
    await tick();
  },
} satisfies FixtureScreenModule;
