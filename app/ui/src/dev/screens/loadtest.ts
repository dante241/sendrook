// The load test window as in the mockup: `Checkout spike` chosen on folder `Orders` with Staging
// (50 users, 200 req/s, 2m, 30s ramp-up, the target is not localhost), its finished run (p50 120 ms,
// p95 410 ms, p99 880 ms, 196 /s, 0.4% errors, finished 23:15) with ten points per latency line on
// the artboard's coordinates, the monitors `Nightly smoke` and `Health check` and the report
// `run-2026-12-08.html`.
import LoadTestWindow from '../../LoadTestWindow.svelte';
import type { LoadBucket, LoadReport_Serialize, MonitorStatus_Serialize, RunRecordSummary_Serialize, WorkspaceTree_Serialize } from '../../lib/bindings';
import { loadtest, startLoad } from '../../lib/stores/loadtest';
import { emitEvent } from '../../test/ipc-mock';
import { shown } from '../main-window';
import type { FixtureContext, FixtureScreenModule } from '../fixture';
import type { FixtureHandlers } from '../fixture-data';

export const WS = '01HXLOADWS0000000000000000';
const ORDERS = '01HXLOAD00000000000000ORDR';
const LOGIN = '01HXLOAD00000000000000LGIN';
const SPIKE = '01HXLOAD000000000000SPIKE0';
const TEAM = '01HXMON0TEAMAPI00000000000';
const ME = '01HXMON0ME0000000000000000';

/** Local time on 2026-12-12 at `h:m`. */
export const at = (h: number, m: number) => new Date(2026, 11, 12, h, m).getTime();

const env = (id: string, name: string) => ({ id, name, variables: [] });
const ENVIRONMENTS = {
  environments: [env('01HXLOADENV00000000STAGING', 'Staging'), env('01HXLOADENV0000000000PROD0', 'Production')],
  globals: [],
  active: '01HXLOADENV00000000STAGING',
  revision: 1,
  local: {},
};

const saved = (id: string, name: string, target: string, path: string, spec: Record<string, string | null>) => ({
  id,
  workspace_id: WS,
  root: '/w',
  name,
  target: { kind: 'item' as const, id: target },
  target_path: path,
  spec,
});
const TESTS = [
  saved(SPIKE, 'Checkout spike', ORDERS, 'team-api/orders', { vus: '50', rps: '200', duration: '2m', ramp_up: '30s', environment: 'Staging' }),
  saved('01HXLOAD0000000000000SOAK0', 'Login soak', LOGIN, 'auth/login.req.yaml', {
    vus: '20',
    rps: '',
    duration: '10m',
    ramp_up: '1m',
    environment: null,
  }),
];

const TREE: WorkspaceTree_Serialize = {
  root: '/w',
  name: 'Team API',
  read_only: false,
  nodes: [
    {
      id: TEAM,
      kind: 'Collection',
      name: 'Team API',
      method: null,
      url: null,
      request_kind: null,
      children: [
        { id: ORDERS, kind: 'Folder', name: 'Orders', method: null, url: null, request_kind: null, children: [] },
      ],
    },
    {
      id: '01HXMON0AUTH00000000000000',
      kind: 'Collection',
      name: 'Auth',
      method: null,
      url: null,
      request_kind: null,
      children: [{ id: ME, kind: 'Request', name: 'Me', method: 'GET', url: '{{baseUrl}}/me', request_kind: 'http', children: [] }],
    },
  ],
};

const last = (monitor: string, target: string, environment: string, h: number, m: number, passed: boolean): RunRecordSummary_Serialize => ({
  id: `${monitor.slice(0, 20)}RUN000`,
  workspace_id: WS,
  kind: 'collection',
  source: 'monitor',
  monitor_id: monitor,
  target_name: target,
  environment_name: environment,
  started_unix_ms: at(h, m),
  duration_us: 1_200_000,
  outcome: passed ? 'passed' : 'failed',
  passed: passed ? 1 : 0,
  failed: passed ? 0 : 1,
  errors: 0,
});

const monitor = (id: string, name: string, target: string, path: string, environment: string, schedule: MonitorStatus_Serialize['monitor']['schedule']) => ({
  id,
  workspace_id: WS,
  root: '/w',
  name,
  target: { kind: 'item' as const, id: target },
  target_path: path,
  environment,
  schedule,
  notify: true,
  enabled: true,
  mute_until_ms: null,
});

