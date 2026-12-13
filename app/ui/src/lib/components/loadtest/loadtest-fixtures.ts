// Sample data of the load test window for its tests: the folder `Orders` as target, three
// environments (Staging chosen, Remote not on this machine), the saved tests `Checkout spike` and
// `Login soak`, the artboard's finished run and a backend double. Data and DOM helpers only.

import { render, waitFor } from "@testing-library/svelte";
import { expect } from "vitest";
import type {
  ChartAxis,
  LoadBucket,
  LoadProgress_Serialize,
  LoadReport_Serialize,
  LoadTotals,
  SavedLoadTest_Serialize,
} from "../../bindings";
import { userSettings } from "../../../test/app-backend";
import { calls, emitEvent, mockCommands } from "../../../test/ipc-mock";
import LoadTestWindow from "../../../LoadTestWindow.svelte";

export const ORDERS = "01HXLOAD00000000000000ORDR";
export const LOGIN = "01HXLOAD00000000000000LGIN";
export const SPIKE = "01HXLOAD000000000000SPIKE0";
export const SOAK = "01HXLOAD0000000000000SOAK0";
export const STAGING = "01HXLOADENV00000000STAGING";
export const PROD = "01HXLOADENV0000000000PROD0";
export const REMOTE = "01HXLOADENV00000000REMOTE0";

export function envSnapshot(active: string | null = STAGING) {
  const env = (id: string, name: string) => ({ id, name, variables: [] });
  return {
    environments: [
      env(STAGING, "Staging"),
      env(PROD, "Production"),
      env(REMOTE, "Remote"),
    ],
    globals: [],
    active,
    revision: 1,
    local: {},
  };
}

const saved = (
  id: string,
  name: string,
  target: string,
  path: string,
  spec: SavedLoadTest_Serialize["spec"],
) => ({
  id,
  workspace_id: "01HXLOADWS0000000000000000",
  root: "/w",
  name,
  target: { kind: "item" as const, id: target },
  target_path: path,
  spec,
});

export const SPIKE_TEST: SavedLoadTest_Serialize = saved(
  SPIKE,
  "Checkout spike",
  ORDERS,
  "team-api/orders",
  {
    vus: "50",
    rps: "200",
    duration: "2m",
    ramp_up: "30s",
    environment: "Staging",
  },
);
export const SOAK_TEST: SavedLoadTest_Serialize = saved(
  SOAK,
  "Login soak",
  LOGIN,
  "auth/login.req.yaml",
  {
    vus: "20",
    rps: "",
    duration: "10m",
    ramp_up: "1m",
    environment: null,
  },
);

/** Axis of a 2 minute test: 1 s at the top, a tick every 30 s. */
export const AXIS: ChartAxis = {
  y_max: 1000,
  y_ticks: [1000, 750, 500, 250],
  x_ticks: ["0:00", "0:30", "1:00", "1:30", "2:00"].map((label, i) => ({
    at_ms: i * 30_000,
    label,
  })),
};

/** The artboard's totals: p50 120 ms, p95 410 ms, p99 880 ms, 196 /s, 0.4% errors. */
export const TOTALS: LoadTotals = {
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
};

export function bucket(
  atMs: number,
  p50Ms = 180,
  p95Ms = 400,
  p99Ms = 850,
): LoadBucket {
  return {
    at_ms: atMs,
    width_ms: 1000,
    requests: 196,
    errors: 1,
    dropped: 0,
    vus: 50,
    p50_us: p50Ms * 1000,
    p95_us: p95Ms * 1000,
    p99_us: p99Ms * 1000,
    status_2xx: 195,
    status_3xx: 0,
    status_4xx: 0,
    status_5xx: 1,
  };
}

/** Finished at 23:15 local time. */
export const FINISHED_AT = new Date(2026, 11, 12, 23, 15, 4).getTime();

/** The finished run of `Checkout spike` on folder `Orders` with Staging; `patch` overrides any field. */
export function loadReport(
  patch: Partial<LoadReport_Serialize> = {},
): LoadReport_Serialize {
  return {
    target: { kind: "folder", id: ORDERS, name: "Orders" },
    environment: "Staging",
    config: {
      vus: 50,
      rps: 200,
      duration_ms: 120_000,
      ramp_up_ms: 30_000,
      no_limits: false,
    },
    requests: [
      {
        id: LOGIN,
        name: "List orders",
        method: "GET",
        url: "{{baseUrl}}/orders",
      },
    ],
    started_unix_ms: FINISHED_AT - 120_000,
    finished_unix_ms: FINISHED_AT,
    elapsed_ms: 120_000,
    totals: TOTALS,
    connect_p50_us: 900,
    tls_p50_us: 0,
    buckets: Array.from({ length: 10 }, (_, i) => bucket(i * 12_000)),
    errors_by_code: [],
    thresholds: [],
    warnings: [],
    axis: AXIS,
    cancelled: false,
    error: null,
    ...patch,
  };
}

