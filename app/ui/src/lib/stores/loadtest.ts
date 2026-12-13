// The load test window's state: its target, the setup as typed (checked by the engine through
// `load_check` after 300 ms of quiet), the saved load tests, monitors and report files of the
// sidebar, and the run. A run has a `run_id` of the window's own, heard on `load://<run_id>` before
// `load_start` is called; its progress is folded into `loadResults`.

import { derived, get, writable } from 'svelte/store';
import type {
  ChartAxis,
  EnvironmentSnapshot_Serialize,
  ErrorInfo,
  Id,
  LoadBucket,
  LoadProgress_Serialize,
  LoadReport_Serialize,
  LoadSpec_Serialize,
  LoadTestOpen,
  LoadTestSection,
  MonitorStatus_Serialize,
  ReportFile,
  RunTarget,
  RunTargetInfo,
  SavedLoadTest_Serialize,
} from '../bindings';
import { newUlid } from '../components/viewer/response-tools';
import { errorInfo, ipc, listenWindow, newTabId } from '../ipc';
import { notify } from './notify';

/** The `none` choice of the Environment pop-up; any other value is an environment id. */
export const NO_ENV = 'none';
/** Quiet time after the last edit before the setup is checked. */
export const CHECK_DELAY_MS = 300;

export const SETUP_FIELDS = ['vus', 'rps', 'duration', 'ramp_up'] as const;
export type SetupField = (typeof SETUP_FIELDS)[number];
export type Setup = Record<SetupField, string>;

export const DEFAULT_SETUP: Setup = {
  vus: '10',
  rps: '',
  duration: '30s',
  ramp_up: '0s',
};

export interface LoadState {
  target: RunTarget;
  section: LoadTestSection;
  setup: Setup;
  /** Environment id or `NO_ENV`. */
  environment: string;
  environments: { id: Id; name: string }[];
  /** What `load_check` last named as the target. */
  targetInfo: RunTargetInfo | null;
  /** The setup error of the last check, on the field it names. */
  fieldError: { field: SetupField; error: ErrorInfo } | null;
  /** The last check warned that the target is not this machine. */
  remote: boolean;
  tests: SavedLoadTest_Serialize[];
  selected: Id | null;
  monitors: MonitorStatus_Serialize[];
  monitorId: Id | null;
  reports: ReportFile[];
  running: boolean;
}

function initial(target: RunTarget, section: LoadTestSection = 'load'): LoadState {
  return {
    target,
    section,
    setup: { ...DEFAULT_SETUP },
    environment: NO_ENV,
    environments: [],
    targetInfo: null,
    fieldError: null,
    remote: false,
    tests: [],
    selected: null,
    monitors: [],
    monitorId: null,
    reports: [],
    running: false,
  };
}

/** The `target` URL parameter: `workspace` or `item:<id>`. */
export function parseTarget(param: string | null): RunTarget {
  return param?.startsWith('item:') ? { kind: 'item', id: param.slice(5) } : { kind: 'workspace' };
}

/** `m:ss` of a time span in milliseconds. */
export function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

const store = writable<LoadState>(initial({ kind: 'workspace' }));
/** Bumped by every check scheduled, so an older answer arriving late is dropped. */
let checkGen = 0;
let checkTimer: ReturnType<typeof setTimeout> | null = null;

function spec(s: LoadState): LoadSpec_Serialize {
  return {
    ...s.setup,
    environment: s.environment === NO_ENV ? null : s.environment,
  };
}

async function check(): Promise<void> {
  const mine = ++checkGen;
  const s = get(store);
  try {
    const plan = await ipc.call('load_check', {
      target: s.target,
      spec: spec(s),
    });
    if (mine !== checkGen) return;
    const remote = plan.warnings.some((w) => w.code === 'load.remote_target');
    store.update((x) => ({
      ...x,
      targetInfo: plan.target,
      fieldError: null,
      remote,
    }));
  } catch (e) {
    if (mine !== checkGen) return;
    const error = errorInfo(e);
    const field = SETUP_FIELDS.find((f) => f === error.detail?.field) ?? null;
    store.update((x) => ({
      ...x,
      fieldError: field ? { field, error } : null,
      remote: false,
    }));
  }
}

/** Checks the setup once edits have been quiet for `CHECK_DELAY_MS`. */
function scheduleCheck(): void {
  if (checkTimer) clearTimeout(checkTimer);
  checkTimer = setTimeout(() => {
    checkTimer = null;
    void check();
  }, CHECK_DELAY_MS);
}

