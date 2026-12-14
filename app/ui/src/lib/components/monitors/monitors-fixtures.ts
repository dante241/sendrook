// Sample data of the Monitors section for its tests: `Nightly smoke` (cron, last run passed) and
// `Health check` (every 15 min, last run failed at 23:00) of the artboard, a monitor that never ran,
// recorded runs of `Health check` and a backend double over the load test window's. Data and DOM
// helpers only.

import { FluentBundle, FluentResource } from '@fluent/bundle';
import { render, waitFor } from '@testing-library/svelte';
import { expect } from 'vitest';
import type {
  MonitorStatus_Serialize,
  RunRecordReport_Serialize,
  RunRecordSummary_Serialize,
  RunRecord_Serialize,
  WorkspaceTree_Serialize,
} from '../../bindings';
import { mockCommands } from '../../../test/ipc-mock';
import LoadTestWindow from '../../../LoadTestWindow.svelte';
import { backend, loadHandlers, loadReport } from '../loadtest/loadtest-fixtures';

type Handler = (args: any) => unknown;

export const WS = '01HXMON0WS0000000000000000';
export const TEAM = '01HXMON0TEAMAPI00000000000';
export const ADMIN = '01HXMON0ADMIN0000000000000';
export const USERS = '01HXMON0USERS0000000000000';
export const ME = '01HXMON0ME0000000000000000';
export const NIGHTLY = '01HXMON0NIGHTLY00000000000';
export const HEALTH = '01HXMON0HEALTH000000000000';
export const PROBE = '01HXMON0PROBE0000000000000';
export const RUN_FAILED = '01HXMON0RUNFAILED000000000';
export const RUN_PASSED = '01HXMON0RUNPASSED000000000';

/** Local time today (2026-12-12) at `h:m`. */
export const at = (h: number, m: number) => new Date(2026, 11, 12, h, m).getTime();

export const TREE: WorkspaceTree_Serialize = {
  root: '/w',
  name: 'ops-api',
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
        {
          id: ADMIN,
          kind: 'Folder',
          name: 'Admin',
          method: null,
          url: null,
          request_kind: null,
          children: [{ id: USERS, kind: 'Request', name: 'List users', method: 'GET', url: '{{baseUrl}}/users', request_kind: 'http', children: [] }],
        },
      ],
    },
    {
      id: '01HXMON0AUTH00000000000000',
      kind: 'Collection',
      name: 'Auth',
      method: null,
      url: null,
      request_kind: null,
      children: [{ id: ME, kind: 'Request', name: 'Me', method: 'GET', url: '{{baseUrl}}/status/500', request_kind: 'http', children: [] }],
    },
  ],
};

