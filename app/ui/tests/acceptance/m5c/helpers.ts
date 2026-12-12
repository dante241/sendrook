// Helpers of the runner / assertion / trusted-workspaces acceptance files: a runner window booted
// through the real entry (`?view=runner&target=item:<id>`, label `runner-<ULID>`) over a mocked IPC
// world (`run_plan`, `env_list`, `workspace_dirty`, `run_*`, `window_*`), `RunReport` / `RunProgress`
// builders, and Fluent key lookups. Everything goes through `data-testid`, ARIA and the mocked IPC.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { mockWindows } from '@tauri-apps/api/mocks';
import { expect } from 'vitest';
import { appInfo, byTestId, envSnapshot, environment, errorInfo, one, userSettings, type Json } from '../harness';
import { bootEntry, find, load, settle, text } from '../m4r/helpers';
import { census, trustRequired } from '../m5a/helpers';

export { trustRequired };

export const RUNNER = 'runner-01HXACCEPTRUNNER00000000001';

/** Ids of the runner fixture: collection `Shop` with folder `Orders` and four requests. */
export const R = {
  shop: '01HXACCEPTRUN000000000SHOP',
  orders: '01HXACCEPTRUN0000000ORDERS',
  list: '01HXACCEPTRUN00000000LIST1',
  get: '01HXACCEPTRUN000000000GET1',
  create: '01HXACCEPTRUN00000000CREAT',
  remove: '01HXACCEPTRUN00000000DEL01',
  added: '01HXACCEPTRUN00000000ADDED',
  staging: '01HXACCEPTRUN0000000STAGE1',
  prod: '01HXACCEPTRUN00000000PROD1',
};

export const PLAN_ITEMS: Json[] = [
  { id: R.list, name: 'List orders', method: 'GET', path: 'Shop / Orders / List orders' },
  { id: R.get, name: 'Get order', method: 'GET', path: 'Shop / Orders / Get order' },
  { id: R.create, name: 'Create order', method: 'POST', path: 'Shop / Orders / Create order' },
  { id: R.remove, name: 'Delete order', method: 'DELETE', path: 'Shop / Orders / Delete order' },
];

export function plan(patch: Json = {}): Json {
  return { target_path: 'collections/shop', items: PLAN_ITEMS, ...patch };
}

// ---------------------------------------------------------------- reports

export function result(name: string, passed: boolean, patch: Json = {}): Json {
  return { name, passed, error: null, source: 'assertion', owner: 'Shop / Orders', elapsed_us: 10, ...patch };
}

export function item(id: string, patch: Json = {}): Json {
  const p = PLAN_ITEMS.find((i) => i.id === id)!;
  return {
    request_id: id,
    name: p.name,
    path: p.path,
    method: p.method,
    url: `https://api.shop.test/orders/${p.name.split(' ')[0].toLowerCase()}`,
    status: 200,
    reason: 'OK',
    elapsed_us: 120_000,
    outcome: 'passed',
    response_headers: [],
    timing: null,
    tests: [result('Status == 200', true)],
    warnings: [],
    script_logs: [],
    sent: {
      method: p.method,
      url: 'https://api.shop.test/orders',
      version: 'HTTP/1.1',
      headers: [{ name: 'Authorization', value: 'Bearer ***', origin: 'Auth' }],
      body_size: 0,
    },
    error: null,
    ...patch,
  };
}

export function iteration(index: number, items: Json[], data: Record<string, string> = {}): Json {
  return { index, data, duration_us: 400_000, items };
}

export function totals(iterations: Json[], patch: Json = {}): Json {
  const items = iterations.flatMap((i) => i.items);
  const tests = items.flatMap((i: Json) => i.tests);
  return {
    requests: items.length,
    passed: items.filter((i: Json) => i.outcome === 'passed').length,
    failed: items.filter((i: Json) => i.outcome === 'failed').length,
    errors: items.filter((i: Json) => i.outcome === 'error').length,
    skipped: 0,
    tests: tests.length,
    tests_passed: tests.filter((t: Json) => t.passed).length,
    tests_failed: tests.filter((t: Json) => !t.passed).length,
    ...patch,
  };
}

