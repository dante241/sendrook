// Git store: the status from `git_status`, the sidebar marks it carries, `git://changed` sent to this
// window, every operation followed by a status reload, sync under a fresh operation id that can be
// cancelled, failures kept in `gitError` (never a toast) and late answers dropped after `resetGit`.

import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, emitEvent, listenerTargets, mockCommands, setWindowLabel } from '../../test/ipc-mock';
import type { GitStatus } from '../bindings';
import * as git from './git';
import { notify } from './notify';

type Json = any;
type Handler = (a: Json) => unknown;

const settle = (ms = 10) => new Promise((r) => setTimeout(r, ms));

const ID = { login: '01HXGITSTORE00000000000RQ1', users: '01HXGITSTORE00000000000FD1' };

function status(patch: Partial<GitStatus> = {}): GitStatus {
  return {
    available: true,
    repo: { branch: 'main', head: 'abc1234', upstream: 'origin/main', ahead: 1, behind: 0, merging: null },
    files: [{ path: 'users/login.req.yaml', from: null, state: 'modified', staged: true, unstaged: false, item: ID.login }],
    items: [
      { id: ID.login, mark: 'modified' },
      { id: ID.users, mark: 'conflicted' },
    ],
    ...patch,
  } as GitStatus;
}

const fault = (code: string) => ({ code, message: code, detail: {} });

/** A promise the test settles by hand. */
function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => ((resolve = res), (reject = rej)));
  return { promise, resolve, reject };
}

function engine(handlers: Record<string, Handler> = {}) {
  mockCommands({
    git_status: () => status(),
    git_stage: () => null,
    git_unstage: () => null,
    git_commit: ({ message }: Json) => ({ id: 'f'.repeat(40), short: 'fffffff', summary: message, author: 'Ada', mine: true, time_ms: 1 }),
    git_switch: () => null,
    git_sync: () => null,
    git_cancel: () => true,
    git_resolve: () => null,
    git_merge_abort: () => null,
    git_init: () => null,
    ...handlers,
  } as Json);
}

const stops: (() => void)[] = [];

beforeEach(() => {
  setWindowLabel('main');
  git.resetGit();
  notify.clear();
});

afterEach(() => {
  for (const stop of stops.splice(0)) stop();
  git.resetGit();
});

describe('status', () => {
  it('loadGit shows the git_status answer and maps each item id to its mark', async () => {
    engine();
    expect(get(git.gitStatus)).toBeNull();
    await git.loadGit();
    expect(calls('git_status')).toHaveLength(1);
    expect(get(git.gitStatus)).toEqual(status());
    expect([...get(git.gitMarks)]).toEqual([
      [ID.login, 'modified'],
      [ID.users, 'conflicted'],
    ]);
  });

  it('a failed read lands in gitError, not in a toast, and the next good read clears it', async () => {
    let fail = true;
    engine({
      git_status: () => {
        if (fail) throw fault('git.read_failed');
        return status();
      },
    });
    await git.loadGit();
    expect(get(git.gitError)?.code).toBe('git.read_failed');
    expect(get(notify.errors)).toEqual([]);
    fail = false;
    await git.loadGit();
    expect(get(git.gitError)).toBeNull();
    expect(get(git.gitStatus)).toEqual(status());
  });

  it('of two reads the later one wins even when it answers first', async () => {
    const first = deferred<GitStatus>();
    let n = 0;
    engine({ git_status: () => (++n === 1 ? first.promise : status({ files: [] })) });
    const a = git.loadGit();
    await git.loadGit();
    first.resolve(status());
    await a;
    expect(get(git.gitStatus)?.files).toEqual([]);
  });

  it('resetGit forgets the status and drops a read answering after it', async () => {
    const late = deferred<GitStatus>();
    engine({ git_status: () => late.promise });
    const pending = git.loadGit();
    git.resetGit();
    late.resolve(status());
    await pending;
    expect(get(git.gitStatus)).toBeNull();
    expect(get(git.gitMarks).size).toBe(0);
  });
});

describe('git://changed', () => {
  it('followGit listens on this window and takes each status sent to it until stopped', async () => {
    engine();
    setWindowLabel('git-1');
    const stop = await git.followGit();
    expect(listenerTargets('git://changed')).toEqual([{ kind: 'WebviewWindow', label: 'git-1' }]);
    await emitEvent('git://changed', status({ files: [] }), 'git-1');
    expect(get(git.gitStatus)?.files).toEqual([]);
    expect(get(git.gitMarks).get(ID.users)).toBe('conflicted');
    await emitEvent('git://changed', status(), 'main');
    expect(get(git.gitStatus)?.files).toEqual([]);
    stop();
    await emitEvent('git://changed', status(), 'git-1');
    expect(get(git.gitStatus)?.files).toEqual([]);
    expect(calls('git_status')).toEqual([]);
  });

  it('a status sent while a read is on its way wins over that read', async () => {
    const slow = deferred<GitStatus>();
    engine({ git_status: () => slow.promise });
    stops.push(await git.followGit());
    const pending = git.loadGit();
    await emitEvent('git://changed', status({ files: [] }), 'main');
    slow.resolve(status());
    await pending;
    expect(get(git.gitStatus)?.files).toEqual([]);
  });
});

