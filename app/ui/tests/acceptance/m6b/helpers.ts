// Helpers of the M6B acceptance files: the LoadTest window booted through the real entry
// (`?view=loadtest&section=…&target=item:<id>`, label `loadtest-<ULID>`) over a mocked IPC world holding
// the "Fixture LoadTest GUI" (load tests `Checkout spike` / `Login soak`, monitors `Nightly smoke` /
// `Health check`, report `run-2026-12-08.html`), `LoadReport` / `LoadProgress` / `RunRecord` builders and
// Fluent lookups. Everything goes through `data-testid`, classes and roles of the contract and the mocked IPC.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { mockWindows } from '@tauri-apps/api/mocks';
import { expect } from 'vitest';
import { appInfo, byTestId, envSnapshot, environment, errorInfo, one, tr, userSettings, type Json } from '../harness';
import { bootEntry, find, load, settle, text } from '../m4r/helpers';

export { byTestId, errorInfo, one, tr, type Json };
export { find, load, settle, text };

export const LOADTEST = 'loadtest-01HXACCEPTLOADTEST000000001';

/** Ids of the LoadTest fixture. */
export const L = {
  ws: '01HXACCEPTLT00000000000WS1',
  team: '01HXACCEPTLT0000000000TEAM',
  orders: '01HXACCEPTLT000000000ORDRS',
  list: '01HXACCEPTLT0000000000LIST',
  auth: '01HXACCEPTLT0000000000AUTH',
  me: '01HXACCEPTLT000000000000ME',
  staging: '01HXACCEPTLT0000000STAGING',
  prod: '01HXACCEPTLT000000000PROD1',
  remote: '01HXACCEPTLT0000000REMOTE1',
  spike: '01HXACCEPTLT000000000SPIKE',
  soak: '01HXACCEPTLT0000000000SOAK',
  nightly: '01HXACCEPTLT00000000NIGHTL',
  health: '01HXACCEPTLT00000000HEALTH',
  run1: '01HXACCEPTLT0000000000RUN1',
  run2: '01HXACCEPTLT0000000000RUN2',
};

/** 2026-12-13 at `hh:mm` local time. */
export const at = (hh: number, mm: number): number => new Date(2026, 11, 13, hh, mm, 0).getTime();

/** `HH:MM` of `ms` as the UI formats times (Intl, 2-digit, 24-hour, en). */
export const hhmm = (ms: number, lang = 'en'): string =>
  new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(new Date(ms));

export const item = (id: string): Json => ({ kind: 'item', id });

export function spec(vus: string, rps: string, duration: string, rampUp: string, env: string | null = 'Staging'): Json {
  return { vus, rps, duration, ramp_up: rampUp, environment: env };
}

export function savedTest(id: string, name: string, s: Json, target = L.orders): Json {
  return {
    id,
    workspace_id: L.ws,
    root: '/w/ops-api',
    name,
    target: item(target),
    target_path: 'team-api/orders',
    spec: s,
  };
}

export const SPIKE = savedTest(L.spike, 'Checkout spike', spec('50', '200', '2m', '30s'));
export const SOAK = savedTest(L.soak, 'Login soak', spec('20', '', '10m', '1m'));

export function monitor(patch: Json = {}): Json {
  return {
    id: L.health,
    workspace_id: L.ws,
    root: '/w/ops-api',
    name: 'Health check',
    target: item(L.me),
    target_path: 'auth/me.req.yaml',
    environment: 'Production',
    schedule: { kind: 'interval', minutes: 15 },
    notify: true,
    enabled: true,
    mute_until_ms: null,
    ...patch,
  };
}

export const NIGHTLY = monitor({
  id: L.nightly,
  name: 'Nightly smoke',
  target: item(L.team),
  target_path: 'team-api',
  environment: 'Staging',
  schedule: { kind: 'cron', expr: '0 2 * * *' },
});
export const HEALTH = monitor();

export function summary(patch: Json = {}): Json {
  return {
    id: L.run1,
    workspace_id: L.ws,
    kind: 'collection',
    source: 'monitor',
    monitor_id: L.health,
    target_name: 'Auth › Me',
    environment_name: 'Production',
    started_unix_ms: at(23, 0),
    duration_us: 1_200_000,
    outcome: 'failed',
    passed: 0,
    failed: 1,
    errors: 0,
    ...patch,
  };
}

/** The two rows of the artboard: `Nightly smoke` passed, `Health check` failed at 23:00. */
export function statuses(): Json[] {
  return [
    {
      monitor: NIGHTLY,
      target_label: 'Team API',
      last: summary({
        id: L.run2,
        monitor_id: L.nightly,
        target_name: 'Team API',
        environment_name: 'Staging',
        outcome: 'passed',
        passed: 1,
        failed: 0,
        started_unix_ms: at(2, 0),
      }),
      next_unix_ms: at(26, 0),
    },
    {
      monitor: HEALTH,
      target_label: 'Auth › Me',
      last: summary(),
      next_unix_ms: at(23, 30),
    },
  ];
}