export function report(iterations: Json[], patch: Json = {}): Json {
  return {
    target: { kind: 'collection', id: R.shop, name: 'Shop' },
    environment: 'Staging',
    iteration_count: iterations.length,
    data_file: null,
    data_rows: 0,
    delay_ms: 0,
    stop_on_failure: false,
    request_ids: PLAN_ITEMS.map((i) => i.id),
    started_unix_ms: Date.UTC(2026, 11, 13, 9, 41, 0),
    finished_unix_ms: Date.UTC(2026, 11, 13, 9, 41, 3),
    duration_us: 3_200_000,
    iterations,
    totals: totals(iterations),
    cancelled: false,
    stopped: false,
    error: null,
    ...patch,
  };
}

/** Two iterations of the four requests; `Get order` of iteration 2 fails its assertion. */
export function mixedReport(): Json {
  const fail = item(R.get, {
    status: 404,
    reason: 'Not Found',
    outcome: 'failed',
    tests: [
      result('Status == 200', false, {
        error: 'expected 200, got 404',
        reason: { code: 'assert.mismatch', args: { op: '==', expected: '200', actual: '404' }, message: 'expected 200, got 404' },
      }),
    ],
    script_logs: [{ level: 'log', text: 'order missing', elapsed_us: 5 }],
  });
  const all = PLAN_ITEMS.map((i) => item(i.id));
  return report([
    iteration(0, all, { order_id: '1' }),
    iteration(1, [all[0], fail, all[2], all[3]], { order_id: '2' }),
  ]);
}

// ---------------------------------------------------------------- world

export interface RunnerWorld {
  plan: Json;
  dirty: string[];
  env: Json;
  handlers: Record<string, (a: Json) => unknown>;
  lang: string;
}

export function runnerWorld(patch: Partial<RunnerWorld> = {}): RunnerWorld {
  return {
    plan: plan(),
    dirty: [],
    env: envSnapshot({
      environments: [environment(R.staging, 'Staging'), environment(R.prod, 'Production')],
      active: R.staging,
    }),
    handlers: {},
    lang: 'en',
    ...patch,
  };
}

/** The run ids the UI started, in order (`run_start` calls). */
export const started: string[] = [];

