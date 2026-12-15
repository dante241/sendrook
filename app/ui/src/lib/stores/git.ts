import { derived, get, writable, type Readable } from 'svelte/store';
import type { ErrorInfo, GitCommit, GitMark, GitResolution, GitStatus, GitSyncKind } from '../bindings';
import { newUlid } from '../components/viewer/response-tools';
import { errorInfo, ipc, listenWindow } from '../ipc';

// Source control state of the window's workspace (`git_status`), kept fresh by `git://changed` and by a
// reload after every operation. Failures land in `gitError`, shown by the Git views themselves (the store
// never notifies; the main window's Git bar turns a failed Initialize into an error card).
// `resetGit` starts a new generation: answers of commands sent before it are dropped, and of two status
// reads only the later one is kept.

const status = writable<GitStatus | null>(null);
const error = writable<ErrorInfo | null>(null);
const busy = writable<string | null>(null);

/** Bumped by `resetGit`: an answer from an older generation belongs to another workspace. */
let generation = 0;
/** Number of the latest status read sent; an older read answering late is dropped. */
let reads = 0;
/** Whether `gitError` holds a failed status read (cleared by the next read that succeeds). */
let readFailed = false;

export const gitStatus: Readable<GitStatus | null> = { subscribe: status.subscribe };

/** Mark of each sidebar item id. */
export const gitMarks: Readable<Map<string, GitMark>> = derived(status, (s) => new Map((s?.items ?? []).map((m) => [m.id, m.mark])));

export const gitError: Readable<ErrorInfo | null> = { subscribe: error.subscribe };

/** Operation id of the sync running, `null` when none. */
export const gitBusy: Readable<string | null> = { subscribe: busy.subscribe };

function fail(e: unknown) {
  readFailed = false;
  error.set(errorInfo(e));
}

/** Reads `git_status`; a failure becomes `gitError`. */
export async function loadGit(): Promise<void> {
  const gen = generation;
  const read = ++reads;
  try {
    const next = await ipc.call('git_status');
    if (gen !== generation || read !== reads) return;
    status.set(next);
    if (readFailed) {
      readFailed = false;
      error.set(null);
    }
  } catch (e) {
    if (gen !== generation || read !== reads) return;
    error.set(errorInfo(e));
    readFailed = true;
  }
}

/** Takes every `git://changed` sent to this window as the status; resolves to the unsubscribe. */
export function followGit(): Promise<() => void> {
  return listenWindow<GitStatus>('git://changed', (next) => {
    // Newer than any read still on its way.
    reads++;
    status.set(next);
  });
}

/** Forgets the status, error and running sync (another workspace); late answers are dropped. */
export function resetGit(): void {
  generation++;
  reads++;
  readFailed = false;
  status.set(null);
  error.set(null);
  busy.set(null);
}

/**
 * Runs one command, then reloads the status. `true` when it succeeded; a failure becomes `gitError`
 * unless its code is `quiet`. An answer from before a `resetGit` counts as failed and is not reported.
 */
async function run(command: () => Promise<unknown>, quiet?: string): Promise<boolean> {
  const gen = generation;
  error.set(null);
  readFailed = false;
  let ok = true;
  try {
    await command();
  } catch (e) {
    ok = false;
    if (gen === generation && errorInfo(e).code !== quiet) fail(e);
  }
  if (gen !== generation) return false;
  await loadGit();
  return ok;
}

export const stage = (paths: string[]): Promise<boolean> => run(() => ipc.call('git_stage', { paths }));
export const unstage = (paths: string[]): Promise<boolean> => run(() => ipc.call('git_unstage', { paths }));
export const switchBranch = (branch: string, create: boolean): Promise<boolean> => run(() => ipc.call('git_switch', { branch, create }));
export const resolve = (path: string, resolution: GitResolution): Promise<boolean> => run(() => ipc.call('git_resolve', { path, resolution }));
export const abortMerge = (): Promise<boolean> => run(() => ipc.call('git_merge_abort'));
export const initRepo = (): Promise<boolean> => run(() => ipc.call('git_init'));

/** Commits the staged changes with `message` as typed; the commit made, `null` when it failed. */
export async function commit(message: string): Promise<GitCommit | null> {
  let made: GitCommit | null = null;
  const ok = await run(async () => {
    made = await ipc.call('git_commit', { message });
  });
  return ok ? made : null;
}

/**
 * Fetches, pulls or pushes under a fresh operation id held in `gitBusy` until it ends. One sync at a
 * time: `false` at once while another runs. A sync the user cancelled sets no error.
 */
export async function sync(kind: GitSyncKind): Promise<boolean> {
  if (get(busy) !== null) return false;
  const op = newUlid();
  const gen = generation;
  busy.set(op);
  const ok = await run(() => ipc.call('git_sync', { kind, op }), 'git.cancelled');
  if (gen === generation) busy.set(null);
  return ok;
}

/** Cancels the sync running; nothing when none runs. */
export async function cancelSync(): Promise<void> {
  const op = get(busy);
  if (op === null) return;
  try {
    await ipc.call('git_cancel', { op });
  } catch (e) {
    if (get(busy) === op) fail(e);
  }
}
