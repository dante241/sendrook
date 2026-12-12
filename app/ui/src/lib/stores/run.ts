// The runner window's state: its target, the requests `run_plan` lists for it, the user's order and
// unticked rows (kept for the window's life only), the run setup and the drafts among the listed
// requests. A reload of the plan keeps the user's order and ticks: new requests join at the end,
// ticked, and removed ones drop out.

import { derived, get, writable } from 'svelte/store';
import type { EnvironmentSnapshot_Serialize, Id, RunDataPreview, RunPlanItem, RunTarget } from '../bindings';
import type { CiInput } from '../components/runner/ci-hint';
import { errorInfo, ipc } from '../ipc';
import { notify } from './notify';

/** The `none` choice of the Environment pop-up; any other value is an environment id. */
export const NO_ENV = 'none';

export interface RunData {
  /** Path the user picked. */
  path: string;
  /** The same path relative to the workspace root when inside it, for the CI line. */
  file: string;
  preview: RunDataPreview;
}

export interface RunState {
  target: RunTarget;
  /** `RunPlan.target_path`: the target on disk relative to the workspace root. */
  targetPath: string;
  /** Requests of the target in tree order. */
  items: RunPlanItem[];
  /** The user's order of `items`. */
  order: Id[];
  /** Unticked requests: left out of the run. */
  excluded: Id[];
  /** Listed requests with an unsaved draft. */
  dirty: Id[];
  environments: { id: Id; name: string }[];
  environment: string;
  iterations: string;
  delay: string;
  data: RunData | null;
  stopOnFailure: boolean;
  /** A run is going: a new target waits for the user's confirmation. */
  running: boolean;
  /** A target asked for while running, waiting for the user's answer. */
  pendingTarget: RunTarget | null;
  loaded: boolean;
}

function initial(target: RunTarget): RunState {
  return {
    target,
    targetPath: '.',
    items: [],
    order: [],
    excluded: [],
    dirty: [],
    environments: [],
    environment: NO_ENV,
    iterations: '1',
    delay: '0',
    data: null,
    stopOnFailure: false,
    running: false,
    pendingTarget: null,
    loaded: false,
  };
}

/** The `target` URL parameter of the runner window: `workspace` or `item:<id>`. */
export function parseTarget(param: string | null): RunTarget {
  return param?.startsWith('item:') ? { kind: 'item', id: param.slice(5) } : { kind: 'workspace' };
}

/** A whole number at least `min` written in `text`, or null. */
export function wholeAtLeast(text: string, min: number): number | null {
  const s = text.trim();
  if (!/^-?\d+$/.test(s)) return null;
  const n = Number(s);
  return Number.isSafeInteger(n) && n >= min ? n : null;
}

const store = writable<RunState>(initial({ kind: 'workspace' }));
/** Bumped by every plan load, so an older answer arriving late is dropped. */
let gen = 0;

/** The user's order kept over `items`: ids gone are dropped, new ones appended in tree order. */
function keepOrder(order: Id[], items: RunPlanItem[]): Id[] {
  const listed = new Set(items.map((i) => i.id));
  const kept = order.filter((id) => listed.has(id));
  const known = new Set(kept);
  return [...kept, ...items.filter((i) => !known.has(i.id)).map((i) => i.id)];
}

async function loadPlan(fresh: boolean): Promise<void> {
  const current = ++gen;
  const { target } = get(store);
  try {
    const [plan, dirty] = await Promise.all([ipc.call('run_plan', { target }), ipc.call('workspace_dirty')]);
    if (current !== gen) return;
    store.update((s) => {
      const order = keepOrder(fresh ? [] : s.order, plan.items);
      const listed = new Set(order);
      return {
        ...s,
        targetPath: plan.target_path,
        items: plan.items,
        order,
        excluded: fresh ? [] : s.excluded.filter((id) => listed.has(id)),
        dirty: dirty.filter((id) => listed.has(id)),
        loaded: true,
      };
    });
  } catch (e) {
    if (current === gen) notify.error(errorInfo(e));
  }
}