/** Boots the runner window on `Shop` with `w`'s IPC world; waits for `runner-window`. */
export async function bootRunner(patch: Partial<RunnerWorld> = {}, target = `item:${R.shop}`): Promise<RunnerWorld> {
  const w = runnerWorld(patch);
  started.length = 0;
  await bootEntry(`?view=runner&target=${target}`, async () => {
    const ipc = await load<Json>('test/ipc-mock.ts');
    mockWindows(RUNNER);
    ipc.mockCommands({
      app_info: () => appInfo(),
      settings_get: () => ({ settings: userSettings({ onboarding_seen: true, language: w.lang }), revision: 0 }),
      run_plan: () => w.plan,
      env_list: () => w.env,
      workspace_dirty: () => w.dirty,
      workspace_trust_get: () => ({ state: 'trusted', census: census(), origin: 'folder' }),
      workspace_trust_set: (a: Json) => ({ state: a.decision === 'trust' ? 'trusted' : 'denied', census: census(), origin: 'folder' }),
      request_save: (a: Json) => {
        w.dirty = w.dirty.filter((id) => id !== (a.id ?? a.request_id));
        return { request: {}, dirty: false, conflict: null };
      },
      run_data_load: () => ({ name: 'customers.csv', rows: 3 }),
      run_start: (a: Json) => {
        started.push(a.runId ?? a.run_id);
        return null;
      },
      run_cancel: () => true,
      run_report_name: (a: Json) => `shop-20261213-094103.${a.kind === 'junit' ? 'xml' : 'json'}`,
      run_export: (a: Json) => a.path ?? '/w/sendrook-reports/shop-20261213-094103.json',
      window_reveal_request: () => true,
      window_open: () => ({ label: 'workspace-01HXACCEPTWIN000000000000001', created: true }),
      window_run_command: () => null,
      window_close: () => null,
      workspace_relative_path: () => null,
      ...w.handlers,
    });
    ipc.setWindowLabel(RUNNER);
  });
  await find('runner-window', document, 5000);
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

/** Clicks Run and returns the `run_id` it started. */
export async function run(): Promise<string> {
  const before = started.length;
  await fireEvent.click(await find('runner-run'));
  await waitFor(() => expect(started.length).toBe(before + 1));
  return started[started.length - 1];
}

/** Delivers `events` then `Completed(report)` on `run://<id>`. */
export async function complete(id: string, rep: Json, events: Json[] = []): Promise<void> {
  for (const e of events) await emit(`run://${id}`, { Event: e });
  await emit(`run://${id}`, { Completed: rep });
}

/** Runs once and completes with `rep`. */
export async function ranWith(rep: Json): Promise<void> {
  const id = await run();
  await complete(id, rep);
  await find('runner-summary');
}

export const rows = (testid: string, root: ParentNode = document) => byTestId(testid, root as HTMLElement);

export function orderIds(): string[] {
  return rows('runner-order-row').map((r) => r.dataset.id!);
}

export function checkOf(row: HTMLElement): HTMLInputElement {
  const el = one('runner-order-check', row)!;
  return (el instanceof HTMLInputElement ? el : el.querySelector('input')) as HTMLInputElement;
}

export function inputOf(testid: string): HTMLInputElement {
  const el = one(testid)!;
  return (el instanceof HTMLInputElement ? el : el.querySelector('input')) as HTMLInputElement;
}

export async function typeInto(testid: string, value: string): Promise<void> {
  const input = inputOf(testid);
  await fireEvent.input(input, { target: { value } });
  await fireEvent.change(input, { target: { value } });
  await settle(30);
}

export function disabled(el: Element | null): boolean {
  return !!el && ((el as HTMLButtonElement).disabled || el.getAttribute('aria-disabled') === 'true');
}

/**
 * Drags `rows[from]` onto the top edge of `rows[to]` with HTML5 drag events, starting on the row's
 * `draggable` part (whole row when none). jsdom has no layout, so rows get stacked 40 px rects.
 */
export async function drag(rows: HTMLElement[], from: number, to: number): Promise<void> {
  const H = 40;
  rows.forEach((r, i) => {
    const rect = () => new DOMRect(0, i * H, 600, H);
    r.getBoundingClientRect = rect;
    r.querySelectorAll<HTMLElement>('*').forEach((c) => (c.getBoundingClientRect = rect));
  });
  const handle = rows[from].querySelector<HTMLElement>('[draggable="true"]') ?? rows[from];
  const target = rows[to];
  const data: Record<string, string> = {};
  const dataTransfer = {
    effectAllowed: 'all',
    dropEffect: 'move',
    types: [] as string[],
    setData: (k: string, v: string) => void (data[k] = v),
    getData: (k: string) => data[k] ?? '',
    setDragImage() {},
  };
  const end = { clientX: 8, clientY: to * H + 4, dataTransfer };
  await fireEvent.dragStart(handle, { clientX: 8, clientY: from * H + H / 2, dataTransfer });
  await fireEvent.dragEnter(target, end);
  await fireEvent.dragOver(target, end);
  await fireEvent.drop(target, end);
  await fireEvent.dragEnd(handle, end);
  await settle(30);
}

export { errorInfo, text };

// ---------------------------------------------------------------- Fluent

const ftl = import.meta.glob('../../../../../locales/*/*.ftl', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;

/** Message ids of `locales/<lang>/<file>` (every file when `file` is omitted). */
export function keys(lang: string, file?: string): string[] {
  return Object.entries(ftl)
    .filter(([p]) => p.includes(`/locales/${lang}/`) && (!file || p.endsWith(`/${file}`)))
    .flatMap(([, t]) => [...t.matchAll(/^([A-Za-z][\w-]*)\s*=/gm)].map((m) => m[1]));
}

export function hasFile(lang: string, file: string): boolean {
  return Object.keys(ftl).some((p) => p.endsWith(`/locales/${lang}/${file}`));
}

/** `id = value` lines (with continuation lines) of message `id` in `lang`. */
export function source(lang: string, id: string): string {
  for (const [p, t] of Object.entries(ftl)) {
    if (!p.includes(`/locales/${lang}/`)) continue;
    const lines = t.split('\n');
    const at = lines.findIndex((l) => l.split('=')[0].trim() === id);
    if (at < 0) continue;
    const rest = lines.slice(at + 1);
    const end = rest.findIndex((l) => !/^\s/.test(l) || l.trim() === '');
    return [lines[at], ...rest.slice(0, end < 0 ? rest.length : end)].join('\n');
  }
  return '';
}