const NIGHTLY = '01HXMON0NIGHTLY00000000000';
export const HEALTH = '01HXMON0HEALTH000000000000';
const MONITORS: MonitorStatus_Serialize[] = [
  {
    monitor: monitor(NIGHTLY, 'Nightly smoke', TEAM, 'team-api', 'Staging', { kind: 'cron', expr: '0 2 * * *' }),
    target_label: 'Team API',
    last: last(NIGHTLY, 'Team API', 'Staging', 2, 0, true),
    next_unix_ms: at(2, 0) + 86_400_000,
  },
  {
    monitor: monitor(HEALTH, 'Health check', ME, 'auth/me.req.yaml', 'Production', { kind: 'interval', minutes: 15 }),
    target_label: 'Auth › Me',
    last: last(HEALTH, 'Auth › Me', 'Production', 23, 0, false),
    next_unix_ms: at(23, 30),
  },
];

/** The artboard's lines: x 40…790 spans the 2 minutes, y 220 - ms / 5 (1 s at y 20). */
const XS = [40, 120, 200, 280, 360, 440, 520, 600, 680, 790];
const P50 = [196, 192, 188, 186, 184, 182, 183, 184, 183, 184];
const P95 = [186, 170, 150, 140, 128, 120, 126, 132, 135, 136];
const P99 = [176, 140, 96, 70, 52, 44, 60, 78, 84, 90];
const us = (y: number) => (220 - y) * 5 * 1000;
const BUCKETS: LoadBucket[] = XS.map((x, i) => ({
  at_ms: (x - 40) * 160,
  width_ms: 1000,
  requests: 196,
  errors: 1,
  dropped: 0,
  vus: 50,
  p50_us: us(P50[i]),
  p95_us: us(P95[i]),
  p99_us: us(P99[i]),
  status_2xx: 195,
  status_3xx: 0,
  status_4xx: 0,
  status_5xx: 1,
}));

const FINISHED_AT = new Date(2026, 11, 12, 23, 15, 4).getTime();
const AXIS = {
  y_max: 1000,
  y_ticks: [1000, 750, 500, 250],
  x_ticks: ['0:00', '0:30', '1:00', '1:30', '2:00'].map((label, i) => ({ at_ms: i * 30_000, label })),
};
const REPORT: LoadReport_Serialize = {
  target: { kind: 'folder', id: ORDERS, name: 'Orders' },
  environment: 'Staging',
  config: { vus: 50, rps: 200, duration_ms: 120_000, ramp_up_ms: 30_000, no_limits: false },
  requests: [{ id: LOGIN, name: 'List orders', method: 'GET', url: '{{baseUrl}}/orders' }],
  started_unix_ms: FINISHED_AT - 120_000,
  finished_unix_ms: FINISHED_AT,
  elapsed_ms: 120_000,
  totals: {
    requests: 23_520,
    errors: 94,
    dropped: 0,
    checks_passed: 23_426,
    checks_failed: 94,
    error_rate: 0.4,
    rps: 196.2,
    min_us: 41_000,
    p50_us: 120_400,
    p95_us: 409_600,
    p99_us: 880_200,
    max_us: 1_204_000,
  },
  connect_p50_us: 900,
  tls_p50_us: 0,
  buckets: BUCKETS,
  errors_by_code: [],
  thresholds: [],
  warnings: [],
  axis: AXIS,
  cancelled: false,
  error: null,
};

/** Mounts the window with the mockup's data, `extra` on top, and its finished run of `Checkout spike`. */
export async function loadTestWindow(ctx: FixtureContext, extra: FixtureHandlers = {}): Promise<void> {
  let runId = '';
  ctx.mockIpc({
    env_list: () => ENVIRONMENTS,
    workspace_dirty: () => [],
    workspace_tree: () => TREE,
    load_check: () => ({
      target: { kind: 'folder', id: ORDERS, name: 'Orders' },
      requests: [],
      warnings: [{ code: 'load.remote_target', args: { host: 'staging.example.com' }, message: 'remote' }],
    }),
    load_start: ({ runId: id }: { runId: string }) => {
      runId = id;
      return null;
    },
    load_cancel: () => true,
    load_report_list: () => [{ name: 'run-2026-12-08.html', modified_unix_ms: at(9, 0) - 4 * 86_400_000, size: 48_213 }],
    load_test_list: () => TESTS,
    monitor_list: () => MONITORS,
    run_history_list: () => [],
    ...extra,
  });
  ctx.mount(LoadTestWindow, {});
  await shown(`[data-testid="loadtest-sidebar-monitors"] .row`);
  loadtest.choose(SPIKE);
  await startLoad();
  await emitEvent(`load://${runId}`, { Completed: REPORT });
  await shown('[data-testid="loadtest-chart"]');
  // The setup check is debounced: the warning shows once it answered.
  await shown('[data-testid="loadtest-remote"]');
}

export default {
  root: 'loadtest-chart',
  setup: loadTestWindow,
} satisfies FixtureScreenModule;
