// Git status letters on sidebar rows: `A` / `M` / `!` after the name (and after a folder's count) with the
// translated status as title and accessible name, none on a clean row, and live updates from
// `git://changed` without reading the tree again.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { compile } from 'svelte/compiler';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import type { GitStatus, TreeNode_Serialize, WorkspaceTree_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import { setMenuBackend } from '../../native-menu';
import { followGit, loadGit, resetGit } from '../../stores/git';
import { notify } from '../../stores/notify';
import Sidebar from './Sidebar.svelte';

const sidebarSource = Object.values(
  import.meta.glob('./Sidebar.svelte', { query: '?raw', import: 'default', eager: true }) as Record<string, string>,
)[0];

/** Sidebar's own stylesheet with the scope class of the mounted rows (Vitest drops component CSS otherwise). */
function injectSidebarCss(scope: string): HTMLStyleElement {
  const { css } = compile(sidebarSource, { filename: 'Sidebar.svelte', css: 'external', cssHash: () => scope });
  const style = document.createElement('style');
  // The kit's `.row .dim` pushes a dim span to the row's end; the count must win over it.
  style.textContent = `:root { --fg-3: rgb(1, 1, 1); --warn: rgb(2, 2, 2); --fw-regular: 400; --fw-semibold: 600; }
.row .dim { margin-left: auto; }\n${css?.code ?? ''}`;
  document.head.append(style);
  return style;
}

const USERS = '01HXGITSBC00000000000000C1';
const ADMIN = '01HXGITSBF00000000000000F1';
const LIST = '01HXGITSBR00000000000000R1';
const CREATE = '01HXGITSBR00000000000000R2';
const STATS = '01HXGITSBR00000000000000R3';
const NEW_A = '01HXGITSBR00000000000000R4';
const NEW_B = '01HXGITSBR00000000000000R5';

const request = (id: string, name: string, url = 'https://api.x/'): TreeNode_Serialize => ({
  id,
  kind: 'Request',
  name,
  method: 'GET',
  url,
  request_kind: 'http',
  children: [],
});

const TREE: WorkspaceTree_Serialize = {
  root: '/w',
  name: 'Git',
  read_only: false,
  nodes: [
    {
      id: USERS,
      kind: 'Collection',
      name: 'Users',
      method: null,
      url: null,
      request_kind: null,
      children: [
        request(LIST, 'List users'),
        request(CREATE, 'Create user'),
        { id: ADMIN, kind: 'Folder', name: 'Admin', method: null, url: null, request_kind: null, children: [request(STATS, 'Stats')] },
        request(NEW_A, 'New request', '{{base}}/a'),
        request(NEW_B, 'New request', 'https://x.io/b?q=1'),
      ],
    },
  ],
};

const status = (items: GitStatus['items']): GitStatus => ({
  available: true,
  repo: { branch: 'main', head: '5c70b64', upstream: null, ahead: 0, behind: 0, merging: null },
  files: [],
  items,
});

let current = status([]);

beforeEach(() => {
  resetGit();
  mockCommands({ workspace_tree: () => TREE, git_status: () => current });
  setMenuBackend(async () => {});
});

afterEach(() => {
  cleanup();
  resetGit();
  notify.clear();
  setMenuBackend(null);
  setLang('en');
});

const row = (id: string): HTMLElement => {
  const el = document.querySelector<HTMLElement>(`[data-testid="tree-row"][data-id="${id}"]`);
  if (!el) throw new Error(`no tree row ${id}`);
  return el;
};
const mark = (id: string) => row(id).querySelector<HTMLElement>('[data-testid="tree-row-git"]');

async function mount(items: GitStatus['items']) {
  current = status(items);
  render(Sidebar);
  await waitFor(() => row(STATS));
  await loadGit();
}

