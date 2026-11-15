import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { FluentBundle, FluentResource } from '@fluent/bundle';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { TreeNode_Serialize, WorkspaceTree_Serialize } from '../../bindings';
import { t } from '../../i18n';
import type { CommandName } from '../../ipc';
import { toasts } from '../../stores/toasts';
import Toasts from '../common/Toasts.svelte';
import Sidebar from './Sidebar.svelte';

const sources = import.meta.glob('../../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

/** True when `id` has a message in `language`'s own files. */
function hasMessage(language: string, id: string): boolean {
  const bundle = new FluentBundle(language, { useIsolating: false });
  for (const [path, text] of Object.entries(sources)) {
    if (path.includes(`/locales/${language}/`)) bundle.addResource(new FluentResource(text));
  }
  return Boolean(bundle.getMessage(id)?.value);
}

const AUTH = '01HXSIDEC00000000000000C01';
const ACCOUNT = '01HXSIDEF00000000000000F01';
const LOGIN = '01HXSIDER00000000000000R01';
const LOGOUT = '01HXSIDER00000000000000R02';
const REFRESH = '01HXSIDER00000000000000R03';
const USERS = '01HXSIDEC00000000000000C02';
const LIST = '01HXSIDER00000000000000R04';
const REMOVE = '01HXSIDER00000000000000R05';

function request(id: string, name: string, method: string, url: string): TreeNode_Serialize {
  return { id, kind: 'Request', name, method, url, children: [] };
}

const TREE: WorkspaceTree_Serialize = {
  root: '/w',
  name: 'Sidebar WS',
  read_only: false,
  nodes: [
    {
      id: AUTH,
      kind: 'Collection',
      name: 'Auth',
      method: null,
      url: null,
      children: [
        {
          id: ACCOUNT,
          kind: 'Folder',
          name: 'Account',
          method: null,
          url: null,
          children: [
            request(LOGIN, 'Đăng nhập', 'POST', 'https://api.x/login'),
            request(LOGOUT, 'Logout', 'POST', 'https://api.x/logout'),
            request(REFRESH, 'Refresh', 'POST', 'https://api.x/refresh'),
          ],
        },
      ],
    },
    {
      id: USERS,
      kind: 'Collection',
      name: 'Users',
      method: null,
      url: null,
      children: [
        request(LIST, 'List users', 'GET', 'https://api.x/users'),
        request(REMOVE, 'Delete user', 'DELETE', 'https://api.x/users/1'),
      ],
    },
  ],
};

const CURL = "curl -X GET 'https://api.x/users'";
const PATH = '/w/users/list-users.req.yaml';
const UNDO = 7;

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

function handlers(): Handlers {
  return {
    workspace_tree: () => TREE,
    item_create: () => [LIST, TREE],
    item_rename: () => TREE,
    item_delete: () => ({ undo: UNDO, tree: TREE }),
    item_restore: () => TREE,
    item_duplicate: () => [LIST, TREE],
    item_move: () => TREE,
    item_path: () => PATH,
    item_reveal: () => null,
    request_export_curl: () => CURL,
    response_close: () => null,
  };
}

let writeText: ReturnType<typeof vi.fn>;

beforeEach(() => {
  writeText = vi.fn(() => Promise.resolve());
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
  mockCommands(handlers());
});

afterEach(() => {
  cleanup();
  toasts.clear();
});

function row(id: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(`[data-testid="tree-row"][data-id="${id}"]`);
  if (!el) throw new Error(`no tree row ${id}`);
  return el;
}

function visibleIds(): string[] {
  return Array.from(document.querySelectorAll<HTMLElement>('[data-testid="tree-row"]')).map((r) => r.dataset.id ?? '');
}

function byTestId(id: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
  if (!el) throw new Error(`no ${id}`);
  return el;
}

/** Renders the sidebar (plus the toast region) with every node expanded. */
async function mount() {
  render(Sidebar);
  render(Toasts);
  await waitFor(() => expect(visibleIds()).toContain(AUTH));
  await fireEvent.click(byTestId('expand-all'));
  await waitFor(() => expect(visibleIds()).toContain(LIST));
}

async function filter(text: string) {
  await fireEvent.input(byTestId('sidebar-filter'), { target: { value: text } });
}

async function menu(id: string, action: string) {
  await fireEvent.contextMenu(row(id));
  await waitFor(() => byTestId(action));
  await fireEvent.click(byTestId(action));
}

describe('tree', () => {
  it('loads the tree through workspace_tree and shows every node after expand-all', async () => {
    await mount();
    expect(calls('workspace_tree').length).toBeGreaterThan(0);
    expect(new Set(visibleIds())).toEqual(new Set([AUTH, ACCOUNT, LOGIN, LOGOUT, REFRESH, USERS, LIST, REMOVE]));
    expect(row(ACCOUNT).dataset.kind).toBe('Folder');
    expect(row(USERS).dataset.kind).toBe('Collection');
  });

  it('request rows carry their method in data-method', async () => {
    await mount();
    expect(row(LOGIN).dataset.kind).toBe('Request');
    expect(row(LOGIN).dataset.method).toBe('POST');
    expect(row(LIST).dataset.method).toBe('GET');
    expect(row(REMOVE).dataset.method).toBe('DELETE');
  });
});

describe('filter', () => {
  it('matches names without accents and keeps the parents of a hit', async () => {
    await mount();
    await filter('dang nhap');
    await waitFor(() => expect(new Set(visibleIds())).toEqual(new Set([AUTH, ACCOUNT, LOGIN])));
  });

  it('matches by method and by URL', async () => {
    await mount();
    await filter('GET');
    await waitFor(() => expect(visibleIds()).toContain(LIST));
    expect(visibleIds()).not.toContain(LOGIN);
    expect(visibleIds()).not.toContain(REMOVE);

    await filter('/users');
    await waitFor(() => expect(visibleIds()).toContain(REMOVE));
    expect(visibleIds()).toContain(LIST);
    expect(visibleIds()).not.toContain(LOGIN);
  });

  it('a typed Đ matches names starting with d or D', async () => {
    await mount();
    await filter('Đ');
    await waitFor(() => expect(visibleIds()).toContain(REMOVE));
    expect(visibleIds()).toContain(LOGIN);
    expect(visibleIds()).not.toContain(LIST);
  });

  it('clearing the filter restores the expansion from before filtering', async () => {
    await mount();
    await fireEvent.click(byTestId('collapse-all'));
    await waitFor(() => expect(visibleIds()).not.toContain(LIST));

    await filter('dang nhap');
    await waitFor(() => expect(visibleIds()).toContain(LOGIN));

    await filter('');
    await waitFor(() => expect(visibleIds()).not.toContain(LOGIN));
    expect(new Set(visibleIds())).toEqual(new Set([AUTH, USERS]));
  });
});

describe('collapse', () => {
  it('collapse-all leaves only collection rows', async () => {
    await mount();
    await fireEvent.click(byTestId('collapse-all'));
    await waitFor(() => expect(visibleIds()).not.toContain(LIST));
    expect(new Set(visibleIds())).toEqual(new Set([AUTH, USERS]));
    for (const id of visibleIds()) expect(row(id).dataset.kind).toBe('Collection');
  });
});

describe('context menu', () => {
  it('copy cURL exports the request and writes the result to the clipboard', async () => {
    await mount();
    await menu(LIST, 'ctx-copy-curl');
    await waitFor(() => expect(writeText).toHaveBeenCalledWith(CURL));
    expect(calls('request_export_curl')).toContainEqual({ id: LIST });
  });

  it('reveal calls item_reveal; copy path writes item_path to the clipboard', async () => {
    await mount();
    await menu(LIST, 'ctx-reveal');
    await waitFor(() => expect(calls('item_reveal')).toContainEqual({ id: LIST }));

    await menu(LIST, 'ctx-copy-path');
    await waitFor(() => expect(writeText).toHaveBeenCalledWith(PATH));
    expect(calls('item_path')).toContainEqual({ id: LIST });
  });

  it('duplicate sends the translated copy name', async () => {
    await mount();
    await menu(LIST, 'ctx-duplicate');
    await waitFor(() =>
      expect(calls('item_duplicate')).toContainEqual({ id: LIST, name: t('sidebar-duplicate-name', { name: 'List users' }) }),
    );
  });

  it('new request creates a Request with the translated name in the collection', async () => {
    await mount();
    await menu(USERS, 'ctx-new-request');
    await waitFor(() =>
      expect(calls('item_create')).toContainEqual({
        parent: { Collection: USERS },
        kind: 'Request',
        name: t('sidebar-request-new-name'),
        index: null,
      }),
    );
  });

  it('the duplicate and new-request names exist in en and vi', () => {
    for (const language of ['en', 'vi']) {
      expect(hasMessage(language, 'sidebar-duplicate-name')).toBe(true);
      expect(hasMessage(language, 'sidebar-request-new-name')).toBe(true);
    }
  });
});

describe('delete and undo', () => {
  it('delete shows an undo toast that restores with the receipt token', async () => {
    await mount();
    await menu(LIST, 'ctx-delete');
    await waitFor(() => expect(calls('item_delete')).toContainEqual({ ids: [LIST] }));
    await waitFor(() => byTestId('toast-undo'));
    await fireEvent.click(byTestId('toast-undo'));
    await waitFor(() => expect(calls('item_restore')).toContainEqual({ undo: UNDO }));
  });

  it('Cmd/Ctrl+click selects several rows and Delete removes them together', async () => {
    await mount();
    await fireEvent.click(row(LIST));
    await fireEvent.click(row(REMOVE), { ctrlKey: true, metaKey: true });
    await waitFor(() => expect(row(REMOVE).hasAttribute('data-selected')).toBe(true));
    expect(row(LIST).hasAttribute('data-selected')).toBe(true);

    await fireEvent.keyDown(row(REMOVE), { key: 'Delete' });
    await waitFor(() => expect(calls('item_delete')).toContainEqual({ ids: [LIST, REMOVE] }));
  });
});

describe('read-only workspace', () => {
  it('a mutation the engine refuses shows the workspace.read_only error', async () => {
    mockCommands({
      ...handlers(),
      workspace_tree: () => ({ ...TREE, read_only: true }),
      item_delete: () => {
        throw { code: 'workspace.read_only', message: 'read only', detail: {} };
      },
    });
    await mount();
    await menu(LIST, 'ctx-delete');
    await waitFor(() => expect(calls('item_delete')).toContainEqual({ ids: [LIST] }));
    await waitFor(() =>
      expect(document.querySelector('[data-testid="toast"][data-code="workspace.read_only"]')).not.toBeNull(),
    );
  });
});

describe('drag and drop', () => {
  it('dropping the selected rows on a folder row moves them to that index', async () => {
    await mount();
    await fireEvent.click(row(LIST));
    await fireEvent.click(row(REMOVE), { ctrlKey: true, metaKey: true });
    await waitFor(() => expect(row(REMOVE).hasAttribute('data-selected')).toBe(true));

    const target = row(REFRESH);
    expect(target.dataset.index).toBe('2');
    const store = new Map<string, string>();
    const dataTransfer = {
      setData: (type: string, value: string) => void store.set(type, value),
      getData: (type: string) => store.get(type) ?? '',
      clearData: () => store.clear(),
      get types() {
        return [...store.keys()];
      },
      effectAllowed: 'all',
      dropEffect: 'move',
    };
    await fireEvent.dragStart(row(LIST), { dataTransfer });
    await fireEvent.dragOver(target, { dataTransfer });
    await fireEvent.drop(target, { dataTransfer });
    await waitFor(() =>
      expect(calls('item_move')).toContainEqual({ ids: [LIST, REMOVE], parent: { Folder: ACCOUNT }, index: 2 }),
    );
  });

  it('dropping below in the same parent counts the index without the moved siblings', async () => {
    await mount();
    await fireEvent.click(row(LOGIN));
    await fireEvent.click(row(LIST), { ctrlKey: true, metaKey: true });
    await waitFor(() => expect(row(LIST).hasAttribute('data-selected')).toBe(true));

    const store = new Map<string, string>();
    const dataTransfer = {
      setData: (type: string, value: string) => void store.set(type, value),
      getData: (type: string) => store.get(type) ?? '',
      clearData: () => store.clear(),
      get types() {
        return [...store.keys()];
      },
      effectAllowed: 'all',
      dropEffect: 'move',
    };
    const target = row(REFRESH);
    await fireEvent.dragStart(row(LOGIN), { dataTransfer });
    await fireEvent.dragOver(target, { dataTransfer });
    await fireEvent.drop(target, { dataTransfer });
    // LOGIN leaves index 0 of Account, so "before REFRESH" is index 1 once it is removed.
    await waitFor(() =>
      expect(calls('item_move')).toContainEqual({ ids: [LOGIN, LIST], parent: { Folder: ACCOUNT }, index: 1 }),
    );
  });
});

describe('inline rename', () => {
  it('typing a name and Enter renames the item', async () => {
    await mount();
    await menu(LIST, 'ctx-rename');
    const input = (await waitFor(() => byTestId('tree-rename-input'))) as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'Mới' } });
    await fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(calls('item_rename')).toContainEqual({ id: LIST, name: 'Mới' }));
  });

  it('Esc or an empty name never renames', async () => {
    await mount();
    await menu(LIST, 'ctx-rename');
    let input = (await waitFor(() => byTestId('tree-rename-input'))) as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'Mới' } });
    await fireEvent.keyDown(input, { key: 'Escape' });
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('item_rename')).toEqual([]);

    await menu(LIST, 'ctx-rename');
    input = (await waitFor(() => byTestId('tree-rename-input'))) as HTMLInputElement;
    await fireEvent.input(input, { target: { value: '' } });
    expect(input.value).toBe('');
    await fireEvent.keyDown(input, { key: 'Enter' });
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('item_rename')).toEqual([]);
  });
});