async function loadEnvironments(first: boolean): Promise<void> {
  try {
    const snap = (await ipc.call('env_list')) as EnvironmentSnapshot_Serialize;
    store.update((s) => {
      const environments = snap.environments.map((e) => ({
        id: e.id,
        name: e.name,
      }));
      const still = environments.some((e) => e.id === s.environment);
      const environment = first ? (snap.active ?? NO_ENV) : still ? s.environment : NO_ENV;
      return { ...s, environments, environment };
    });
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Loads one sidebar list; a failure shows its error and keeps what was there. */
async function loadList<K extends 'tests' | 'monitors' | 'reports'>(key: K, load: () => Promise<LoadState[K]>): Promise<void> {
  try {
    const value = await load();
    store.update((s) => ({ ...s, [key]: value }));
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

const loadTests = () => loadList('tests', () => ipc.call('load_test_list'));
const loadMonitors = () => loadList('monitors', () => ipc.call('monitor_list'));
const loadReports = () => loadList('reports', () => ipc.call('load_report_list'));

/** The environment pop-up value of a saved `environment` (a name or an id). */
function envValue(s: LoadState, environment: string | null): string {
  if (!environment) return NO_ENV;
  return s.environments.find((e) => e.id === environment || e.name === environment)?.id ?? NO_ENV;
}

// ---------------------------------------------------------------- the run

export interface LoadResults {
  /** Buckets of the run on screen, oldest first. */
  buckets: LoadBucket[];
  axis: ChartAxis | null;
  /** Elapsed time of the run going on, from its last tick. */
  elapsedMs: number;
  report: LoadReport_Serialize | null;
}

const EMPTY: LoadResults = {
  buckets: [],
  axis: null,
  elapsedMs: 0,
  report: null,
};
const results = writable<LoadResults>(EMPTY);

/**
 * The run this window listens to, with the function that stops listening; `fresh` until the engine
 * accepted it or sent its first event, when the results shown before are cleared.
 */
let active: { id: string; stop: () => void; fresh: boolean } | null = null;
/** Results on screen before the run going on, shown again when it fails. */
let before: LoadResults = EMPTY;
/** Bumped by every start, so a start overtaken by another never takes over the window. */
let startGen = 0;

/** The run of `id` is under way: the results shown before make room for it, once. */
function begin(id: string): void {
  if (active?.id !== id || !active.fresh) return;
  active.fresh = false;
  before = get(results);
  results.set(EMPTY);
}

function endRun(): void {
  active?.stop();
  active = null;
  store.update((s) => ({ ...s, running: false }));
}

function onProgress(id: string, progress: LoadProgress_Serialize): void {
  if (active?.id !== id) return;
  begin(id);
  if ('Event' in progress && progress.Event) {
    const { event, axis } = progress.Event;
    results.update((r) =>
      event.kind === 'tick'
        ? {
            ...r,
            axis,
            buckets: [...r.buckets, event],
            elapsedMs: event.at_ms + event.width_ms,
          }
        : { ...r, axis },
    );
  } else if ('Completed' in progress && progress.Completed) {
    showReport(progress.Completed);
    endRun();
    const error = progress.Completed.error;
    if (error)
      notify.error({
        code: error.code,
        message: error.message,
        detail: error.args ?? {},
      });
  } else if ('Failed' in progress && progress.Failed) {
    results.set(before);
    endRun();
    notify.error(progress.Failed);
  }
}

/** Shows a finished run's report: its stats, chart and finish line. */
export function showReport(report: LoadReport_Serialize): void {
  results.set({
    buckets: report.buckets,
    axis: report.axis,
    elapsedMs: report.elapsed_ms,
    report,
  });
}

/**
 * Starts a load test of the window's target with its setup, listening on `load://<run_id>` first.
 * A refusal of `load_start` drops the listener and shows its error; the results shown stay.
 */
export async function startLoad(): Promise<void> {
  const s = get(store);
  if (s.running) return;
  const mine = ++startGen;
  const runId = newTabId();
  const stop = await listenWindow<LoadProgress_Serialize>(`load://${runId}`, (p) => onProgress(runId, p));
  if (mine !== startGen) return stop();
  active?.stop();
  active = { id: runId, stop, fresh: true };
  store.update((x) => ({ ...x, running: true }));
  try {
    await ipc.call('load_start', { runId, target: s.target, spec: spec(s) });
  } catch (e) {
    if (active?.id === runId) endRun();
    notify.error(errorInfo(e));
    return;
  }
  begin(runId);
}

/** Asks the engine to stop the run going on; its report still arrives as `Completed`. */
export async function stopLoad(): Promise<void> {
  try {
    await ipc.call('load_cancel');
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Progress of the run going on, or the report shown. */
export const loadResults = { subscribe: results.subscribe };

/** What the stats cells and the chart's name read: latencies in whole ms, requests per second, error %. */
export interface LoadFigures {
  p50: number;
  p95: number;
  p99: number;
  rps: number;
  errorRate: number;
}

const ms = (us: number) => Math.round(us / 1000);

/** Figures of the report shown, else of the last second of the run going on; null before any. */
export const loadFigures = derived(results, (r): LoadFigures | null => {
  if (r.report) {
    const t = r.report.totals;
    return {
      p50: ms(t.p50_us),
      p95: ms(t.p95_us),
      p99: ms(t.p99_us),
      rps: t.rps ?? 0,
      errorRate: t.error_rate ?? 0,
    };
  }
  const b = r.buckets.at(-1);
  if (!b) return null;
  const seconds = b.width_ms / 1000;
  return {
    p50: ms(b.p50_us),
    p95: ms(b.p95_us),
    p99: ms(b.p99_us),
    rps: seconds > 0 ? b.requests / seconds : 0,
    errorRate: b.requests > 0 ? (b.errors / b.requests) * 100 : 0,
  };
});

/** Setup and sidebar of the window, with the actions that change them. */
export const loadtest = {
  subscribe: store.subscribe,

  /** Starts over on `open`: environments, saved tests, monitors, reports, then a check of the setup. */
  async open(open: LoadTestOpen): Promise<void> {
    checkGen++;
    startGen++;
    endRun();
    results.set(EMPTY);
    store.set({
      ...initial(open.target ?? { kind: 'workspace' }, open.section),
      monitorId: open.monitor_id ?? null,
    });
    await Promise.all([loadEnvironments(true), loadTests(), loadMonitors(), loadReports()]);
    scheduleCheck();
    if (open.run_id) await showRun(open.run_id);
  },

  /** `loadtest://open` on the open window: another target or section; the target stays while running. */
  async reopen(open: LoadTestOpen): Promise<void> {
    store.update((s) => ({
      ...s,
      section: open.section,
      monitorId: open.monitor_id ?? s.monitorId,
      ...(open.target && !s.running ? { target: open.target, selected: null } : {}),
    }));
    scheduleCheck();
    if (open.run_id) await showRun(open.run_id);
  },

  /** The workspace changed: environments and target names may have too. */
  async refresh(): Promise<void> {
    await loadEnvironments(false);
    scheduleCheck();
  },

  /** Settings changed: saved tests and monitors live there. */
  async settingsChanged(): Promise<void> {
    await Promise.all([loadTests(), loadMonitors()]);
  },

  reloadReports: loadReports,

  setField(field: SetupField, value: string): void {
    store.update((s) => ({ ...s, setup: { ...s.setup, [field]: value } }));
    scheduleCheck();
  },

  setEnvironment(environment: string): void {
    store.update((s) => ({ ...s, environment }));
    scheduleCheck();
  },

  setSection(section: LoadTestSection, monitorId: Id | null = null): void {
    store.update((s) => ({ ...s, section, monitorId }));
  },

  /** Fills the setup, environment and target from the saved test `id`. */
  choose(id: Id): void {
    const s = get(store);
    const test = s.tests.find((x) => x.id === id);
    if (!test || s.running) return;
    const { vus, rps, duration, ramp_up, environment } = test.spec;
    store.set({
      ...s,
      section: 'load',
      selected: id,
      target: test.target,
      setup: { vus, rps, duration, ramp_up },
      environment: envValue(s, environment),
    });
    scheduleCheck();
  },

  /** Saves the current setup as `name`: the chosen saved test when the name is its own, else a new one. */
  async save(name: string): Promise<boolean> {
    const s = get(store);
    const chosen = s.tests.find((x) => x.id === s.selected);
    const same = chosen?.name === name.trim() ? chosen : undefined;
    const test = {
      id: same?.id ?? newUlid(),
      workspace_id: same?.workspace_id ?? newUlid(),
      root: same?.root ?? '',
      name: name.trim(),
      target: s.target,
      target_path: same?.target_path ?? s.targetInfo?.name ?? '',
      spec: spec(s),
    };
    try {
      const saved = await ipc.call('load_test_save', { test });
      store.update((x) => ({ ...x, selected: saved.id }));
      await loadTests();
      return true;
    } catch (e) {
      notify.error(errorInfo(e));
      return false;
    }
  },

  async remove(id: Id): Promise<void> {
    try {
      await ipc.call('load_test_delete', { id });
      store.update((s) => ({
        ...s,
        selected: s.selected === id ? null : s.selected,
      }));
      await loadTests();
    } catch (e) {
      notify.error(errorInfo(e));
    }
  },
};

/** Shows the recorded run `id` when it is a load test. */
async function showRun(id: Id): Promise<void> {
  try {
    const record = await ipc.call('run_history_get', { id });
    if (record.report?.kind === 'load') showReport(record.report.report);
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** The saved test chosen in the sidebar, if any. */
export const chosenTest = derived(store, (s) => s.tests.find((x) => x.id === s.selected) ?? null);
