import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { GitFile, GitStatus } from '../../bindings';
import { setLang, t } from '../../i18n';
import { loadGit, resetGit } from '../../stores/git';
import CommitBox from './CommitBox.svelte';

// The commit box: a multi-line message, Commit N Files (off with no message or nothing staged, off while
// conflicts remain), Commit Merge ending a merge without conflicts, the message sent verbatim then cleared,
// coded errors in the UI language, Push / Pull / Fetch with Cancel while one runs, and Git missing.

const file = (path: string, state: GitFile['state'], staged: boolean): GitFile => ({ path, from: null, state, staged, unstaged: !staged, item: null });
const MERGE = { theirs: 'origin/main', remote: 'origin', commits: 2 };

const status = (patch: Partial<GitStatus> = {}): GitStatus => ({
  available: true,
  repo: { branch: 'main', head: '1234567', upstream: 'origin/main', ahead: 0, behind: 0, merging: null },
  files: [file('a.req.yaml', 'modified', true), file('b.req.yaml', 'new', true), file('c.req.yaml', 'modified', false)],
  items: [],
  ...patch,
});

const byId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const button = () => byId('git-commit') as HTMLButtonElement;
const area = () => byId('git-commit-message') as HTMLTextAreaElement;

let handlers: Record<string, (args: any) => unknown> = {};

async function mount(next: GitStatus = status(), extra: Record<string, (args: any) => unknown> = {}) {
  handlers = {
    git_status: () => next,
    git_log: () => [],
    git_commit: ({ message }) => ({ id: 'f'.repeat(40), short: 'fffffff', summary: message, author: 'me', mine: true, time_ms: 0 }),
    git_sync: () => null,
    git_cancel: () => true,
    ...extra,
  };
  mockCommands(handlers);
  render(CommitBox);
  await loadGit();
}

const type = (value: string) => fireEvent.input(area(), { target: { value } });

beforeEach(() => {
  setLang('en');
  resetGit();
});

afterEach(() => {
  cleanup();
  resetGit();
});

describe('commit', () => {
  it('the message is a textarea; Commit counts the staged files and needs a message', async () => {
    await mount();
    expect(area().tagName).toBe('TEXTAREA');
    await waitFor(() => expect(text(button())).toBe('Commit 2 Files'));
    expect(button().disabled).toBe(true);
    await type('   ');
    expect(button().disabled).toBe(true);
    await type('feat: x');
    expect(button().disabled).toBe(false);
  });

  it('is off with nothing staged and while a conflict remains', async () => {
    await mount(status({ files: [file('c.req.yaml', 'modified', false)] }));
    await type('feat: x');
    expect(text(button())).toBe(t('git-commit-files', { count: 0 }));
    expect(button().disabled).toBe(true);
    cleanup();

    await mount(status({ repo: { ...status().repo!, merging: MERGE }, files: [file('a.req.yaml', 'modified', true), file('x.req.yaml', 'conflicted', false)] }));
    await type('feat: x');
    expect(text(button())).toBe('Commit 1 File');
    expect(button().disabled).toBe(true);
  });

  it('a merge without conflicts reads Commit Merge and commits even with no message', async () => {
    await mount(status({ repo: { ...status().repo!, merging: MERGE }, files: [] }));
    await waitFor(() => expect(text(button())).toBe('Commit Merge'));
    expect(button().disabled).toBe(false);
    await fireEvent.click(button());
    await waitFor(() => expect(calls('git_commit')).toEqual([{ message: '' }]));
  });

  it('sends the message verbatim, then clears it and reads the status again', async () => {
    await mount();
    const message = '  feat: x\n\nbody  ';
    await type(message);
    const before = calls('git_status').length;
    await fireEvent.click(button());
    await waitFor(() => expect(calls('git_commit')).toEqual([{ message }]));
    await waitFor(() => expect(area().value).toBe(''));
    expect(calls('git_status').length).toBeGreaterThan(before);
  });

  it('a failed commit keeps the message and shows the coded error in the UI language', async () => {
    setLang('vi');
    await mount(status(), {
      git_commit: () => {
        throw { code: 'git.identity_missing', message: 'Please tell me who you are', detail: {} };
      },
    });
    await type('feat: x');
    await fireEvent.click(button());
    await waitFor(() => expect(text(byId('git-error'))).toBe(t('git-identity_missing')));
    expect(text(byId('git-error'))).not.toBe('Please tell me who you are');
    expect(area().value).toBe('feat: x');
  });
});

describe('sync', () => {
  async function choose(label: string) {
    const select = byId('git-sync') as HTMLSelectElement;
    select.value = Array.from(select.options).find((o) => o.textContent === label)!.value;
    await fireEvent.change(select);
  }

  it('lists Push, Pull and Fetch and runs the one chosen under a fresh op', async () => {
    await mount();
    expect(Array.from((byId('git-sync') as HTMLSelectElement).options).map((o) => o.textContent)).toEqual(['Push', 'Pull', 'Fetch']);
    await choose('Pull');
    await waitFor(() => expect(byId('git-sync')).not.toBeNull());
    await choose('Fetch');
    await waitFor(() => expect(calls('git_sync')).toHaveLength(2));
    const [pull, fetch] = calls('git_sync') as { kind: string; op: string }[];
    expect([pull.kind, fetch.kind]).toEqual(['pull', 'fetch']);
    expect(fetch.op).not.toBe(pull.op);
  });

  it('shows Cancel while a sync runs, which cancels that op; the status is read when it ends', async () => {
    let finish!: () => void;
    await mount(status(), { git_sync: () => new Promise((resolve) => (finish = () => resolve(null))) });
    await choose('Push');
    const cancel = await waitFor(() => byId('git-cancel')!);
    expect(byId('git-sync')).toBeNull();
    await fireEvent.click(cancel);
    const { op } = calls('git_sync')[0] as { op: string };
    await waitFor(() => expect(calls('git_cancel')).toEqual([{ op }]));
    const before = calls('git_status').length;
    finish();
    await waitFor(() => expect(byId('git-cancel')).toBeNull());
    expect(calls('git_status').length).toBeGreaterThan(before);
  });
});

describe('without Git', () => {
  it('turns the message, Commit and sync off and says Git is missing', async () => {
    await mount(status({ available: false }));
    await waitFor(() => expect(byId('git-error')).not.toBeNull());
    expect(text(byId('git-error'))).toBe('Git is not installed. Install Git to use source control.');
    expect(area().disabled).toBe(true);
    expect(button().disabled).toBe(true);
    expect((byId('git-sync') as HTMLSelectElement).disabled).toBe(true);
  });
});