describe('operations', () => {
  const ops: [string, string, () => Promise<unknown>, Json][] = [
    ['stage', 'git_stage', () => git.stage(['a.req.yaml', 'b.req.yaml']), { paths: ['a.req.yaml', 'b.req.yaml'] }],
    ['unstage', 'git_unstage', () => git.unstage(['a.req.yaml']), { paths: ['a.req.yaml'] }],
    ['switchBranch', 'git_switch', () => git.switchBranch('feature/x', true), { branch: 'feature/x', create: true }],
    ['resolve', 'git_resolve', () => git.resolve('a.req.yaml', { type: 'fields', keep: { url: 'theirs' } }), { path: 'a.req.yaml', resolution: { type: 'fields', keep: { url: 'theirs' } } }],
    ['abortMerge', 'git_merge_abort', () => git.abortMerge(), {}],
    ['initRepo', 'git_init', () => git.initRepo(), {}],
  ];

  for (const [name, command, act, args] of ops) {
    it(`${name} sends ${command}, then reloads git_status`, async () => {
      engine();
      expect(await act()).toBe(true);
      expect(calls(command as Json)).toEqual([args]);
      expect(calls('git_status')).toHaveLength(1);
      expect(get(git.gitStatus)).toEqual(status());
      expect(get(git.gitError)).toBeNull();
    });

    it(`${name} failing keeps the error in gitError without a toast and still reloads`, async () => {
      engine({
        [command]: () => {
          throw fault('git.command_failed');
        },
      });
      expect(await act()).toBe(false);
      expect(get(git.gitError)?.code).toBe('git.command_failed');
      expect(get(notify.errors)).toEqual([]);
      expect(calls('git_status')).toHaveLength(1);
    });
  }

  it('commit sends the message verbatim, answers the commit and reloads the status', async () => {
    engine();
    const message = 'feat: add request\n\nbody line';
    const made = await git.commit(message);
    expect(calls('git_commit')).toEqual([{ message }]);
    expect(made?.summary).toBe(message);
    expect(calls('git_status')).toHaveLength(1);
  });

  it('a failed commit answers null, keeps the code in gitError, and the next operation clears it', async () => {
    let fail = true;
    engine({
      git_commit: () => {
        if (fail) throw fault('git.identity_missing');
        return null;
      },
    });
    expect(await git.commit('feat: x')).toBeNull();
    expect(get(git.gitError)?.code).toBe('git.identity_missing');
    expect(calls('git_status')).toHaveLength(1);
    fail = false;
    await git.stage(['a.req.yaml']);
    expect(get(git.gitError)).toBeNull();
  });

  it('an operation answering after resetGit reports nothing and reloads nothing', async () => {
    const late = deferred<null>();
    engine({ git_stage: () => late.promise });
    const pending = git.stage(['a.req.yaml']);
    git.resetGit();
    late.reject(fault('git.command_failed'));
    expect(await pending).toBe(false);
    expect(get(git.gitError)).toBeNull();
    expect(calls('git_status')).toEqual([]);
  });
});

describe('sync', () => {
  it('sends kind and a fresh ULID op, holds the op in gitBusy, cancels that op, then reloads', async () => {
    const run = deferred<null>();
    engine({ git_sync: () => run.promise });
    const pending = git.sync('push');
    await settle();
    const [{ kind, op }] = calls('git_sync') as Json[];
    expect(kind).toBe('push');
    expect(op).toMatch(/^[0-9A-HJKMNP-TV-Z]{26}$/);
    expect(get(git.gitBusy)).toBe(op);
    expect(await git.sync('pull'), 'one sync at a time').toBe(false);
    expect(calls('git_sync')).toHaveLength(1);

    await git.cancelSync();
    expect(calls('git_cancel')).toEqual([{ op }]);
    expect(calls('git_status')).toEqual([]);

    run.reject(fault('git.cancelled'));
    expect(await pending).toBe(false);
    expect(get(git.gitBusy)).toBeNull();
    expect(get(git.gitError), 'a cancelled sync is no error').toBeNull();
    expect(calls('git_status')).toHaveLength(1);
  });

  it('each sync gets its own op and a finished one reloads the status', async () => {
    engine();
    expect(await git.sync('pull')).toBe(true);
    expect(await git.sync('fetch')).toBe(true);
    const [pull, fetch] = calls('git_sync') as Json[];
    expect([pull.kind, fetch.kind]).toEqual(['pull', 'fetch']);
    expect(fetch.op).not.toBe(pull.op);
    expect(calls('git_status')).toHaveLength(2);
    expect(get(git.gitBusy)).toBeNull();
  });

  it('a failed sync keeps its code in gitError and frees gitBusy', async () => {
    engine({
      git_sync: () => {
        throw fault('git.auth_failed');
      },
    });
    expect(await git.sync('push')).toBe(false);
    expect(get(git.gitError)?.code).toBe('git.auth_failed');
    expect(get(git.gitBusy)).toBeNull();
    expect(get(notify.errors)).toEqual([]);
  });

  it('cancelSync without a running sync sends nothing', async () => {
    engine();
    await git.cancelSync();
    expect(calls('git_cancel')).toEqual([]);
  });

  it('resetGit frees gitBusy and the old sync ending later leaves the new state alone', async () => {
    const run = deferred<null>();
    engine({ git_sync: () => run.promise });
    const pending = git.sync('push');
    await settle();
    git.resetGit();
    expect(get(git.gitBusy)).toBeNull();
    run.reject(fault('git.auth_failed'));
    await pending;
    expect(get(git.gitError)).toBeNull();
    expect(calls('git_status')).toEqual([]);
  });
});
