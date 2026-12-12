// The runner window's state: its target, the requests `run_plan` lists for it, the user's order and
// unticked rows (kept for the window's life only), the run setup and the drafts among the listed
// requests. A reload of the plan keeps the user's order and ticks: new requests join at the end,
// ticked, and removed ones drop out. The run itself: a `run_id` of the window's own, heard on
// `run://<run_id>` before `run_start` is called, its progress folded into `runResults`.

import { derived, get, writable } from 'svelte/store';
import type {
  EnvironmentSnapshot_Serialize,
  Id,
  RunDataPreview,
  RunItem,
  RunPlanItem,
  RunProgress,
  RunReport,
  RunStartOptions_Deserialize,
  RunTarget,
} from '../bindings';
import { promptFields, promptVariables, type PromptAnswers } from '../components/prompt/PromptVariablesDialog.svelte';
import type { CiInput } from '../components/runner/ci-hint';
import { errorInfo, ipc, listenWindow, newTabId } from '../ipc';
import { dropTrustQuestion, sendWithTrust } from '../trust';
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
  /**
   * The confirmed new target: the run is cancelled but the engine stays busy until its last event,
   * so the window stays running (Run disabled) until then and switches after.
   */
  switching: RunTarget | null;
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
    switching: null,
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
  store.update((s) => ({ ...s, target, pendingTarget: null, switching: null }));
  await loadPlan(true);
}

// ---------------------------------------------------------------- the run

/** The request being sent now. */
export interface Sending {
  iteration: number;
  request_id: Id;
  name: string;
}

export interface RunResults {
  /** Bumped by every run started, so the views reset what they keep per run. */
  seq: number;
  /** Planned sends (`Started.total`) and sends done so far. */
  total: number;
  done: number;
  /** Items received while running, by iteration index. */
  live: { index: number; items: RunItem[] }[];
  sending: Sending | null;
  /** The last finished run of this window. */
  report: RunReport | null;
}

const EMPTY: RunResults = { seq: 0, total: 0, done: 0, live: [], sending: null, report: null };
const results = writable<RunResults>(EMPTY);

/** Progress of the current run and the last report. */
export const runResults = { subscribe: results.subscribe };

/**
 * The run this window listens to, with the function that stops listening; `fresh` until the engine
 * accepted it or sent its first event, when the results of the run before are cleared.
 */
let active: { id: string; stop: () => void; fresh: boolean } | null = null;
/** A start is going on (listening, asking for trust or prompt answers): another Run click waits for it. */
let starting = false;
/** Bumped by every start and window (re)open, so a start left over from before never clears a newer one. */
let startGen = 0;

/** The run of `id` is under way: clears the results shown before and enters the running state, once. */
function begin(id: string): void {
  if (active?.id !== id || !active.fresh) return;
  active.fresh = false;
  results.update((r) => ({ ...EMPTY, seq: r.seq + 1 }));
  store.update((s) => ({ ...s, running: true }));
}

/** Stops listening to the current run and leaves the running state. */
function endRun(): void {
  active?.stop();
  active = null;
  store.update((s) => ({ ...s, running: false }));
}

/** The run ended: a confirmed new target waiting for it is switched to now. */
function switchIfWaiting(): void {
  const target = get(store).switching;
  if (!target) return;
  dropRun();
  void switchTo(target);
}

function withIteration(live: RunResults['live'], index: number): RunResults['live'] {
  return live.some((i) => i.index === index) ? live : [...live, { index, items: [] }];
}

function onProgress(id: string, progress: RunProgress): void {
  if (active?.id !== id) return;
  begin(id);
  if (progress.Event) {
    const e = progress.Event;
    results.update((r) => {
      switch (e.kind) {
        case 'started':
          return { ...r, total: e.total };
        case 'request_started':
          return {
            ...r,
            live: withIteration(r.live, e.iteration),
            sending: { iteration: e.iteration, request_id: e.request_id, name: e.name },
          };
        case 'request_done': {
          const live = withIteration(r.live, e.iteration).map((i) =>
            i.index === e.iteration ? { ...i, items: [...i.items, e.item] } : i,
          );
          return { ...r, live, done: r.done + 1, sending: null };
        }
        default:
          return r;
      }
    });
  } else if (progress.Completed) {
    const report = progress.Completed;
    results.update((r) => ({ ...r, live: [], sending: null, report }));
    endRun();
    if (report.error) notify.error({ code: report.error.code, message: report.error.message, detail: report.error.args ?? {} });
    switchIfWaiting();
  } else if (progress.Failed) {
    results.update((r) => ({ ...r, live: [], sending: null }));
    endRun();
    notify.error(progress.Failed);
    switchIfWaiting();
  }
}

/** Stops listening to the current run and forgets its results (another target). */
function dropRun(): void {
  endRun();
  results.update((r) => ({ ...EMPTY, seq: r.seq + 1 }));
}

