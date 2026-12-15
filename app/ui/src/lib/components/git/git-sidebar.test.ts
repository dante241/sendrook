import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { GitBranch, GitFile, GitStatus } from '../../bindings';
import { setLang } from '../../i18n';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { loadGit, resetGit } from '../../stores/git';
import GitSidebar from './GitSidebar.svelte';

// The Source control side: the branch pop-up (switch, or New Branch… asking a name in the kit
// `PromptDialog`: OK off while blank, Enter submits, Esc and Cancel call nothing), the conflict and change
// rows (staged first), the stage checkbox states and ticks, Stage All / Unstage All, picking a row and
// everything off without Git.

const file = (path: string, state: GitFile['state'], staged: boolean, unstaged: boolean): GitFile => ({ path, from: null, state, staged, unstaged, item: null });

const FILES = [
  file('a/unstaged.req.yaml', 'modified', false, true),
  file('b/staged.req.yaml', 'new', true, false),
  file('c/conflict.req.yaml', 'conflicted', false, true),
  file('d/mixed.req.yaml', 'modified', true, true),
  file('e/gone.req.yaml', 'deleted', false, true),
];

const BRANCHES: GitBranch[] = [
  { name: 'feature/x', current: true, upstream: 'origin/feature/x', ahead: 1, behind: 2 },
  { name: 'main', current: false, upstream: 'origin/main', ahead: 0, behind: 0 },
];

const status = (patch: Partial<GitStatus> = {}): GitStatus => ({
  available: true,
  repo: { branch: 'feature/x', head: '1234567', upstream: 'origin/feature/x', ahead: 1, behind: 2, merging: null },
  files: FILES,
  items: [],
  ...patch,
});

const byId = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const allById = (id: string) => Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const select = () => byId('git-branch') as HTMLSelectElement;
const input = () => byId('prompt-dialog-input') as HTMLInputElement;
const row = (path: string) => allById('git-change-row').find((r) => r.dataset.path === path)!;
const box = (path: string) => byId('git-stage', row(path)) as HTMLInputElement;

const shown: MenuEntry[][] = [];
let onselect = vi.fn();

async function mount(next: GitStatus = status()) {
  mockCommands({ git_status: () => next, git_switch: () => null, git_stage: () => null, git_unstage: () => null });
  onselect = vi.fn();
  render(GitSidebar, { branches: BRANCHES, selected: null, onselect });
  await loadGit();
}

async function pick(value: string) {
  select().value = value;
  await fireEvent.change(select());
}

async function openNewBranch() {
  await pick(Array.from(select().options).find((o) => o.textContent === 'New Branch…')!.value);
  await waitFor(() => expect(byId('prompt-dialog')).not.toBeNull());
}

beforeEach(() => {
  setLang('en');
  resetGit();
  shown.length = 0;
  setMenuBackend(async (items) => {
    shown.push(items);
  });
});

afterEach(() => {
  cleanup();
  setMenuBackend(null);
  resetGit();
});