export const tick = (atMs: number): LoadProgress_Serialize => ({
  Event: { event: { kind: "tick", ...bucket(atMs) }, axis: AXIS },
});
export const completed = (
  report: LoadReport_Serialize,
): LoadProgress_Serialize => ({ Completed: report });

// ---------------------------------------------------------------- backend double

type Handler = (args: any) => unknown;

export interface LoadBackend {
  tests: SavedLoadTest_Serialize[];
  env: ReturnType<typeof envSnapshot>;
}

export const backend = (patch: Partial<LoadBackend> = {}): LoadBackend => ({
  tests: [structuredClone(SPIKE_TEST), structuredClone(SOAK_TEST)],
  env: envSnapshot(),
  ...patch,
});

const plan = {
  target: { kind: "folder", id: ORDERS, name: "Orders" },
  requests: [],
  warnings: [],
};

/** Backend of the load test window over `b`, with `extra` handlers on top. */
export function loadHandlers(
  b: LoadBackend,
  extra: Record<string, Handler> = {},
  language: "en" | "vi" = "en",
): Record<string, Handler> {
  return {
    app_info: () => ({
      version: "0",
      system_locale: "en-US",
      settings_path: "/s",
      data_dir: "/d",
      data_dir_warnings: [],
      history_error: null,
      startup_ms: 1,
      settings_error: null,
      platform: "macos",
      appearance: null,
    }),
    settings_get: () => ({ settings: userSettings(language), revision: 0 }),
    "plugin:window|show": () => null,
    env_list: () => b.env,
    workspace_dirty: () => [],
    load_check: () => plan,
    load_start: () => null,
    load_cancel: () => true,
    load_report_name: ({ kind }) => `orders-load-20261212-231504.${kind}`,
    load_export: ({ kind, path }) =>
      path ?? `/w/sendrook-reports/orders-load-20261212-231504.${kind}`,
    load_report_list: () => [],
    load_report_open: () => null,
    load_test_list: () => b.tests,
    load_test_save: ({ test }) => test,
    load_test_delete: ({ id }) => (
      (b.tests = b.tests.filter((t) => t.id !== id)),
      null
    ),
    monitor_list: () => [],
    run_history_list: () => [],
    ...extra,
  };
}

// ---------------------------------------------------------------- DOM helpers

export const byId = (id: string) =>
  document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
export const all = (id: string) =>
  Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
export const text = (el: Element | null) =>
  (el?.textContent ?? "").replace(/\s+/g, " ").trim();
export const field = (name: "vus" | "rps" | "duration" | "ramp_up") =>
  byId(`loadtest-field-${name}`) as HTMLInputElement;
export const settle = (ms = 40) => new Promise((r) => setTimeout(r, ms));

/** Boots the window on `?view=loadtest&section=load&target=item:<Orders>` and waits for the setup bar. */
export async function openWindow(
  b: LoadBackend = backend(),
  extra: Record<string, Handler> = {},
  language: "en" | "vi" = "en",
) {
  mockCommands(loadHandlers(b, extra, language) as never);
  window.history.replaceState(
    null,
    "",
    `/?view=loadtest&section=load&target=item:${ORDERS}`,
  );
  render(LoadTestWindow);
  await waitFor(() => expect(byId("loadtest-start")).not.toBeNull());
  await waitFor(() => expect(field("vus")).not.toBeNull());
}

/** Clicks Start; returns the `run_id` of the new `load_start` call. */
export async function start(
  click: (el: HTMLElement) => Promise<unknown>,
): Promise<string> {
  const before = calls("load_start").length;
  await click(byId("loadtest-start")!);
  await waitFor(() => expect(calls("load_start")).toHaveLength(before + 1));
  return (calls("load_start").at(-1) as { runId: string }).runId;
}

export const send = (runId: string, progress: unknown) =>
  emitEvent(`load://${runId}`, progress);
