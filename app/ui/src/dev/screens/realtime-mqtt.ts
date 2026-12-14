// The main window on `Sensors` (MQTT), the Realtime window for an MQTT request: the sidebar with Demo and
// Protocols, `Sensors` the one open request, connected (MQTT 5 over `mqtts://`, its log played on
// `session://<tab>`: CONNECT, CONNACK, `sensors/#` subscribed and granted, the retained `sensors/temp`
// reading, `on` published retained to `sensors/led` and acked), and the saved `LED on` picked into the
// composer (topic `sensors/led`, QoS 1, Retain on, payload `on`).
import { tick } from 'svelte';
import App from '../../App.svelte';
import { calls, emitEvent } from '../../test/ipc-mock';
import { protocolWindow } from '../fixture-data';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'request-pane',
  async setup(ctx) {
    const { mqtt } = ctx.data.ids;
    const { log } = ctx.data.protocols.mqtt;
    protocolWindow(ctx.data, mqtt);
    ctx.mockIpc({});
    ctx.mount(App, {});
    // Connect listens on `session://<tab>` before `session_open`; the events wait for that call.
    if (await shown('[data-testid="realtime-editor"]')) (await shown('[data-testid="realtime-connect"]'))?.click();
    for (let i = 0; i < 60 && calls('session_open').length === 0; i++) await new Promise((r) => setTimeout(r, 10));
    await tick();
    const event = `session://${mqtt}`;
    // The page's clock reads the CONNACK's time, then the protocol artboards' 23:15:02.
    const real = Date.now.bind(Date);
    const setClock = (at: number) => {
      const shift = at - real();
      Date.now = () => real() + shift;
    };
    const connack = log[1]!.at_unix_us;
    setClock(connack / 1000);
    await emitEvent(event, {
      type: 'open',
      handshake: {
        sent: { method: 'CONNECT', url: 'mqtts://broker.cv.local:8883', version: 'MQTT/5', headers: [], body_size: 0 },
        status: 0,
        reason: 'success',
        headers: [],
        timing: { dns: 2_000, connect: 9_000, tls: 21_000, ttfb: 56_000, download: 0, total: 56_000 },
        tls: null,
        subprotocol: 'mqtt/5',
        warnings: [],
        at_unix_us: connack,
      },
    });
    for (const message of log) await emitEvent(event, { type: 'message', ...message });
    setClock(ctx.data.protocols.now);
    // Picking the saved publish fills the composer's topic, QoS, Retain and payload.
    const saved = document.querySelector<HTMLSelectElement>('select[data-testid="composer-saved"]');
    const option = Array.from(saved?.options ?? []).find((o) => o.textContent?.trim() === 'LED on');
    if (saved && option) {
      saved.value = option.value;
      saved.dispatchEvent(new Event('change', { bubbles: true }));
    }
    (document.activeElement as HTMLElement | null)?.blur();
    await tick();
  },
} satisfies FixtureScreenModule;