describe('sidebar git letters', () => {
  it('shows each mark as its letter with the translated status, and nothing on clean rows', async () => {
    await mount([
      { id: ADMIN, mark: 'conflicted' },
      { id: LIST, mark: 'modified' },
      { id: STATS, mark: 'new' },
    ]);
    const want: Array<[string, string, string, string]> = [
      [LIST, 'modified', 'M', 'Modified'],
      [STATS, 'new', 'A', 'New'],
      [ADMIN, 'conflicted', '!', 'Conflict'],
    ];
    for (const [id, git, letter, name] of want) {
      await waitFor(() => expect(mark(id)?.textContent?.trim(), id).toBe(letter));
      expect(mark(id)!.dataset.git).toBe(git);
      expect(mark(id)!.title).toBe(name);
      expect(mark(id)!.getAttribute('aria-label')).toBe(name);
    }
    expect(mark(CREATE)).toBeNull();
    expect(mark(USERS)).toBeNull();
  });

  it('keeps a folder count beside its name and the letter apart at the row end', async () => {
    await mount([{ id: ADMIN, mark: 'modified' }]);
    await waitFor(() => expect(mark(ADMIN)).not.toBeNull());
    const count = row(ADMIN).querySelector<HTMLElement>('[data-testid="tree-row-count"]')!;
    expect(count.textContent).toBe('1');
    expect(count.previousElementSibling?.classList.contains('name')).toBe(true);
    expect(count.nextElementSibling).toBe(mark(ADMIN));
    expect(row(ADMIN).querySelector('.name')?.textContent?.trim()).toBe('Admin');
    const scope = [...count.classList].find((c) => c.startsWith('svelte-'))!;
    const style = injectSidebarCss(scope);
    try {
      expect(getComputedStyle(count).marginLeft).not.toBe('auto');
      expect(getComputedStyle(mark(ADMIN)!).marginInlineStart).toBe('auto');
    } finally {
      style.remove();
    }
  });

  it('draws the letters muted and a conflict in the warning colour', async () => {
    await mount([
      { id: ADMIN, mark: 'conflicted' },
      { id: LIST, mark: 'modified' },
    ]);
    await waitFor(() => expect(mark(ADMIN)).not.toBeNull());
    const scope = [...mark(LIST)!.classList].find((c) => c.startsWith('svelte-'))!;
    const style = injectSidebarCss(scope);
    try {
      expect(getComputedStyle(mark(LIST)!).color).toBe('rgb(1, 1, 1)');
      expect(getComputedStyle(mark(LIST)!).fontWeight).toBe('400');
      expect(getComputedStyle(mark(ADMIN)!).color).toBe('rgb(2, 2, 2)');
    } finally {
      style.remove();
    }
  });

  it('translates the status name and keeps the letter in vi', async () => {
    setLang('vi');
    await mount([{ id: LIST, mark: 'modified' }]);
    await waitFor(() => expect(mark(LIST)).not.toBeNull());
    expect(mark(LIST)!.textContent?.trim()).toBe('M');
    expect(mark(LIST)!.title).toBe('Đã sửa');
  });

  it('names default-named requests by URL path, finds them by real name or path, and renames the real name', async () => {
    await mount([]);
    const name = (id: string) => row(id).querySelector('.name')?.textContent?.trim();
    await waitFor(() => expect(name(NEW_A)).toBe('/a'));
    expect(name(NEW_B)).toBe('/b?q=1');
    expect(name(LIST)).toBe('List users');
    expect(row(NEW_A).title).toContain('New request');

    const search = document.querySelector<HTMLInputElement>('[data-testid="sidebar-filter"]')!;
    await fireEvent.input(search, { target: { value: 'new request' } });
    await waitFor(() => expect(document.querySelector(`[data-id="${LIST}"]`)).toBeNull());
    expect(name(NEW_A)).toBe('/a');
    await fireEvent.input(search, { target: { value: 'b?q' } });
    await waitFor(() => expect(document.querySelector(`[data-id="${NEW_A}"]`)).toBeNull());
    expect(row(NEW_B).querySelector('mark')?.textContent).toBe('b?q');
    await fireEvent.input(search, { target: { value: '' } });

    await waitFor(() => row(NEW_A));
    await fireEvent.click(row(NEW_A));
    await fireEvent.keyDown(row(NEW_A), { key: 'F2' });
    await waitFor(() =>
      expect(document.querySelector<HTMLInputElement>('[data-testid="tree-rename-input"]')?.value).toBe('New request'),
    );
  });

  it('follows git://changed without reading the tree again', async () => {
    await mount([{ id: LIST, mark: 'modified' }]);
    const stop = await followGit();
    try {
      await waitFor(() => expect(mark(LIST)?.dataset.git).toBe('modified'));
      const trees = calls('workspace_tree').length;
      await emitEvent('git://changed', status([{ id: CREATE, mark: 'new' }]));
      await waitFor(() => expect(mark(CREATE)?.dataset.git).toBe('new'));
      expect(mark(LIST)).toBeNull();
      expect(calls('workspace_tree')).toHaveLength(trees);
    } finally {
      stop();
    }
  });
});
