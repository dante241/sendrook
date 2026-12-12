// Sample data of the runner window for its tests: the workspace `Team API` (five requests, three
// environments with Staging chosen) and a backend double for the runner window. Data only.

import type { RunPlan, RunPlanItem } from '../../bindings';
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

