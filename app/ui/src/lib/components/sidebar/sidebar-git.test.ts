// Git status letters on sidebar rows: `A` / `M` / `!` after the name (and after a folder's count) with the
// translated status as title and accessible name, none on a clean row, and live updates from
// `git://changed` without reading the tree again.

import { cleanup, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import type { GitStatus, TreeNode_Serialize, WorkspaceTree_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import { setMenuBackend } from '../../native-menu';
import { followGit, loadGit, resetGit } from '../../stores/git';
import { notify } from '../../stores/notify';
import Sidebar from './Sidebar.svelte';

const USERS = '01HXGITSBC00000000000000C1';
const ADMIN = '01HXGITSBF00000000000000F1';
const LIST = '01HXGITSBR00000000000000R1';
const CREATE = '01HXGITSBR00000000000000R2';
const STATS = '01HXGITSBR00000000000000R3';

const request = (id: string, name: string): TreeNode_Serialize => ({
  id,
  kind: 'Request',
  name,
  method: 'GET',
  url: 'https://api.x/',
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

  it('puts a folder letter after its count and keeps the name in its own element', async () => {
    await mount([{ id: ADMIN, mark: 'modified' }]);
    await waitFor(() => expect(mark(ADMIN)).not.toBeNull());
    const count = row(ADMIN).querySelector('[data-testid="tree-row-count"]')!;
    expect(count.compareDocumentPosition(mark(ADMIN)!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(row(ADMIN).querySelector('.name')?.textContent?.trim()).toBe('Admin');
  });

  it('translates the status name and keeps the letter in vi', async () => {
    setLang('vi');
    await mount([{ id: LIST, mark: 'modified' }]);
    await waitFor(() => expect(mark(LIST)).not.toBeNull());
    expect(mark(LIST)!.textContent?.trim()).toBe('M');
    expect(mark(LIST)!.title).toBe('Đã sửa');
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
