import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import GitWindow from './GitWindow.svelte';
import type { GitFile, GitStatus } from './lib/bindings';
import { setLang, t } from './lib/i18n';
import { resetGit } from './lib/stores/git';
import { calls, emitEvent, mockCommands, setWindowLabel } from './test/ipc-mock';

// The Git window: the Source control side beside the picked file (first conflict, else first change, and
// again when the picked file leaves the status), a change row showing its diff for the side it has, a
// conflict row showing the conflict, the recent commits under either, `git://changed` updating the lists,
// focus reading the status again and branches / commits read again with every status.

const LABEL = 'git-01HXGITWINDOW00000000000W1';
const HOUR = 3_600_000;
const file = (path: string, state: GitFile['state'], staged: boolean, unstaged: boolean): GitFile => ({ path, from: null, state, staged, unstaged, item: null });

const CONFLICT = 'orders/create-order.req.yaml';
const STAGED = 'demo/post-json.req.yaml';
const UNSTAGED = 'environments/dev.env.yaml';

const status = (patch: Partial<GitStatus> = {}): GitStatus => ({
  available: true,
  repo: { branch: 'feature/orders-v2', head: '9de62d2', upstream: 'origin/main', ahead: 1, behind: 2, merging: { theirs: 'origin/main', remote: 'origin', commits: 2 } },
  files: [file(STAGED, 'modified', true, false), file(UNSTAGED, 'modified', false, true), file(CONFLICT, 'conflicted', false, true)],
  items: [],
  ...patch,
});

const byId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const allById = (id: string) => Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const changeRow = (path: string) => allById('git-change-row').find((r) => r.dataset.path === path)!;

let current: GitStatus = status();

beforeEach(() => {
  setLang('en');
  resetGit();
  current = status();
  setWindowLabel(LABEL);
  mockCommands({
    app_info: () => null,
    git_status: () => current,
    git_branches: () => [{ name: 'feature/orders-v2', current: true, upstream: 'origin/main', ahead: 1, behind: 2 }],
    git_log: () => [{ id: '9'.repeat(40), short: '9de62d2', summary: 'chore: rename staging host', author: 'an', mine: false, time_ms: Date.now() - 2 * HOUR }],
    git_diff: ({ path, staged }) => ({ path, staged, binary: false, text: '@@ -1 +1 @@\n-b\n+c\n' }),
    git_conflict: ({ path }) => ({
      path,
      item: null,
      base: null,
      ours: null,
      theirs: null,
      fields: [{ key: 'url', ours: '/v2', theirs: '/v1' }],
      ours_text: null,
      theirs_text: null,
    }),
  });
});

afterEach(() => {
  cleanup();
  resetGit();
});

async function open() {
  render(GitWindow);
  await waitFor(() => expect(allById('git-change-row')).toHaveLength(2));
}

describe('the Git window', () => {
  it('has the Source control side and opens on the first conflict with the recent commits under it', async () => {
    await open();
    expect(byId('git-window')).not.toBeNull();
    expect(document.querySelector(`aside[aria-label="${t('git-side-label')}"]`)).not.toBeNull();
    await waitFor(() => expect(calls('git_conflict')).toEqual([{ path: CONFLICT }]));
    expect(text(await waitFor(() => byId('git-conflict-title')!))).toBe('create-order.req.yaml');
    await waitFor(() => expect(allById('git-log-row')).toHaveLength(1));
    expect(calls('git_log')).toContainEqual({ limit: 20 });
  });

  it('a change row shows its diff for the side it has; a conflict row shows the conflict', async () => {
    await open();
    await fireEvent.click(changeRow(UNSTAGED));
    await waitFor(() => expect(calls('git_diff')).toContainEqual({ path: UNSTAGED, staged: false }));
    await waitFor(() => expect(byId('git-diff')?.querySelectorAll('[data-kind="add"]')).toHaveLength(1));
    expect(allById('git-log-row')).toHaveLength(1);
    await fireEvent.click(changeRow(STAGED));
    await waitFor(() => expect(calls('git_diff')).toContainEqual({ path: STAGED, staged: true }));

    const before = calls('git_conflict').length;
    await fireEvent.click(byId('git-conflict-row')!);
    await waitFor(() => expect(calls('git_conflict').length).toBeGreaterThan(before));
    await waitFor(() => expect(byId('git-conflict-table')).not.toBeNull());
  });

  it('git://changed updates the lists and a picked file that left moves to the next one', async () => {
    await open();
    await waitFor(() => expect(byId('git-conflict-title')).not.toBeNull());
    await emitEvent('git://changed', status({ repo: { ...status().repo!, merging: null }, files: [file(UNSTAGED, 'modified', false, true)] }), LABEL);
    await waitFor(() => expect(allById('git-change-row').map((r) => r.dataset.path)).toEqual([UNSTAGED]));
    expect(allById('git-conflict-row')).toHaveLength(0);
    await waitFor(() => expect(calls('git_diff')).toContainEqual({ path: UNSTAGED, staged: false }));
  });

  it('focus reads the status again, and every new status reads branches and commits again', async () => {
    await open();
    await waitFor(() => expect(calls('git_log').length).toBeGreaterThan(0));
    const status0 = calls('git_status').length;
    const log0 = calls('git_log').length;
    const branches0 = calls('git_branches').length;
    await emitEvent('tauri://focus', null);
    await waitFor(() => expect(calls('git_status').length).toBeGreaterThan(status0));
    await waitFor(() => expect(calls('git_log').length).toBeGreaterThan(log0));
    expect(calls('git_branches').length).toBeGreaterThan(branches0);
  });

  it('with nothing picked, the content title bar and the top of the Source control side drag the window', async () => {
    current = status({ repo: { ...status().repo!, merging: null }, files: [] });
    render(GitWindow);
    await waitFor(() => expect(allById('git-log-row')).toHaveLength(1));
    const content = document.querySelector(`main[aria-label="${t('git-window-title')}"]`)!;
    expect(content.firstElementChild?.matches('header[data-tauri-drag-region]')).toBe(true);
    const side = document.querySelector(`aside[aria-label="${t('git-side-label')}"]`)!;
    expect(side.firstElementChild?.hasAttribute('data-tauri-drag-region')).toBe(true);
  });

  it('without a repository it reads no branches or commits', async () => {
    current = { available: true, repo: null, files: [], items: [] };
    render(GitWindow);
    await waitFor(() => expect(calls('git_status').length).toBeGreaterThan(0));
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('git_log')).toEqual([]);
    expect(calls('git_branches')).toEqual([]);
  });
});
