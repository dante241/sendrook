// A failed monitor as an error card in the window the backend chose (`monitor://failed`): titled with
// the monitor's name, its body translated from `monitor.failed`, with Show Run (the run in the load
// test window) and Mute 1 Hour.

import type { MonitorFailed } from './bindings';
import { errorInfo, ipc, listenWindow } from './ipc';
import { notify } from './stores/notify';

/** Runs `call`; a failure leaves its own error card. */
async function attempt(call: () => Promise<unknown>): Promise<void> {
  try {
    await call();
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Starts listening for monitor failures; resolves to the function that stops. */
export function startMonitorAlerts(): Promise<() => void> {
  return listenWindow<MonitorFailed>('monitor://failed', (m) =>
    notify.error(m.error, {
      titleKey: 'monitor-card-title',
      titleArgs: { name: m.name },
      action: {
        labelKey: 'monitor-card-show-run',
        run: () => void attempt(() => ipc.call('monitor_show_run', { monitorId: m.monitor_id, runId: m.run_id })),
      },
      secondary: { labelKey: 'monitor-card-mute', run: () => void attempt(() => ipc.call('monitor_mute', { id: m.monitor_id })) },
    }),
  );
}
