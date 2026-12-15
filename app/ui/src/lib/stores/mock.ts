import { derived, get, writable, type Readable } from 'svelte/store';
import type { ErrorInfo, MockHit, MockInfo, MockKnobs, SavedMock } from '../bindings';
import { errorInfo, ipc, listenWindow } from '../ipc';
import { notify } from './notify';

// The mocks saved for the open workspace, each with its live state while running, and the last
// requests each running mock answered. Traffic `seq` restarts at 1 on every start, so a stop drops
// the mock's traffic.

/** A saved mock and its state; `info` is `null` while it is stopped. */
export type MockRow = { saved: SavedMock; info: MockInfo | null };

/** How many hits the traffic of one mock keeps. */
export const TRAFFIC_MAX = 5;
const KNOBS_DEBOUNCE_MS = 300;

const rows = writable<MockRow[]>([]);
const hits = writable<Map<string, MockHit[]>>(new Map());
const errors = writable<Map<string, ErrorInfo>>(new Map());
const knobTimers = new Map<string, ReturnType<typeof setTimeout>>();
/** Spec paths whose `toggleMock` is in flight; a second toggle meanwhile is ignored. */
const toggling = new Set<string>();

export const mocks: Readable<MockRow[]> = { subscribe: rows.subscribe };
/** The last hits of each running mock by mock id, oldest first, one per `seq`. */
export const traffic: Readable<Map<string, MockHit[]>> = { subscribe: hits.subscribe };
/** The last failed mock action of each spec bar, by spec path. */
export const barErrors: Readable<Map<string, ErrorInfo>> = { subscribe: errors.subscribe };

const specPath = (saved: SavedMock): string | null => (saved.source.type === 'spec' ? saved.source.path : null);

/** The saved mock of spec `path`, `null` when it has none (or no spec is open). */
export function mockFor(path: string | null): Readable<MockRow | null> {
  return derived(rows, (all) => (path === null ? null : (all.find((r) => specPath(r.saved) === path) ?? null)));
}

/** Adds `more` to the hits of mock `id`: one per `seq`, oldest first, the last few only. */
function addHits(id: string, more: MockHit[]) {
  hits.update((all) => {
    const bySeq = new Map((all.get(id) ?? []).map((h) => [h.seq, h]));
    for (const h of more) bySeq.set(h.seq, h);
    const next = new Map(all);
    next.set(id, [...bySeq.values()].sort((a, b) => a.seq - b.seq).slice(-TRAFFIC_MAX));
    return next;
  });
}

function dropHits(id: string) {
  hits.update((all) => {
    if (!all.has(id)) return all;
    const next = new Map(all);
    next.delete(id);
    return next;
  });
}

/** Records the state of a mock; a stopped one shows no state and loses its traffic. */
function setInfo(info: MockInfo) {
  rows.update((all) =>
    all.map((r) =>
      r.saved.id === info.id
        ? { saved: { ...r.saved, knobs: info.knobs }, info: info.running ? info : null }
        : r,
    ),
  );
  if (!info.running) dropHits(info.id);
}

function setBarError(path: string | null, error: ErrorInfo | null) {
  if (path === null) return;
  errors.update((all) => {
    if (!error && !all.has(path)) return all;
    const next = new Map(all);
    if (error) next.set(path, error);
    else next.delete(path);
    return next;
  });
}

const rowOf = (id: string) => get(rows).find((r) => r.saved.id === id);

/** Runs a mock action for the bar of spec `path`: a failure becomes that bar's error and an error card. */
async function act(path: string | null, run: () => Promise<void>): Promise<void> {
  try {
    await run();
    setBarError(path, null);
  } catch (e) {
    const info = errorInfo(e);
    setBarError(path, info);
    notify.error(info);
  }
}

/**
 * Loads the saved mocks, the state of the running ones and their traffic. A failure is only logged:
 * the window works as without mocks.
 */