export function summary(patch: Partial<RunRecordSummary_Serialize> = {}): RunRecordSummary_Serialize {
  return {
    id: RUN_FAILED,
    workspace_id: WS,
    kind: 'collection',
    source: 'monitor',
    monitor_id: HEALTH,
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

const monitor = (id: string, name: string, target: string, path: string, env: string, schedule: any) => ({
  id,
  workspace_id: WS,
  root: '/w',
  name,
  target: { kind: 'item' as const, id: target },
  target_path: path,
  environment: env,
  schedule,
  notify: true,
  enabled: true,
  mute_until_ms: null,
});

export const NIGHTLY_STATUS: MonitorStatus_Serialize = {
  monitor: monitor(NIGHTLY, 'Nightly smoke', TEAM, 'team-api', 'Staging', { kind: 'cron', expr: '0 2 * * *' }),
  target_label: 'Team API',
  last: summary({ id: RUN_PASSED, monitor_id: NIGHTLY, target_name: 'Team API', environment_name: 'Staging', started_unix_ms: at(2, 0), outcome: 'passed', passed: 1, failed: 0 }),
  next_unix_ms: at(2, 0) + 86_400_000,
};

export const HEALTH_STATUS: MonitorStatus_Serialize = {
  monitor: monitor(HEALTH, 'Health check', ME, 'auth/me.req.yaml', 'Production', { kind: 'interval', minutes: 15 }),
  target_label: 'Auth › Me',
  last: summary(),
  next_unix_ms: at(23, 30),
};

/** Never ran: no last run. */
export const PROBE_STATUS: MonitorStatus_Serialize = {
  monitor: monitor(PROBE, 'Login probe', ME, 'auth/me.req.yaml', 'Staging', { kind: 'interval', minutes: 5 }),
  target_label: 'Auth › Me',
  last: null,
  next_unix_ms: at(23, 5),
};

/** Recorded runs of `Health check`, newest first: failed at 23:00 in 1.2 s, passed at 22:45 in 850 ms. */
export const HEALTH_RUNS: RunRecordSummary_Serialize[] = [
  summary(),
  summary({ id: RUN_PASSED, started_unix_ms: at(22, 45), duration_us: 850_000, outcome: 'passed', passed: 1, failed: 0 }),
];

/** The failed run of `Health check`: `Me` answered 500, its assertion failed; `Whoami` passed; 7 tests passed, 4 failed. */
export function collectionRecord(): RunRecord_Serialize {
  const test = (name: string, passed: boolean) => ({
    name,
    passed,
    error: passed ? null : 'engine text',
    source: 'assertion' as const,
    owner: ME,
    elapsed_us: 10,
    ...(passed ? {} : { reason: { code: 'assert.mismatch', args: { op: 'eq', expected: '200', actual: '500' }, message: 'engine text' } }),
  });
  const item = (name: string, status: number, passed: boolean) => ({
    request_id: ME,
    name,
    path: `Auth / ${name}`,
    method: 'GET',
    url: 'http://127.0.0.1/status',
    status,
    reason: null,
    elapsed_us: 40_000,
    outcome: passed ? ('passed' as const) : ('failed' as const),
    response_headers: [],
    timing: null,
    tests: [test('Status eq 200', passed)],
    warnings: [],
    script_logs: [],
    sent: null,
    error: null,
  });
  return {
    summary: summary({ passed: 7, failed: 4 }),
    report: {
      kind: 'collection',
      report: {
        target: { kind: 'request', id: ME, name: 'Me' },
        environment: 'Production',
        iteration_count: 1,
        data_file: null,
        data_rows: 0,
        delay_ms: 0,
        stop_on_failure: false,
        request_ids: [ME],
        started_unix_ms: at(23, 0),
        finished_unix_ms: at(23, 0) + 1200,
        duration_us: 1_200_000,
        iterations: [{ index: 0, data: {}, duration_us: 1_200_000, items: [item('Me', 500, false), item('Whoami', 200, true)] }],
        totals: { requests: 2, passed: 1, failed: 1, errors: 0, skipped: 0, tests: 11, tests_passed: 7, tests_failed: 4 },
        cancelled: false,
        stopped: false,
        error: null,
      },
    },
    error: null,
  };
}

/** The failed run of `Health check` where 3 requests could not be sent: 7 tests passed, 4 failed, 3 errors. */
export function erroredCollectionRecord(): RunRecord_Serialize {
  const record = collectionRecord();
  const report = (record.report as Extract<RunRecordReport_Serialize, { kind: 'collection' }>).report;
  return {
    ...record,
    summary: { ...record.summary, errors: 3 },
    report: { kind: 'collection', report: { ...report, totals: { ...report.totals, errors: 3 } } },
  };
}

/** A run that could not start: the workspace is not trusted. */
export function errorRecord(): RunRecord_Serialize {
  return {
    summary: summary({ outcome: 'error', failed: 0, errors: 1 }),
    report: null,
    error: { code: 'workspace.trust_required', args: { name: 'ops-api', total: '1', commands: '0' }, message: 'engine text' },
  };
}

/** A recorded load run with the artboard's totals. */
export function loadRecord(): RunRecord_Serialize {
  return {
    summary: summary({ kind: 'load', source: 'load', monitor_id: null, outcome: 'passed' }),
    report: { kind: 'load', report: loadReport() },
    error: null,
  };
}

export interface MonitorBackend {
  monitors: MonitorStatus_Serialize[];
  runs: RunRecordSummary_Serialize[];
  record: RunRecord_Serialize;
}

export const monitorBackend = (patch: Partial<MonitorBackend> = {}): MonitorBackend => ({
  monitors: [structuredClone(NIGHTLY_STATUS), structuredClone(HEALTH_STATUS)],
  runs: structuredClone(HEALTH_RUNS),
  record: collectionRecord(),
  ...patch,
});

/** Backend of the load test window with the monitor commands over `b`, `extra` on top. */
export function monitorHandlers(b: MonitorBackend, extra: Record<string, Handler> = {}, language: 'en' | 'vi' = 'en') {
  return loadHandlers(
    backend(),
    {
      workspace_tree: () => TREE,
      monitor_list: () => b.monitors,
      monitor_save: ({ monitor }) => monitor,
      monitor_delete: () => null,
      monitor_mute: () => null,
      monitor_show_run: () => 'loadtest-1',
      run_history_list: () => b.runs,
      run_history_get: () => b.record,
      ...extra,
    },
    language,
  );
}

const ftl = import.meta.glob('../../../../../../locales/*/*.ftl', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;

/** Messages of `locales/<lang>/<file>.ftl` as id → formatted value (arguments left as placeholders). */
export function ftlMessages(lang: 'en' | 'vi', file: string): Record<string, string> {
  const path = Object.keys(ftl).find((p) => p.endsWith(`/locales/${lang}/${file}.ftl`));
  expect(path, `locales/${lang}/${file}.ftl`).toBeDefined();
  const resource = new FluentResource(ftl[path!]);
  const bundle = new FluentBundle(lang, { useIsolating: false });
  bundle.addResource(resource);
  return Object.fromEntries(
    resource.body.flatMap((m) => {
      const msg = bundle.getMessage(m.id);
      return msg?.value ? [[m.id, bundle.formatPattern(msg.value, {}, [])]] : [];
    }),
  );
}

/** Message `id` of `locales/<lang>/<file>.ftl` formatted with `args`. */
export function ftlFormat(lang: 'en' | 'vi', file: string, id: string, args: Record<string, string | number> = {}): string {
  const path = Object.keys(ftl).find((p) => p.endsWith(`/locales/${lang}/${file}.ftl`))!;
  const bundle = new FluentBundle(lang, { useIsolating: false });
  bundle.addResource(new FluentResource(ftl[path]));
  const msg = bundle.getMessage(id);
  expect(msg?.value, `${lang}/${file}.ftl ${id}`).toBeTruthy();
  return bundle.formatPattern(msg!.value!, args);
}

export const byId = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
export const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

/** The `table.tbl` of the Monitors section. */
export function monitorTable(): HTMLTableElement {
  const el = byId('monitor-table')!;
  return (el.matches('table') ? el : el.querySelector('table'))! as HTMLTableElement;
}

/** The body row of the Monitors table whose first cell is `name`. */
export const rowOf = (name: string) =>
  Array.from(monitorTable().tBodies[0].rows).find((r) => text(r.cells[0]) === name)!;

/** Boots the load test window on `section` (`?view=loadtest&section=monitors` by default). */
export async function openMonitors(
  b: MonitorBackend = monitorBackend(),
  extra: Record<string, Handler> = {},
  language: 'en' | 'vi' = 'en',
  section: 'load' | 'monitors' = 'monitors',
) {
  mockCommands(monitorHandlers(b, extra, language) as never);
  window.history.replaceState(null, '', `/?view=loadtest&section=${section}`);
  render(LoadTestWindow);
  await waitFor(() => expect(byId(section === 'monitors' ? 'monitor-new' : 'loadtest-start')).not.toBeNull());
}
