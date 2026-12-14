// Sample data of the runner window for its tests: the workspace `Team API` (five requests, three
// environments with Staging chosen), its finished run as in the mockup and a backend double for the
// runner window. Data only.

import type { Diagnostic, ReportKind, RunItem, RunIteration, RunPlan, RunPlanItem, RunReport, TestResult } from '../../bindings';
import { userSettings } from '../../../test/app-backend';

export const LOGIN = '01HXRUNNER0000000000LOGIN0';
export const LIST = '01HXRUNNER00000000000LIST0';
export const CREATE = '01HXRUNNER0000000000CREAT0';
export const GET = '01HXRUNNER000000000000GET0';
export const CANCEL = '01HXRUNNER0000000000CANCL0';
export const ADDED = '01HXRUNNER0000000000ADDED0';
export const ORDERS = '01HXRUNNER0000000000ORDRS0';

export const DEV_ENV = '01HXRUNNERENV0000000000DEV';
export const STAGING_ENV = '01HXRUNNERENV00000000STAGE';
export const PROD_ENV = '01HXRUNNERENV000000000PROD';

const item = (id: string, method: string, name: string, path: string): RunPlanItem => ({ id, name, method, path });

export const TEAM_API_ITEMS: RunPlanItem[] = [
  item(LOGIN, 'POST', 'Login', 'Auth / Login'),
  item(LIST, 'GET', 'List orders', 'Orders / List orders'),
  item(CREATE, 'POST', 'Create order', 'Orders / Create order'),
  item(GET, 'GET', 'Get order', 'Orders / Get order'),
  item(CANCEL, 'DELETE', 'Cancel order', 'Orders / Cancel order'),
];

/** `run_plan` of the workspace `Team API`: the CI line targets `.` (the workspace root). */
export const TEAM_API_PLAN: RunPlan = { target_path: '.', items: TEAM_API_ITEMS };

/** `run_plan` of the folder `Orders` of the collection `Shop`. */
export const ORDERS_PLAN: RunPlan = { target_path: 'collections/shop/orders', items: TEAM_API_ITEMS.slice(1) };

// ---------------------------------------------------------------- the mockup's run

const HOST = 'https://staging.cv.local';

export function testResult(name: string, reason: Diagnostic | null = null): TestResult {
  return {
    name,
    passed: reason === null,
    error: reason?.message ?? null,
    source: 'assertion',
    owner: 'Team API',
    elapsed_us: 20,
    reason,
  };
}

const passing = (names: string[]) => names.map((n) => testResult(n));

/** A passed send of `id` in `ms` milliseconds; `patch` overrides any field. */
export function runItem(id: string, ms: number, patch: Partial<RunItem> = {}): RunItem {
  const p = TEAM_API_ITEMS.find((i) => i.id === id)!;
  const url = `${HOST}/${p.name === 'Login' ? 'auth/login' : 'orders'}`;
  return {
    request_id: id,
    name: p.name,
    path: p.path,
    method: p.method,
    url,
    status: p.method === 'POST' && id === CREATE ? 201 : 200,
    reason: id === CREATE ? 'Created' : 'OK',
    elapsed_us: ms * 1000,
    outcome: 'passed',
    response_headers: [],
    timing: null,
    tests: passing(['Status == 200']),
    warnings: [],
    script_logs: [],
    sent: {
      method: p.method,
      url,
      version: 'HTTP/1.1',
      headers: [
        {
          name: 'Authorization',
          value: 'Bearer ***',
          origin: { kind: 'auth', id: null, name: null },
        },
        {
          name: 'Accept',
          value: 'application/json',
          origin: { kind: 'auto', id: null, name: null },
        },
      ],
      body_size: 0,
    },
    error: null,
    ...patch,
  };
}

/** The four ticked requests of one iteration: 3 + 4 + 2 + 2 tests, times in ms. */
function sends(ms: [number, number, number, number], get: Partial<RunItem> = {}, create: Partial<RunItem> = {}): RunItem[] {
  return [
    runItem(LOGIN, ms[0], {
      tests: passing(['Status == 200', '$.token exists', 'Response time < 500 ms']),
    }),
    runItem(LIST, ms[1], {
      tests: passing(['Status == 200', '$.orders exists', 'Header Content-Type contains json', 'Response time < 500 ms']),
    }),
    runItem(CREATE, ms[2], {
      tests: passing(['Status == 201', '$.order.id exists']),
      ...create,
    }),
    runItem(GET, ms[3], {
      url: `${HOST}/orders/1001`,
      tests: passing(['Status == 200', '$.order.id matches {{orderId}}']),
      ...get,
    }),
  ];
}