export async function loadMocks(): Promise<void> {
  try {
    const saved = await ipc.call('mock_server_list');
    const infos = new Map((await ipc.call('mock_list')).map((i) => [i.id, i]));
    const loaded = saved.map((s) => {
      const info = infos.get(s.id);
      return { saved: s, info: info?.running ? info : null };
    });
    const seeds = await Promise.all(
      loaded.filter((r) => r.info).map(async (r) => [r.saved.id, await ipc.call('mock_traffic', { id: r.saved.id })] as const),
    );
    rows.set(loaded);
    const running = new Set(seeds.map(([id]) => id));
    hits.update((all) => new Map([...all].filter(([id]) => running.has(id))));
    for (const [id, seed] of seeds) addHits(id, seed);
  } catch (e) {
    console.warn('mock servers unavailable', e);
    rows.set([]);
    hits.set(new Map());
  }
}

/** Starts the mock of spec `path` (saving one on first use), or stops it when it runs. */
export async function toggleMock(path: string): Promise<void> {
  if (toggling.has(path)) return;
  toggling.add(path);
  try {
    await act(path, async () => {
      let row = get(rows).find((r) => specPath(r.saved) === path);
      if (!row) {
        const saved = await ipc.call('mock_server_create', { path });
        row = { saved, info: null };
        const added = row;
        rows.update((all) => (all.some((r) => r.saved.id === saved.id) ? all : [...all, added]));
      }
      if (row.info) await stop(row.saved.id);
      else setInfo(await ipc.call('mock_start', { id: row.saved.id }));
    });
  } finally {
    toggling.delete(path);
  }
}

async function stop(id: string): Promise<void> {
  await ipc.call('mock_stop', { id });
  rows.update((all) => all.map((r) => (r.saved.id === id ? { ...r, info: null } : r)));
  dropHits(id);
}

export async function startMock(id: string): Promise<void> {
  const row = rowOf(id);
  await act(row ? specPath(row.saved) : null, async () => setInfo(await ipc.call('mock_start', { id })));
}

export async function stopMock(id: string): Promise<void> {
  const row = rowOf(id);
  await act(row ? specPath(row.saved) : null, () => stop(id));
}

/** Deletes a saved mock (stopping it first on the engine side). */
export async function deleteMock(id: string): Promise<void> {
  const row = rowOf(id);
  await act(row ? specPath(row.saved) : null, async () => {
    await ipc.call('mock_server_delete', { id });
    clearTimeout(knobTimers.get(id));
    knobTimers.delete(id);
    rows.update((all) => all.filter((r) => r.saved.id !== id));
    dropHits(id);
  });
}

/** Shows `knobs` at once and saves them 300 ms after the last change. */
export function setKnobs(id: string, knobs: MockKnobs): void {
  rows.update((all) =>
    all.map((r) =>
      r.saved.id === id ? { saved: { ...r.saved, knobs }, info: r.info && { ...r.info, knobs } } : r,
    ),
  );
  clearTimeout(knobTimers.get(id));
  knobTimers.set(
    id,
    setTimeout(() => {
      knobTimers.delete(id);
      const row = rowOf(id);
      void act(row ? specPath(row.saved) : null, async () => setInfo(await ipc.call('mock_update', { id, knobs })));
    }, KNOBS_DEBOUNCE_MS),
  );
}

/** Follows `mock://traffic` and `mock://changed` of this window; the returned function stops both. */
export async function followMocks(): Promise<() => void> {
  const stops = await Promise.all([
    listenWindow<MockHit>('mock://traffic', (hit) => addHits(hit.mock, [hit])),
    listenWindow<MockInfo>('mock://changed', (info) => {
      if (rowOf(info.id)) setInfo(info);
      else void loadMocks();
    }),
  ]);
  return () => stops.forEach((stop) => stop());
}

/** Forgets every mock, hit, error and pending knob save. */
export function resetMocks(): void {
  for (const t of knobTimers.values()) clearTimeout(t);
  knobTimers.clear();
  rows.set([]);
  hits.set(new Map());
  errors.set(new Map());
}