// ---------------------------------------------------------------- load reports

export const AXIS: Json = {
  y_max: 1000,
  y_ticks: [1000, 750, 500, 250],
  x_ticks: ['0:00', '0:30', '1:00', '1:30', '2:00'].map((label, i) => ({
    at_ms: i * 30_000,
    label,
  })),
};

export function bucket(i: number, patch: Json = {}): Json {
  return {
    at_ms: i * 12_000,
    width_ms: 1000,
    requests: 196,
    errors: 0,
    dropped: 0,
    vus: 50,
    p50_us: 120_000,
    p95_us: 410_000,
    p99_us: 880_000,
    status_2xx: 196,
    status_3xx: 0,
    status_4xx: 0,
    status_5xx: 0,
    ...patch,
  };
}

export function totals(patch: Json = {}): Json {
  return {
    requests: 23_520,
    errors: 94,
    dropped: 0,
    checks_passed: 0,
    checks_failed: 0,
    error_rate: 0.4,
    rps: 196.2,
    min_us: 40_000,
    p50_us: 120_400,
    p95_us: 410_300,
    p99_us: 879_600,
    max_us: 990_000,
    ...patch,
  };
}

export function loadReport(patch: Json = {}): Json {
  return {
    target: { kind: 'folder', id: L.orders, name: 'Orders' },
    environment: 'Staging',
    config: {
      vus: 50,
      rps: 200,
      duration_ms: 120_000,
      ramp_up_ms: 30_000,
      no_limits: false,
    },
    requests: [
      {
        id: L.list,
        name: 'List orders',
        method: 'GET',
        url: 'http://127.0.0.1/ok',
      },
    ],
    started_unix_ms: at(23, 13),
    finished_unix_ms: at(23, 15),
    elapsed_ms: 120_000,
    totals: totals(),
    connect_p50_us: 0,
    tls_p50_us: 0,
    buckets: Array.from({ length: 10 }, (_, i) => bucket(i)),
    errors_by_code: [],
    thresholds: [],
    warnings: [],
    axis: AXIS,
    cancelled: false,
    error: null,
    ...patch,
  };
}

export const started = (): Json => ({
  Event: { event: { kind: 'started', requests: 1, warnings: [] }, axis: AXIS },
});
export const tick = (atMs: number, patch: Json = {}): Json => ({
  Event: {
    event: { kind: 'tick', ...bucket(0, { at_ms: atMs, ...patch }) },
    axis: AXIS,
  },
});

export function remoteWarning(): Json {
  return {
    code: 'load.remote_target',
    args: { host: 'sendrook-remote.invalid' },
    message: 'remote',
  };
}

export function plan(warnings: Json[] = []): Json {
  return {
    target: { kind: 'folder', id: L.orders, name: 'Orders' },
    requests: [],
    warnings,
  };
}

// ---------------------------------------------------------------- world

export interface LoadWorld {
  tests: Json[];
  monitors: Json[];
  runs: Json[];
  records: Record<string, Json>;
  reports: Json[];
  check: (a: Json) => unknown;
  handlers: Record<string, (a: Json) => unknown>;
  lang: string;
}

export function loadWorld(patch: Partial<LoadWorld> = {}): LoadWorld {
  return {
    tests: [SPIKE, SOAK],
    monitors: statuses(),
    runs: [summary()],
    records: {},
    reports: [{ name: 'run-2026-12-08.html', modified_unix_ms: at(9, 0), size: 4096 }],
    check: () => plan(),
    handlers: {},
    lang: 'en',
    ...patch,
  };
}

/** Run ids the UI started (`load_start`), in order. */
export const startedRuns: string[] = [];
/** Per `load_start`: whether `load://<runId>` already had a listener when it was called. */
export const listenedAtStart: boolean[] = [];

/** Items of every context menu the window asked the native backend to show, oldest first. */
export const ctxMenus: Json[][] = [];

/** Right-clicks `el` and runs the entry whose label is `label` (or `label…`). */
export async function contextAction(el: HTMLElement, label: string): Promise<void> {
  const before = ctxMenus.length;
  el.dispatchEvent(
    new MouseEvent('contextmenu', {
      bubbles: true,
      cancelable: true,
      clientX: 10,
      clientY: 20,
      button: 2,
    }),
  );
  const items = await waitFor(() => {
    if (ctxMenus.length === before) throw new Error('no context menu reached the backend');
    return ctxMenus[ctxMenus.length - 1];
  });
  const entry = items.find((i: Json) => i.label === label || i.label === `${label}…`);
  if (!entry) throw new Error(`no menu entry ${label}: ${items.map((i: Json) => i.label).join(', ')}`);
  await entry.action();
}

