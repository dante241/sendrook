// The Git bar: branch (short sha when detached) and summary, Commit… running `git-open`, Initialize for a
// folder outside a repository, the missing-Git state, and in the main window a status read again when the
// workspace changes and when the window comes to the front.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { bootWorkspace, treeOf, defaultRequests } from '../../../../tests/acceptance/harness';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import type { GitStatus } from '../../bindings';
import { defineCommands } from '../../commands';
import { setLang, t } from '../../i18n';
import { loadGit, resetGit } from '../../stores/git';
import { notify } from '../../stores/notify';
import { workspace } from '../../stores/workspace';
import GitBar from './GitBar.svelte';

type Repo = NonNullable<GitStatus['repo']>;
const repo = (patch: Partial<Repo> = {}): Repo => ({ branch: 'main', head: '5c70b64', upstream: 'origin/main', ahead: 1, behind: 0, merging: null, ...patch });
const file = (path: string): GitStatus['files'][number] => ({ path, from: null, state: 'modified', staged: false, unstaged: true, item: null });
const status = (patch: Partial<GitStatus> = {}): GitStatus => ({ available: true, repo: repo(), files: [file('a.req.yaml'), file('b.req.yaml')], items: [], ...patch });

const one = (testid: string) => document.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const text = (testid: string) => one(testid)?.textContent?.trim() ?? null;

let current: GitStatus = status();

async function mount(next: GitStatus) {
  current = next;
  render(GitBar);
  await loadGit();
}

beforeEach(() => {
  resetGit();
  mockCommands({ git_status: () => current, git_init: () => null, window_open_git: () => 'git-01HXGITBAR000000000000000W1' });
});

afterEach(() => {
  cleanup();
  resetGit();
  defineCommands({});
  notify.clear();
  setLang('en');
});

describe('git bar', () => {
  it('shows the branch and ahead, behind and changed counts', async () => {
    await mount(status());
    await waitFor(() => expect(text('sidebar-git-branch')).toBe('main'));
    expect(text('sidebar-git-summary')).toBe('↑1 · 2 changed');
  });

  it('shows behind alone, both counts, and No changes when level and clean', async () => {
    await mount(status({ repo: repo({ ahead: 0, behind: 3 }) }));
    await waitFor(() => expect(text('sidebar-git-summary')).toBe('↓3 · 2 changed'));
    cleanup();
    await mount(status({ repo: repo({ ahead: 2, behind: 1 }), files: [file('a.req.yaml')] }));
    await waitFor(() => expect(text('sidebar-git-summary')).toBe('↑2 · ↓1 · 1 changed'));
    cleanup();
    await mount(status({ repo: repo({ ahead: 0, behind: 0 }), files: [] }));
    await waitFor(() => expect(text('sidebar-git-summary')).toBe('No changes'));
  });

  it('shows the short sha on a detached HEAD', async () => {
    await mount(status({ repo: repo({ branch: null, head: '9de62d2' }) }));
    await waitFor(() => expect(text('sidebar-git-branch')).toBe('9de62d2'));
  });

  it('Commit… runs git-open', async () => {
    let opened = 0;
    defineCommands({ 'git-open': { run: () => void opened++ } });
    await mount(status());
    await waitFor(() => expect(text('sidebar-git-commit')).toBe('Commit…'));
    await fireEvent.click(one('sidebar-git-commit')!);
    expect(opened).toBe(1);
  });

  it('offers Initialize outside a repository, then shows the new branch', async () => {
    await mount({ available: true, repo: null, files: [], items: [] });
    await waitFor(() => expect(one('sidebar-git-bar')?.textContent).toContain('Not a Git repository'));
    expect(one('sidebar-git-commit')).toBeNull();
    current = status({ files: [] });
    await fireEvent.click(one('sidebar-git-init')!);
    await waitFor(() => expect(calls('git_init')).toHaveLength(1));
    await waitFor(() => expect(text('sidebar-git-branch')).toBe('main'));
  });

  it('a failed Initialize leaves an error card titled with what failed, in the UI language', async () => {
    mockCommands({
      git_status: () => current,
      git_init: () => {
        throw { code: 'git.command_failed', message: 'pathspec', detail: { step: 'add' } };
      },
    });
    setLang('vi');
    await mount({ available: true, repo: null, files: [], items: [] });
    await fireEvent.click(one('sidebar-git-init')!);
    await waitFor(() => expect(get(notify.errors)).toHaveLength(1));
    const [card] = get(notify.errors);
    expect(card.error.code).toBe('git.command_failed');
    expect(card.titleKey).toBe('git-bar-init-failed');
    expect(t('git-bar-init-failed')).toBe('Không khởi tạo được kho Git');
  });

  it('an Initialize answered after the workspace changed leaves no card', async () => {
    let fail: (e: unknown) => void = () => {};
    mockCommands({ git_status: () => current, git_init: () => new Promise((_, reject) => (fail = reject)) });
    await mount({ available: true, repo: null, files: [], items: [] });
    await fireEvent.click(one('sidebar-git-init')!);
    await waitFor(() => expect(calls('git_init')).toHaveLength(1));
    resetGit();
    fail({ code: 'git.command_failed', message: 'late', detail: {} });
    await new Promise((r) => setTimeout(r, 0));
    expect(get(notify.errors)).toHaveLength(0);
  });

  it('says Git is not installed, without Commit…', async () => {
    await mount({ available: false, repo: null, files: [], items: [] });
    await waitFor(() => expect(text('sidebar-git-missing')).toBe('Git is not installed'));
    expect(one('sidebar-git-commit')).toBeNull();
    expect(one('sidebar-git-init')).toBeNull();
  });

  it('is in Vietnamese with vi, the branch name unchanged', async () => {
    setLang('vi');
    await mount(status({ repo: repo({ branch: 'tính-năng/đơn-hàng' }) }));
    await waitFor(() => expect(text('sidebar-git-branch')).toBe('tính-năng/đơn-hàng'));
    expect(text('sidebar-git-summary')).toBe('↑1 · 2 thay đổi');
    expect(text('sidebar-git-commit')).toBe('Tạo commit…');
  });
});

describe('git bar in the main window', () => {
  it('a new workspace root resets the status and reads the new one', async () => {
    let root = '/w';
    await bootWorkspace({
      handlers: {
        workspace_open: ({ path }: { path: string }) => {
          root = path;
          return { tree: { ...treeOf(defaultRequests()), root: path }, warnings: [] };
        },
        git_status: () => (root === '/shop' ? status({ repo: repo({ branch: 'develop', ahead: 0 }), files: [] }) : status()),
      },
    });
    await waitFor(() => expect(text('sidebar-git-branch')).toBe('main'), { timeout: 3000 });
    const before = calls('git_status').length;
    await workspace.open('/shop');
    await waitFor(() => expect(text('sidebar-git-branch')).toBe('develop'));
    expect(calls('git_status').length).toBeGreaterThan(before);
    expect(text('sidebar-git-summary')).toBe('No changes');
  });

  it('coming to the front reads git_status again', async () => {
    await bootWorkspace({ handlers: { git_status: () => status() } });
    await waitFor(() => expect(text('sidebar-git-branch')).toBe('main'), { timeout: 3000 });
    const before = calls('git_status').length;
    await emitEvent('tauri://focus', null);
    await waitFor(() => expect(calls('git_status').length).toBeGreaterThan(before));
  });
});