export const MISMATCH: Diagnostic = {
  code: 'assert.mismatch',
  args: { op: '==', expected: '200', actual: '404' },
  message: 'expected 200, got 404',
};
export const NO_MATCH: Diagnostic = {
  code: 'assert.no_match',
  args: { path: '$.order.id' },
  message: 'path not found',
};
export const CONSOLE_LINE = '[pre-request] orderId = undefined (Create order returned no id for “acme”)';

/** `Get order` of iteration 2: 404 and both tests failed, with a console line. */
export const FAILED_GET: Partial<RunItem> = {
  url: `${HOST}/orders/{{orderId}}`,
  status: 404,
  reason: 'Not Found',
  outcome: 'failed',
  tests: [testResult('Status == 200', MISMATCH), testResult('$.order.id matches {{orderId}}', NO_MATCH)],
  script_logs: [{ level: 'log', text: CONSOLE_LINE, elapsed_us: 5 }],
};

export const SCRIPT_ERROR: Diagnostic = {
  code: 'script.error',
  args: { location: 'Orders / Create order', message: 'order is not defined' },
  message: 'Script error in Orders / Create order: order is not defined',
};

/**
 * `Create order` of iteration 3: its post-response script threw after both tests passed, so the
 * item is an error while the iteration still reads 11/11 (hidden: iteration 3 is closed).
 */
export const ERRORED_CREATE: Partial<RunItem> = {
  outcome: 'error',
  error: SCRIPT_ERROR,
};

export function runIteration(index: number, items: RunItem[], data: Record<string, string> = {}, ms = 1500): RunIteration {
  return { index, data, duration_us: ms * 1000, items };
}

/** Finished at 23:12 local time, 4.8 s after it started. */
export const FINISHED_AT = new Date(2026, 11, 12, 23, 12, 30).getTime();

/** A report of `Team API` over `iterations`; totals are counted from them, `patch` overrides any field. */
export function runReport(iterations: RunIteration[], patch: Partial<RunReport> = {}): RunReport {
  const items = iterations.flatMap((i) => i.items);
  const tests = items.flatMap((i) => i.tests);
  return {
    target: {
      kind: 'workspace',
      id: '01HXRUNNER00000000000WSPC0',
      name: 'Team API',
    },
    environment: 'Staging',
    iteration_count: iterations.length,
    data_file: 'customers.csv',
    data_rows: 3,
    delay_ms: 200,
    stop_on_failure: false,
    request_ids: [LOGIN, LIST, CREATE, GET],
    started_unix_ms: FINISHED_AT - 4800,
    finished_unix_ms: FINISHED_AT,
    duration_us: 4_800_000,
    iterations,
    totals: {
      requests: items.length,
      passed: items.filter((i) => i.outcome === 'passed').length,
      failed: items.filter((i) => i.outcome === 'failed').length,
      errors: items.filter((i) => i.outcome === 'error').length,
      skipped: 0,
      tests: tests.length,
      tests_passed: tests.filter((t) => t.passed).length,
      tests_failed: tests.filter((t) => !t.passed).length,
    },
    cancelled: false,
    stopped: false,
    error: null,
    ...patch,
  };
}

/**
 * The mockup's run: 3 iterations over `customers.csv`, 31 tests passed, 2 failed, avg 198 ms;
 * iteration 2 (`acme`) has `GET Get order 404 96 ms 0/2`; two items are not passed (Failed 2).
 */
export const TEAM_API_REPORT: RunReport = runReport([
  runIteration(0, sends([200, 150, 280, 220]), { customer: 'initech' }, 1500),
  runIteration(1, sends([182, 140, 260, 96], FAILED_GET), { customer: 'acme' }, 1700),
  runIteration(2, sends([190, 145, 290, 223], {}, ERRORED_CREATE), { customer: 'globex' }, 1600),
]);

// ---------------------------------------------------------------- backend double

export function envSnapshot(active: string | null = STAGING_ENV) {
  const env = (id: string, name: string) => ({ id, name, variables: [] });
  return {
    environments: [env(DEV_ENV, 'Development'), env(STAGING_ENV, 'Staging'), env(PROD_ENV, 'Production')],
    globals: [],
    active,
    revision: 1,
    local: {},
  };
}

/** A `workspace://changed` payload; the runner reloads its plan from `run_plan`. */
export function workspaceChanged(removed: string[] = []) {
  return {
    tree: { name: 'Team API', collections: [] },
    changed: [],
    removed,
    conflicts: [],
    active_env: STAGING_ENV,
    vars_revision: 2,
  };
}