describe('branch pop-up', () => {
  it('shows the branch with its ahead / behind caption and lists the branches then New Branch…', async () => {
    await mount();
    await waitFor(() => expect(select().value).toBe('feature/x'));
    expect(text(select().parentElement)).toContain('↑1 ↓2');
    expect(Array.from(select().options).map((o) => o.textContent)).toEqual(['feature/x', 'main', 'New Branch…']);
  });

  it('switches to another branch without creating it, and not to the current one', async () => {
    await mount();
    await pick('feature/x');
    await pick('main');
    await waitFor(() => expect(calls('git_switch')).toEqual([{ branch: 'main', create: false }]));
    // The face stays on the checked-out branch until the status says otherwise.
    expect(select().value).toBe('feature/x');
  });

  it('New Branch… keeps OK off while the name is blank and Enter creates the trimmed name', async () => {
    await mount();
    await openNewBranch();
    expect(text(byId('prompt-dialog'))).toContain('New Branch…');
    expect(text(byId('prompt-dialog-ok'))).toBe('Create Branch');
    expect((byId('prompt-dialog-ok') as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.input(input(), { target: { value: '  ' } });
    expect((byId('prompt-dialog-ok') as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.submit(input().form!);
    expect(calls('git_switch')).toEqual([]);

    await fireEvent.input(input(), { target: { value: ' feat/y ' } });
    await fireEvent.submit(input().form!);
    await waitFor(() => expect(calls('git_switch')).toEqual([{ branch: 'feat/y', create: true }]));
    await waitFor(() => expect(byId('prompt-dialog')).toBeNull());
  });

  it('Esc and Cancel close the dialog without switching, and it opens empty again', async () => {
    await mount();
    await openNewBranch();
    await fireEvent.input(input(), { target: { value: 'feat/z' } });
    await fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => expect(byId('prompt-dialog')).toBeNull());

    await openNewBranch();
    expect(input().value).toBe('');
    await fireEvent.input(input(), { target: { value: 'feat/z' } });
    await fireEvent.click(byId('prompt-dialog-cancel')!);
    await waitFor(() => expect(byId('prompt-dialog')).toBeNull());
    expect(calls('git_switch')).toEqual([]);
  });
});

describe('conflicts and changes', () => {
  it('lists conflicts apart and the changes staged first with their letters', async () => {
    await mount();
    await waitFor(() => expect(allById('git-change-row')).toHaveLength(4));
    expect(allById('git-conflict-row').map((r) => r.dataset.path)).toEqual(['c/conflict.req.yaml']);
    expect(allById('git-change-row').map((r) => r.dataset.path)).toEqual(['b/staged.req.yaml', 'd/mixed.req.yaml', 'a/unstaged.req.yaml', 'e/gone.req.yaml']);
    expect(allById('git-change-status').map(text)).toEqual(['A', 'M', 'M', 'D']);
  });

  it('checks only-staged files, dashes mixed ones, and a tick stages or unstages that file only', async () => {
    await mount();
    await waitFor(() => expect(allById('git-change-row')).toHaveLength(4));
    expect([box('b/staged.req.yaml').checked, box('b/staged.req.yaml').indeterminate]).toEqual([true, false]);
    expect(box('d/mixed.req.yaml').indeterminate).toBe(true);
    expect([box('a/unstaged.req.yaml').checked, box('a/unstaged.req.yaml').indeterminate]).toEqual([false, false]);

    await fireEvent.click(box('d/mixed.req.yaml'));
    await waitFor(() => expect(calls('git_stage')).toEqual([{ paths: ['d/mixed.req.yaml'] }]));
    await fireEvent.click(box('b/staged.req.yaml'));
    await waitFor(() => expect(calls('git_unstage')).toEqual([{ paths: ['b/staged.req.yaml'] }]));
    expect(onselect).not.toHaveBeenCalled();
  });

  it('picks a change or a conflict row', async () => {
    await mount();
    await waitFor(() => expect(allById('git-change-row')).toHaveLength(4));
    await fireEvent.click(row('a/unstaged.req.yaml'));
    expect(onselect).toHaveBeenLastCalledWith({ path: 'a/unstaged.req.yaml', conflict: false });
    await fireEvent.click(byId('git-conflict-row')!);
    expect(onselect).toHaveBeenLastCalledWith({ path: 'c/conflict.req.yaml', conflict: true });
  });

  it('the row menu stages and unstages every change, never the conflict', async () => {
    await mount();
    await waitFor(() => expect(allById('git-change-row')).toHaveLength(4));
    await fireEvent.contextMenu(row('e/gone.req.yaml'));
    await waitFor(() => expect(shown).toHaveLength(1));
    const items = shown[0].filter((i) => 'action' in i);
    expect(items.map((i) => ('label' in i ? i.label : ''))).toEqual(['Stage All', 'Unstage All']);
    const paths = ['b/staged.req.yaml', 'd/mixed.req.yaml', 'a/unstaged.req.yaml', 'e/gone.req.yaml'];
    await (items[0] as { action: () => Promise<unknown> }).action();
    await (items[1] as { action: () => Promise<unknown> }).action();
    expect(calls('git_stage')).toEqual([{ paths }]);
    expect(calls('git_unstage')).toEqual([{ paths }]);
  });

  it('without Git the branch and every checkbox are off', async () => {
    await mount(status({ available: false }));
    await waitFor(() => expect(allById('git-change-row')).toHaveLength(4));
    expect(select().disabled).toBe(true);
    expect(allById('git-stage').every((b) => (b as HTMLInputElement).disabled)).toBe(true);
  });
});