/**
 * One `run_start` with a fresh `run_id`, listened to first. A refusal (an `Err` of `run_start`) drops
 * the listener and is thrown; the results shown before stay.
 */
async function startOnce(answers: PromptAnswers | null): Promise<void> {
  const s = get(store);
  const runId = newTabId();
  const stop = await listenWindow<RunProgress>(`run://${runId}`, (p) => onProgress(runId, p));
  active?.stop();
  active = { id: runId, stop, fresh: true };
  const options: RunStartOptions_Deserialize = {
    environment: s.environment === NO_ENV ? 'none' : { id: s.environment },
    iterations: wholeAtLeast(s.iterations, 1) ?? 1,
    delay_ms: wholeAtLeast(s.delay, 0) ?? 0,
    stop_on_failure: s.stopOnFailure,
    requests: get(runRequests),
    data_path: s.data?.path ?? null,
    prompt_answers: answers?.answers ?? {},
    remember: answers?.remember ?? false,
  };
  try {
    await ipc.call('run_start', { runId, target: s.target, options });
  } catch (e) {
    if (active?.id === runId) {
      active.stop();
      active = null;
    }
    throw e;
  }
  begin(runId);
}

/** Name the prompt sheet shows: the part of the request paths every listed request shares. */
function targetName(items: RunPlanItem[]): string {
  const paths = items.map((i) => i.path.split(' / '));
  const common = paths[0]?.filter((part, k) => paths.every((p) => p[k] === part)) ?? [];
  return common.at(-1) ?? items[0]?.name ?? '';
}

/** Starts a run; asks for trust or prompt variables first when the engine needs them, then starts again. */
async function start(answers: PromptAnswers | null): Promise<void> {
  try {
    await sendWithTrust(() => startOnce(answers));
  } catch (e) {
    const info = errorInfo(e);
    if (info.code !== 'template.prompt_required') return notify.error(info);
    const given = await promptVariables(promptFields(info.detail), targetName(get(store).items));
    if (given) await start(given);
  }
}

/** The run state with its derived views: the requests to send in order and the CI line's input. */
export const run = {
  subscribe: store.subscribe,

  /** Starts over on `target`: the plan, the drafts and the environments. */
  async open(target: RunTarget): Promise<void> {
    gen++;
    dropTrustQuestion();
    starting = false;
    startGen++;
    dropRun();
    store.set(initial(target));
    await Promise.all([loadPlan(true), loadEnvironments(true)]);
  },

  /** The workspace changed: reloads the plan keeping the user's order and ticks. */
  async refresh(): Promise<void> {
    await Promise.all([loadPlan(false), loadEnvironments(false)]);
  },

  /** `runner://target`: switches at once when idle, else asks first (or replaces a switch already confirmed). */
  async retarget(target: RunTarget): Promise<void> {
    const s = get(store);
    if (s.switching) store.update((x) => ({ ...x, switching: target }));
    else if (s.running) store.update((x) => ({ ...x, pendingTarget: target }));
    else await switchTo(target);
  },

  /**
   * Answer to the retarget question: cancels the run and switches once it has ended, or keeps
   * everything. When the engine has no run to cancel (or the cancel fails) it switches at once.
   */
  async answerRetarget(yes: boolean): Promise<void> {
    const target = get(store).pendingTarget;
    if (!target) return;
    if (!yes) return store.update((s) => ({ ...s, pendingTarget: null }));
    store.update((s) => ({ ...s, pendingTarget: null, switching: target }));
    let cancelled = false;
    try {
      cancelled = await ipc.call('run_cancel');
    } catch (e) {
      notify.error(errorInfo(e));
    }
    if (cancelled && get(store).running) return;
    const next = get(store).switching;
    if (!next) return;
    dropRun();
    await switchTo(next);
  },

  /** Runs the ticked requests with this setup. */
  async start(): Promise<void> {
    if (get(store).running || starting) return;
    const mine = ++startGen;
    starting = true;
    try {
      await start(null);
    } finally {
      if (startGen === mine) starting = false;
    }
  },

  /** Asks the engine to stop the run; its `Completed` (cancelled) ends it. */
  async stop(): Promise<void> {
    try {
      await ipc.call('run_cancel');
    } catch (e) {
      notify.error(errorInfo(e));
    }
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

/** Run can start: the plan is loaded, something is ticked and both numbers are valid. */
export const runReady = derived(
  [store, runRequests],
  ([s, ids]) => s.loaded && ids.length > 0 && wholeAtLeast(s.iterations, 1) !== null && wholeAtLeast(s.delay, 0) !== null,
);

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
  data_rows: s.data?.preview.rows ?? 0,
  stop_on_failure: s.stopOnFailure,
}));