type Handler = (args: any) => unknown;

export interface RunnerBackend {
  /** What `run_plan` answers; change it before an event to simulate a new tree. */
  plan: RunPlan;
  /** Ids `workspace_dirty` reports; `request_save` removes the saved id. */
  dirty: string[];
  env: ReturnType<typeof envSnapshot>;
}

/** File extension of each report kind, as the backend names the files. */
const REPORT_EXTENSION: Record<ReportKind, string> = { junit: 'xml', json: 'json', html: 'html' };

/** Backend of the runner window over `backend`, with `extra` handlers on top. */
export function runnerHandlers(backend: RunnerBackend, extra: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    app_info: () => ({
      version: '0',
      system_locale: 'en-US',
      settings_path: '/s',
      data_dir: '/d',
      data_dir_warnings: [],
      history_error: null,
      startup_ms: 1,
      settings_error: null,
      platform: 'macos',
      appearance: null,
    }),
    settings_get: () => ({ settings: userSettings('en'), revision: 0 }),
    'plugin:window|show': () => null,
    env_list: () => backend.env,
    run_plan: () => backend.plan,
    workspace_dirty: () => backend.dirty,
    request_save: ({ id }) => {
      backend.dirty = backend.dirty.filter((d) => d !== id);
      return { request: { id, name: 'Request', method: 'GET', url: 'https://api.x' }, dirty: false, conflict: null };
    },
    workspace_relative_path: ({ path }) => String(path).replace(/^\/w\//, ''),
    run_cancel: () => true,
    run_start: () => null,
    run_report_name: ({ kind }) => `team-api-20261212-161230.${REPORT_EXTENSION[kind as ReportKind]}`,
    run_export: ({ kind, path }) => path ?? `/w/sendrook-reports/team-api-20261212-161230.${REPORT_EXTENSION[kind as ReportKind]}`,
    window_reveal_request: () => true,
    window_open: () => ({
      label: 'workspace-01HXRUNNERWIN0000000000001',
      created: true,
    }),
    workspace_trust_set: ({ decision }) => ({
      state: decision === 'trust' ? 'trusted' : 'denied',
      census: { total: 2, collection: true, folders: 0, requests: 1, commands: 0 },
      origin: 'folder',
    }),
    ...extra,
  };
}

// DOM helpers of the runner window tests.

export const byId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
export const all = (id: string) => Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
export const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
export const order = () => all('runner-order-row').map((r) => r.dataset.id);
export const row = (id: string) => all('runner-order-row').find((r) => r.dataset.id === id)!;
export const check = (id: string) => row(id).querySelector<HTMLInputElement>('[data-testid="runner-order-check"]')!;
/** The `run_id` of the latest `run_start` call (`calls` of the ipc mock). */
export const lastRunId = (calls: (cmd: 'run_start') => unknown[]) => (calls('run_start').at(-1) as { runId: string }).runId;

/** Drags the whole row `from` onto the top edge of row `to` (HTML5 drag events, 40 px rows). */
export async function drag(
  fireEvent: Record<'dragStart' | 'dragEnter' | 'dragOver' | 'drop' | 'dragEnd', (el: Element, init: object) => Promise<unknown>>,
  from: string,
  to: string,
) {
  const H = 40;
  const rows = all('runner-order-row');
  rows.forEach((r, i) => {
    const rect = () => new DOMRect(0, i * H, 300, H);
    r.getBoundingClientRect = rect;
    r.querySelectorAll<HTMLElement>('*').forEach((c) => (c.getBoundingClientRect = rect));
  });
  const data: Record<string, string> = {};
  const dataTransfer = {
    effectAllowed: 'all',
    dropEffect: 'move',
    get types() {
      return Object.keys(data);
    },
    setData: (k: string, v: string) => (data[k] = v),
    getData: (k: string) => data[k] ?? '',
    clearData() {},
    setDragImage() {},
  };
  const [src, dst] = [row(from), row(to)];
  const at = { clientX: 8, clientY: rows.indexOf(dst) * H + 2, dataTransfer };
  await fireEvent.dragStart(src, { clientX: 8, clientY: rows.indexOf(src) * H + 20, dataTransfer });
  await fireEvent.dragEnter(dst, at);
  await fireEvent.dragOver(dst, at);
  await fireEvent.drop(dst, at);
  await fireEvent.dragEnd(src, at);
}