/** Boots the LoadTest window on `target` in `section`; waits for its sidebar. */
export async function bootLoadTest(
  patch: Partial<LoadWorld> = {},
  search = `?view=loadtest&section=load&target=item%3A${L.orders}`,
): Promise<LoadWorld> {
  const w = loadWorld(patch);
  startedRuns.length = 0;
  listenedAtStart.length = 0;
  await bootEntry(search, async () => {
    const ipc = await load<Json>('test/ipc-mock.ts');
    ctxMenus.length = 0;
    (await load<Json>('lib/native-menu.ts')).setMenuBackend(async (items: Json[]) => {
      ctxMenus.push(items);
    });
    mockWindows(LOADTEST);
    ipc.mockCommands({
      app_info: () => appInfo(),
      settings_get: () => ({
        settings: userSettings({ onboarding_seen: true, language: w.lang }),
        revision: 0,
      }),
      env_list: () =>
        envSnapshot({
          environments: [environment(L.staging, 'Staging'), environment(L.prod, 'Production'), environment(L.remote, 'Remote')],
          active: L.staging,
        }),
      workspace_dirty: () => [],
      workspace_tree: () => ({
        root: '/w/ops-api',
        name: 'ops-api',
        read_only: false,
        nodes: [],
      }),
      run_plan: () => ({
        target_path: 'collections/team-api/orders',
        items: [],
      }),
      load_check: (a: Json) => w.check(a),
      load_start: (a: Json) => {
        const id = a.runId ?? a.run_id;
        listenedAtStart.push(ipc.listenerTargets(`load://${id}`).length > 0);
        startedRuns.push(id);
        return null;
      },
      load_cancel: () => true,
      load_report_name: (a: Json) => `orders-load-20261213-231500.${a.kind}`,
      load_export: (a: Json) => a.path ?? `/w/ops-api/sendrook-reports/orders-load-20261213-231500.${a.kind}`,
      load_report_list: () => w.reports,
      load_report_open: () => null,
      load_test_list: () => w.tests,
      load_test_save: (a: Json) => a.test,
      load_test_delete: () => null,
      monitor_list: () => w.monitors,
      monitor_save: (a: Json) => a.monitor,
      monitor_delete: () => null,
      monitor_mute: () => null,
      monitor_show_run: () => LOADTEST,
      run_history_list: () => w.runs,
      run_history_get: (a: Json) =>
        w.records[a.id] ?? {
          summary: summary({ id: a.id }),
          report: null,
          error: null,
        },
      window_open: () => ({
        label: 'workspace-01HXACCEPTWIN000000000000001',
        created: true,
      }),
      window_run_command: () => null,
      window_close: () => null,
      workspace_relative_path: () => null,
      ...w.handlers,
    });
    ipc.setWindowLabel(LOADTEST);
  });
  await find('loadtest-sidebar-monitors', document, 3000);
  return w;
}

/** The ipc-mock module of the current (entry-booted) module graph. */
export async function ipc(): Promise<Json> {
  return load<Json>('test/ipc-mock.ts');
}

export async function callsOf(cmd: string): Promise<Json[]> {
  return (await ipc()).calls(cmd);
}

export async function emit(name: string, payload: unknown): Promise<void> {
  await (await ipc()).emitEvent(name, payload);
  await settle(30);
}

/** Clicks Start and returns the `run_id` it started. */
export async function start(): Promise<string> {
  const before = startedRuns.length;
  await fireEvent.click(await find('loadtest-start'));
  await waitFor(() => expect(startedRuns.length).toBe(before + 1));
  return startedRuns[startedRuns.length - 1];
}

/** Starts and completes with `report`. */
export async function ranWith(report: Json = loadReport()): Promise<string> {
  const id = await start();
  await emit(`load://${id}`, started());
  await emit(`load://${id}`, { Completed: report });
  await find('loadtest-stats');
  return id;
}

/** The `<input>` of setup field `field` (`vus`, `rps`, `duration`, `ramp_up`). */
export function fieldInput(field: string): HTMLInputElement {
  const el = one(`loadtest-field-${field}`)!;
  return (el instanceof HTMLInputElement ? el : el.querySelector('input')) as HTMLInputElement;
}

/** The element carrying `.err` for setup field `field` (the field itself or its wrapper). */
export function hasErr(field: string): boolean {
  const el = one(`loadtest-field-${field}`);
  if (!el) return false;
  return el.classList.contains('err') || !!el.querySelector('.err') || !!el.closest('.err');
}

export async function typeField(field: string, value: string): Promise<void> {
  const input = fieldInput(field);
  await fireEvent.input(input, { target: { value } });
}

/** Entries of the open menu (`menuitem` / `option`), in order. */
export function menuEntries(): HTMLElement[] {
  return Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"], [role="option"]'));
}

export const dotOf = (row: Element): Element | null => row.querySelector('.dotc');