async function loadEnvironments(first: boolean): Promise<void> {
  try {
    const snap = (await ipc.call('env_list')) as EnvironmentSnapshot_Serialize;
    store.update((s) => {
      const environments = snap.environments.map((e) => ({ id: e.id, name: e.name }));
      const still = s.environment !== NO_ENV && environments.some((e) => e.id === s.environment);
      const environment = first ? (snap.active ?? NO_ENV) : still ? s.environment : NO_ENV;
      return { ...s, environments, environment };
    });
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

async function switchTo(target: RunTarget): Promise<void> {
  store.update((s) => ({ ...s, target, pendingTarget: null }));
  await loadPlan(true);
}

/** The run state with its derived views: the requests to send in order and the CI line's input. */
export const run = {
  subscribe: store.subscribe,

  /** Starts over on `target`: the plan, the drafts and the environments. */
  async open(target: RunTarget): Promise<void> {
    gen++;
    store.set(initial(target));
    await Promise.all([loadPlan(true), loadEnvironments(true)]);
  },

  /** The workspace changed: reloads the plan keeping the user's order and ticks. */
  async refresh(): Promise<void> {
    await Promise.all([loadPlan(false), loadEnvironments(false)]);
  },

  /** `runner://target`: switches at once when idle, else asks first. */
  async retarget(target: RunTarget): Promise<void> {
    if (get(store).running) store.update((s) => ({ ...s, pendingTarget: target }));
    else await switchTo(target);
  },

  /** Answer to the retarget question: stops the run and switches, or keeps everything. */
  async answerRetarget(yes: boolean): Promise<void> {
    const target = get(store).pendingTarget;
    if (!target) return;
    if (!yes) return store.update((s) => ({ ...s, pendingTarget: null }));
    try {
      await ipc.call('run_cancel');
    } catch (e) {
      notify.error(errorInfo(e));
    }
    store.update((s) => ({ ...s, running: false }));
    await switchTo(target);
  },

  toggle(id: Id, included: boolean): void {
    store.update((s) => ({ ...s, excluded: included ? s.excluded.filter((x) => x !== id) : [...s.excluded, id] }));
  },

  /** Moves the row at `from` to index `to` of the order. */
  move(from: number, to: number): void {
    store.update((s) => {
      if (from === to || to < 0 || to >= s.order.length) return s;
      const order = [...s.order];
      const [id] = order.splice(from, 1);
      order.splice(to, 0, id!);
      return { ...s, order };
    });
  },

  set<K extends 'environment' | 'iterations' | 'delay' | 'stopOnFailure'>(key: K, value: RunState[K]): void {
    store.update((s) => ({ ...s, [key]: value }));
  },

  /** Reads the data file at `path`; an unreadable one shows its error card and leaves the run without data. */
  async loadData(path: string): Promise<void> {
    try {
      const preview = await ipc.call('run_data_load', { path });
      const file = await ipc.call('workspace_relative_path', { path }).catch(() => path);
      store.update((s) => ({ ...s, data: { path, file, preview } }));
    } catch (e) {
      store.update((s) => ({ ...s, data: null }));
      notify.error(errorInfo(e));
    }
  },

  clearData(): void {
    store.update((s) => ({ ...s, data: null }));
  },

  /** Saves every listed draft, then reads the drafts again. */
  async saveAll(): Promise<void> {
    for (const id of get(store).dirty) {
      try {
        await ipc.call('request_save', { id });
      } catch (e) {
        notify.error(errorInfo(e));
      }
    }
    try {
      const dirty = await ipc.call('workspace_dirty');
      store.update((s) => ({ ...s, dirty: dirty.filter((id) => s.order.includes(id)) }));
    } catch (e) {
      notify.error(errorInfo(e));
    }
  },
};

/** Ticked requests in the user's order: what the run sends. */
export const runRequests = derived(store, (s) => s.order.filter((id) => !s.excluded.includes(id)));

/** The run sends a different set or order than the whole target in tree order (the CLI's run). */
export const runIsSubset = derived([store, runRequests], ([s, ids]) => {
  const tree = s.items.map((i) => i.id);
  return ids.length !== tree.length || ids.some((id, i) => id !== tree[i]);
});

/** Input of the "Same run in CI" line; an invalid number counts as its default. */
export const runCiInput = derived(store, (s): CiInput => ({
  target_path: s.targetPath,
  environment: s.environments.find((e) => e.id === s.environment)?.name ?? null,
  iterations: wholeAtLeast(s.iterations, 1) ?? 1,
  delay_ms: wholeAtLeast(s.delay, 0) ?? 0,
  data_file: s.data?.file ?? null,
  stop_on_failure: s.stopOnFailure,
}));
