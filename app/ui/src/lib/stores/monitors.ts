// The Monitors section of the load test window: the recorded runs of the chosen monitor
// (`run_history_list`) and the run shown (`run_history_get`). The monitors themselves (`monitor_list`)
// are one of the sidebar lists of `loadtest`; a finished monitor run (`monitor://ran`) loads them
// again, as `settings://changed` does, and the runs of the chosen monitor too.

import { get, writable } from 'svelte/store';
import type { Id, MonitorRan_Serialize, RunRecordSummary_Serialize, RunRecord_Serialize } from '../bindings';
import { currentLang } from '../i18n';
import { errorInfo, ipc } from '../ipc';
import { loadtest } from './loadtest';
import { notify } from './notify';

/** Most runs listed for one monitor. */
const RUNS_LIMIT = 100;

export interface MonitorView {
  /** The monitor whose runs are listed. */
  monitorId: Id | null;
  runs: RunRecordSummary_Serialize[];
  /** The run shown, once `run_history_get` answered. */
  record: RunRecord_Serialize | null;
}

const EMPTY: MonitorView = { monitorId: null, runs: [], record: null };
const store = writable<MonitorView>(EMPTY);
/** Bumped by every load, so an older answer arriving late is dropped. */
let runsGen = 0;
let recordGen = 0;

/** `HH:MM` of a unix time in milliseconds, in the language's digits. */
export function timeOfDay(ms: number): string {
  return new Intl.DateTimeFormat(currentLang(), { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(ms);
}

export const monitorView = {
  subscribe: store.subscribe,

  /** Lists the runs of `monitorId`; another monitor than the one listed drops the run shown. */
  async loadRuns(monitorId: Id | null): Promise<void> {
    const gen = ++runsGen;
    store.update((s) => (s.monitorId === monitorId ? s : { ...EMPTY, monitorId }));
    if (!monitorId) return;
    try {
      const runs = await ipc.call('run_history_list', { query: { monitor_id: monitorId, kind: null, limit: RUNS_LIMIT } });
      if (gen === runsGen) store.update((s) => ({ ...s, runs }));
    } catch (e) {
      notify.error(errorInfo(e));
    }
  },

  /** Shows run `id` of `monitorId`. */
  async openRecord(monitorId: Id, id: Id): Promise<void> {
    const gen = ++recordGen;
    store.update((s) => (s.monitorId === monitorId ? { ...s, record: null } : { ...EMPTY, monitorId }));
    try {
      const record = await ipc.call('run_history_get', { id });
      if (gen === recordGen) store.update((s) => ({ ...s, record }));
    } catch (e) {
      notify.error(errorInfo(e));
    }
  },
};

/** Follows `monitor://ran` (sent to every window); resolves to the function that stops. */
export function followMonitorRuns(): Promise<() => void> {
  return ipc.listen<MonitorRan_Serialize>('monitor://ran', (ran) => {
    void loadtest.settingsChanged();
    const listed = get(store).monitorId;
    if (listed === ran.monitor_id) void monitorView.loadRuns(listed);
  });
}
