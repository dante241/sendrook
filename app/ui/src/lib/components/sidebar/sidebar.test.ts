import { cleanup, createEvent, fireEvent, render, waitFor } from '@testing-library/svelte';
import { FluentBundle, FluentResource } from '@fluent/bundle';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createRawSnippet } from 'svelte';
import { compile } from 'svelte/compiler';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { TreeNode_Serialize, WorkspaceTree_Serialize } from '../../bindings';
import { executeCommand } from '../../commands';
import { setLang, t } from '../../i18n';
import type { CommandName } from '../../ipc';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { tabs } from '../../stores/tabs';
import { notify } from '../../stores/notify';
import ErrorCard from '../../ui/ErrorCard.svelte';
import StatusMessage from '../../ui/StatusMessage.svelte';
import SplitPane from '../layout/SplitPane.svelte';
import Sidebar from './Sidebar.svelte';
import { parseCss, source } from '../../../../tests/acceptance/design-css';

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
  return { id, kind: 'Request', name, method, url, request_kind: 'http', children: [] };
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
      request_kind: null,
      children: [
        {
          id: ACCOUNT,
          kind: 'Folder',
          name: 'Account',
          method: null,
          url: null,
          request_kind: null,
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
      request_kind: null,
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
    item_delete: () => ({ undo: UNDO, tree: TREE, warnings: [] }),
    item_restore: () => TREE,
    item_duplicate: () => [LIST, TREE],
    item_move: () => TREE,
    item_path: () => PATH,
    item_reveal: () => null,
    request_export_snippet: () => ({ text: CURL, warnings: [] }),
    response_close: () => null,
  };
}

let writeText: ReturnType<typeof vi.fn>;
/** Every menu handed to the native backend, newest last. */
let menus: MenuEntry[][];

beforeEach(() => {
  writeText = vi.fn(() => Promise.resolve());
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  });
  mockCommands(handlers());
  menus = [];
  setMenuBackend(async (items) => {
    menus.push(items);
  });
});

afterEach(() => {
  cleanup();
  notify.clear();
  setMenuBackend(null);
  setLang('en');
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

/** Renders the sidebar (plus the status message and error cards) with every node expanded. */
async function mount() {
  render(Sidebar);
  render(StatusMessage);
  render(ErrorCard);
  await waitFor(() => expect(visibleIds()).toContain(AUTH));
  await executeCommand('expand-all');
  await waitFor(() => expect(visibleIds()).toContain(LIST));
}

async function filter(text: string) {
  await fireEvent.input(byTestId('sidebar-filter'), {
    target: { value: text },
  });
}

/** Ids of the actionable entries, in menu order (separators skipped). */
function entryIds(items: MenuEntry[]): string[] {
  return items.flatMap((e) => ('id' in e ? [e.id] : []));
}

/** Right-clicks a row; resolves with the menu the backend received and whether the webview menu was suppressed. */
async function openMenu(id: string): Promise<{ items: MenuEntry[]; prevented: boolean }> {
  const before = menus.length;
  const notPrevented = await fireEvent.contextMenu(row(id));
  await waitFor(() => expect(menus.length).toBe(before + 1));
  return { items: menus[menus.length - 1], prevented: !notPrevented };
}

async function menu(id: string, action: string) {
  const { items } = await openMenu(id);
  const entry = items.find((e) => 'id' in e && e.id === action);
  if (!entry || !('action' in entry)) throw new Error(`no menu entry ${action}`);
  await entry.action();
}

describe('native context menu', () => {
  const ALL = [
    'ctx-copy-curl',
    'ctx-copy-path',
    'ctx-reveal',
    'ctx-new-request',
    'ctx-request-kind',
    'ctx-rename',
    'ctx-duplicate',
    'ctx-save-template',
    'ctx-move-up',
    'ctx-move-down',
    'ctx-open-beside',
    'ctx-open-window',
    'ctx-load-test',
    'expand-all',
    'collapse-all',
    'ctx-delete',
  ];

  it('a request row suppresses the webview menu and opens the native one with every entry in order', async () => {
    await mount();
    const { items, prevented } = await openMenu(LIST);
    expect(prevented).toBe(true);
    expect(entryIds(items).filter((id) => id !== 'ctx-copy-snippet')).toEqual(ALL);
  });

  it('folder and collection rows drop the request-only entries, add Configure…; a collection adds its docs', async () => {
    await mount();
    const rest = ALL.filter(
      (id) =>
        !['ctx-copy-curl', 'ctx-request-kind', 'ctx-save-template', 'ctx-open-beside', 'ctx-open-window', 'ctx-load-test'].includes(id),
    ).flatMap((id) =>
      id === 'ctx-new-request' ? [id, 'ctx-new-template', 'ctx-new-folder'] : [id],
    );
    const noImport = (items: MenuEntry[]) =>
      entryIds(items).filter((id) => id !== 'ctx-import' && id !== 'ctx-export');
    const tail = ['expand-all', 'collapse-all', 'ctx-delete'];
    expect(noImport((await openMenu(ACCOUNT)).items)).toEqual([
      ...rest.slice(0, -3),
      'ctx-run',
      'ctx-load-test',
      'configure',
      ...tail,
    ]);
    expect(noImport((await openMenu(USERS)).items)).toEqual([
      ...rest.slice(0, -3),
      'ctx-run',
      'ctx-load-test',
      'configure',
      'ctx-collection-docs',
      ...tail,
    ]);
  });

  it('entries are labelled from the Fluent keys', async () => {
    await mount();
    const { items } = await openMenu(LIST);
    const labels = Object.fromEntries(
      items.flatMap((e) => ('id' in e && e.id !== 'ctx-copy-snippet' ? [[e.id, e.label]] : [])),
    );
    expect(labels).toEqual({
      'ctx-copy-curl': t('sidebar-copy-curl'),
      'ctx-copy-path': t('sidebar-copy-path'),
      'ctx-reveal': t('sidebar-reveal'),
      'ctx-new-request': t('sidebar-new-request'),
      'ctx-request-kind': t('ctx-request-kind'),
      'ctx-rename': t('sidebar-rename'),
      'ctx-duplicate': t('sidebar-duplicate'),
      'ctx-save-template': t('ctx-save-template'),
      'ctx-move-up': t('sidebar-move-up'),
      'ctx-move-down': t('sidebar-move-down'),
      'ctx-open-beside': t('sidebar-open-beside'),
      'ctx-open-window': t('sidebar-open-window'),
      'ctx-load-test': t('sidebar-load-test'),
      'expand-all': t('sidebar-expand-all'),
      'collapse-all': t('sidebar-collapse-all'),
      'ctx-delete': t('sidebar-delete'),
    });
  });

  it('in Vietnamese the rename entry carries the vi sidebar-rename text', async () => {
    const english = t('sidebar-rename');
    setLang('vi');
    const vietnamese = t('sidebar-rename');
    expect(vietnamese).not.toBe(english);
    await mount();
    const { items } = await openMenu(LIST);
    expect(items.find((e) => 'id' in e && e.id === 'ctx-rename')).toMatchObject({ label: vietnamese });
  });

  it('no menu is drawn in the DOM', async () => {
    await mount();
    await openMenu(LIST);
    await openMenu(USERS);
    expect(document.querySelector('[role="menu"]')).toBeNull();
    expect(document.querySelector('[role="menuitem"]')).toBeNull();
    expect(document.querySelector('[data-testid^="ctx-"]')).toBeNull();
  });

  it('delete on a row inside a multi-row selection removes the whole selection', async () => {
    await mount();
    await fireEvent.click(row(LIST));
    await fireEvent.click(row(REMOVE), { ctrlKey: true, metaKey: true });
    await waitFor(() => expect(row(REMOVE).hasAttribute('data-selected')).toBe(true));
    await menu(REMOVE, 'ctx-delete');
    await waitFor(() => expect(calls('item_delete')).toContainEqual({ ids: [LIST, REMOVE] }));
  });

  it('delete runs on the selection captured when the menu opened, not the selection at run time', async () => {
    await mount();
    await fireEvent.click(row(LOGIN));
    await fireEvent.click(row(REFRESH), { ctrlKey: true, metaKey: true });
    await waitFor(() => expect(row(REFRESH).hasAttribute('data-selected')).toBe(true));
    const { items } = await openMenu(LOGIN);

    await fireEvent.click(row(LOGOUT));
    await waitFor(() => expect(row(LOGIN).hasAttribute('data-selected')).toBe(false));
    const del = items.find((e) => 'id' in e && e.id === 'ctx-delete');
    if (!del || !('action' in del)) throw new Error('no ctx-delete');
    await del.action();
    await waitFor(() => expect(calls('item_delete')).toContainEqual({ ids: [LOGIN, REFRESH] }));
  });

  it('the tree has a stable root test id', async () => {
    await mount();
    expect(byTestId('sidebar-tree').querySelector('[data-testid="tree-row"]')).not.toBeNull();
  });
});

describe('creating folders and collections', () => {
  const NEW = '01HXSIDEN00000000000000N01';
  const empty = (kind: 'Folder' | 'Collection', name: string): TreeNode_Serialize => ({
    id: NEW,
    kind,
    name,
    method: null,
    url: null,
    request_kind: null,
    children: [],
  });

  /** `item_create` answers with the new container added where it was asked for. */
  function createInto() {
    mockCommands({
      ...handlers(),
      item_create: ({ parent, kind, name }: { parent: unknown; kind: 'Folder' | 'Collection'; name: string }) => {
        const node = empty(kind, name);
        if (parent === 'Workspace') return [NEW, { ...TREE, nodes: [...TREE.nodes, node] }];
        const into = (parent as { Collection: string }).Collection;
        return [NEW, { ...TREE, nodes: TREE.nodes.map((n) => (n.id === into ? { ...n, children: [...n.children, node] } : n)) }];
      },
    });
  }

  async function renameField(): Promise<HTMLInputElement> {
    return waitFor(() => {
      const input = row(NEW).querySelector<HTMLInputElement>('[data-testid="tree-rename-input"]');
      if (!input) throw new Error('no rename field');
      return input;
    });
  }

  it('New folder on a collection creates it inside, selects it and starts its rename', async () => {
    createInto();
    await mount();
    await menu(USERS, 'ctx-new-folder');
    expect(calls('item_create')).toContainEqual({
      parent: { Collection: USERS },
      kind: 'Folder',
      name: t('sidebar-folder-new-name'),
      index: null,
    });
    const input = await renameField();
    expect(input.value).toBe(t('sidebar-folder-new-name'));
    expect(row(NEW).hasAttribute('data-selected')).toBe(true);
  });

  it('the + button offers New request, New folder and New collection; the folder goes into the selection', async () => {
    createInto();
    await mount();
    await fireEvent.click(row(USERS));
    await fireEvent.click(byTestId('sidebar-new-request'));
    await waitFor(() => expect(menus).toHaveLength(1));
    const items = menus[0];
    expect(entryIds(items)).toEqual(['new-menu-request', 'new-menu-template', 'new-menu-folder', 'new-menu-collection']);
    const folder = items.find((e) => 'id' in e && e.id === 'new-menu-folder');
    if (!folder || !('action' in folder)) throw new Error('no new-menu-folder');
    await folder.action();
    expect(calls('item_create')).toContainEqual(expect.objectContaining({ parent: { Collection: USERS }, kind: 'Folder' }));
    await renameField();
  });

  it('a right-click on the empty area offers New collection, created at the root and renamed in place', async () => {
    createInto();
    await mount();
    const before = menus.length;
    await fireEvent.contextMenu(byTestId('sidebar-tree'));
    await waitFor(() => expect(menus.length).toBe(before + 1));
    const items = menus[menus.length - 1];
    expect(entryIds(items)).toEqual(['ctx-new-collection']);
    const create = items[0];
    if (!('action' in create)) throw new Error('no action');
    await create.action();
    expect(calls('item_create')).toContainEqual({
      parent: 'Workspace',
      kind: 'Collection',
      name: t('sidebar-collection-new-name'),
      index: null,
    });
    expect((await renameField()).value).toBe(t('sidebar-collection-new-name'));
  });
});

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
    await executeCommand('collapse-all');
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
    await executeCommand('collapse-all');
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
    expect(calls('request_export_snippet')).toContainEqual({ id: LIST, lang: 'curl', resolve: true });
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
    const { items } = await openMenu(USERS);
    const submenu = items.find((e) => 'id' in e && e.id === 'ctx-new-request');
    const http = submenu && 'items' in submenu ? submenu.items.find((e) => 'id' in e && e.id === 'ctx-new-request-http') : undefined;
    if (!http || !('action' in http)) throw new Error('no ctx-new-request-http');
    await http.action();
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

// AC-14.b: Import… is offered on collection and folder rows (the dialog itself is driven in import.test.ts).
describe('ac14_b ctx-import', () => {
  it('ac14_b_ctx_import_is_on_collection_and_folder_rows_only', async () => {
    await mount();
    expect(entryIds((await openMenu(USERS)).items)).toContain('ctx-import');
    expect(entryIds((await openMenu(ACCOUNT)).items)).toContain('ctx-import');
    expect(entryIds((await openMenu(LIST)).items)).not.toContain('ctx-import');
  });

  it('ac14_b_ctx_import_is_labelled_sidebar_import', async () => {
    await mount();
    const { items } = await openMenu(USERS);
    expect(items.find((e) => 'id' in e && e.id === 'ctx-import')).toMatchObject({ label: t('sidebar-import') });
    expect(hasMessage('en', 'sidebar-import')).toBe(true);
    expect(hasMessage('vi', 'sidebar-import')).toBe(true);
  });
});

// AC-14.d / AC-14.e: Copy as code… on request rows; Export to Postman… on collection and folder rows
// (the dialog and the export itself are driven through the app in export/export.test.ts).
describe('ac14_d_e snippet and export entries', () => {
  it('ac14_d_ctx_copy_snippet_is_on_request_rows_only', async () => {
    await mount();
    expect(entryIds((await openMenu(LIST)).items)).toContain('ctx-copy-snippet');
    expect(entryIds((await openMenu(USERS)).items)).not.toContain('ctx-copy-snippet');
    expect(entryIds((await openMenu(ACCOUNT)).items)).not.toContain('ctx-copy-snippet');
  });

  it('ac14_e_ctx_export_is_on_collection_and_folder_rows_only', async () => {
    await mount();
    expect(entryIds((await openMenu(USERS)).items)).toContain('ctx-export');
    expect(entryIds((await openMenu(ACCOUNT)).items)).toContain('ctx-export');
    expect(entryIds((await openMenu(LIST)).items)).not.toContain('ctx-export');
  });

  for (const [id, row, key] of [
    ['ctx-copy-snippet', LIST, 'sidebar-copy-snippet'],
    ['ctx-export', USERS, 'sidebar-export'],
  ] as const) {
    it(`ac14_f_${id.replaceAll('-', '_')}_is_labelled_${key.replaceAll('-', '_')}_in_en_and_vi`, async () => {
      expect(hasMessage('en', key)).toBe(true);
      expect(hasMessage('vi', key)).toBe(true);
      await mount();
      const { items } = await openMenu(row);
      expect(items.find((e) => 'id' in e && e.id === id)).toMatchObject({ label: t(key) });
    });
  }
});

describe('delete and undo', () => {
  it('delete shows a status message whose Undo restores with the receipt token', async () => {
    await mount();
    await menu(LIST, 'ctx-delete');
    await waitFor(() => expect(calls('item_delete')).toContainEqual({ ids: [LIST] }));
    await waitFor(() => byTestId('status-message-undo'));
    await fireEvent.click(byTestId('status-message-undo'));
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

describe('selection follows the request tabs', () => {
  const selectedRows = () =>
    Array.from(document.querySelectorAll<HTMLElement>('[data-testid="tree-row"][data-selected]')).map((r) => r.dataset.id);

  it('closing the last tab leaves no row selected, even after the active row was clicked again', async () => {
    tabs.closeAll();
    await mount();
    await fireEvent.click(row(LIST));
    await fireEvent.click(row(REMOVE), { ctrlKey: true, metaKey: true });
    await fireEvent.click(row(LIST));
    await waitFor(() => expect(selectedRows()).toEqual([LIST]));

    tabs.closeAll();
    await waitFor(() => expect(selectedRows()).toEqual([]));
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
      expect(document.querySelector('[data-testid="error-card"][data-code="workspace.read_only"]')).not.toBeNull(),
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
      expect(calls('item_move')).toContainEqual({
        ids: [LIST, REMOVE],
        parent: { Folder: ACCOUNT },
        index: 2,
      }),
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
      expect(calls('item_move')).toContainEqual({
        ids: [LOGIN, LIST],
        parent: { Folder: ACCOUNT },
        index: 1,
      }),
    );
  });

  /** A drag transfer the handlers can write to and read back. */
  function transfer() {
    const store = new Map<string, string>();
    return {
      setData: (type: string, value: string) => void store.set(type, value),
      getData: (type: string) => store.get(type) ?? '',
      clearData: () => store.clear(),
      get types() {
        return [...store.keys()];
      },
      effectAllowed: 'all',
      dropEffect: 'move',
    };
  }

  /** Drags `from` over `to` at fraction `f` of its 28 px height (jsdom has no layout), then drops when `release`. */
  async function dragTo(from: string, to: string, f: number, release = true) {
    const dataTransfer = transfer();
    const target = row(to);
    target.getBoundingClientRect = () => ({ top: 0, bottom: 28, left: 0, right: 200, height: 28, width: 200, x: 0, y: 0, toJSON: () => ({}) });
    await fireEvent.dragStart(row(from), { dataTransfer });
    for (const kind of ['dragOver', 'drop'] as const) {
      if (kind === 'drop' && !release) break;
      const ev = createEvent[kind](target, { dataTransfer });
      Object.defineProperty(ev, 'clientY', { value: f * 28 });
      await fireEvent(target, ev);
    }
    return target;
  }

  it('the lower half of a request row drops after it', async () => {
    await mount();
    await fireEvent.click(row(LIST));
    const target = await dragTo(LIST, LOGIN, 0.8, false);
    expect(target.classList.contains('drop-after')).toBe(true);
    await fireEvent.dragEnd(row(LIST));
    expect(calls('item_move')).toHaveLength(0);
    await dragTo(LIST, LOGIN, 0.8);
    await waitFor(() => expect(calls('item_move')).toContainEqual({ ids: [LIST], parent: { Folder: ACCOUNT }, index: 1 }));
  });

  it('a folder row takes before at its top edge, the middle as into its end, and its bottom edge as first inside when open', async () => {
    await mount();
    await fireEvent.click(row(LIST));
    await dragTo(LIST, ACCOUNT, 0.1);
    await waitFor(() => expect(calls('item_move')).toContainEqual({ ids: [LIST], parent: { Collection: AUTH }, index: 0 }));
    await dragTo(LIST, ACCOUNT, 0.5);
    await waitFor(() => expect(calls('item_move')).toContainEqual({ ids: [LIST], parent: { Folder: ACCOUNT }, index: 3 }));
    await dragTo(LIST, ACCOUNT, 0.9);
    await waitFor(() => expect(calls('item_move')).toContainEqual({ ids: [LIST], parent: { Folder: ACCOUNT }, index: 0 }));
  });

  it('a folder never drops into its own child, and a collection only beside another collection', async () => {
    await mount();
    // A drag from an unselected row drags that row alone.
    const child = await dragTo(ACCOUNT, LOGIN, 0.2);
    expect(child.classList.contains('drop-before')).toBe(false);
    await dragTo(USERS, LOGIN, 0.2);
    await dragTo(USERS, AUTH, 0.2);
    await waitFor(() => expect(calls('item_move')).toContainEqual({ ids: [USERS], parent: 'Workspace', index: 0 }));
    expect(calls('item_move')).toHaveLength(1);
  });
});

describe('collapse keeps the folder in place', () => {
  it('collapsing a folder near the end of the list leaves room below so the scroll position does not move', async () => {
    await mount();
    const viewport = document.querySelector<HTMLElement>('.side-tree .viewport')!;
    const track = () => parseFloat(document.querySelector<HTMLElement>('.side-tree .track')!.style.blockSize);
    const full = track();
    viewport.scrollTop = full;
    await fireEvent.scroll(viewport);
    await fireEvent.click(row(ACCOUNT));
    await waitFor(() => expect(visibleIds()).not.toContain(LOGIN));
    // jsdom assumes an 800 px viewport: the track has to reach scrollTop + 800 or a browser would clamp.
    await waitFor(() => expect(track()).toBeGreaterThanOrEqual(full + 800));
    expect(viewport.scrollTop).toBe(full);
    // Scrolling back to the top keeps only the room the viewport still shows.
    viewport.scrollTop = 0;
    await fireEvent.scroll(viewport);
    await waitFor(() => expect(track()).toBeLessThanOrEqual(800));
  });
});

describe('inline rename', () => {
  it('the rename field in the selected (accent) row sets its own field background, --fg text and an accent edge', async () => {
    await mount();
    await menu(LIST, 'ctx-rename');
    const input = (await waitFor(() => byTestId('tree-rename-input'))) as HTMLInputElement;
    // The row it sits in paints white text on the accent; the field must not inherit it.
    const rules = parseCss(source('lib/components/sidebar/Sidebar.svelte').match(/<style[^>]*>([\s\S]*?)<\/style>/)![1]);
    const applies = (sel: string) => {
      try {
        return input.matches(sel.replace(/:global\(([^)]*)\)/g, '$1').trim());
      } catch {
        return false;
      }
    };
    const decls = rules.filter((r) => r.at.length === 0 && r.selector.split(',').some(applies)).flatMap((r) => r.decls);
    const value = (prop: string) => decls.filter((d) => d.prop === prop).at(-1)?.value.trim();
    expect(value('color')).toBe('var(--fg)');
    expect(value('background-color')).toBe('var(--bg)');
    expect(value('background-image')).toBe('linear-gradient(var(--field-bg), var(--field-bg))');
    expect(value('box-shadow')).toMatch(/var\(--accent\)$/);
  });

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

const splitSource = Object.values(
  import.meta.glob('../layout/SplitPane.svelte', { query: '?raw', import: 'default', eager: true }) as Record<
    string,
    string
  >,
)[0];

/**
 * SplitPane's own stylesheet, compiled by Svelte with the scope class of the mounted instance, so
 * jsdom's cascade applies it exactly as the browser would (Vitest drops component CSS otherwise).
 */
function injectSplitPaneCss(scope: string): HTMLStyleElement {
  const { css } = compile(splitSource, {
    filename: 'SplitPane.svelte',
    css: 'external',
    cssHash: () => scope,
  });
  const style = document.createElement('style');
  style.textContent = css?.code ?? '';
  document.head.append(style);
  return style;
}

describe('splitter cursor', () => {
  const pane = createRawSnippet(() => ({ render: () => '<div></div>' }));

  it('the splitter keeps row-resize when stacked and col-resize side by side', () => {
    for (const [orientation, cursor] of [
      ['Horizontal', 'row-resize'],
      ['Vertical', 'col-resize'],
    ] as const) {
      render(SplitPane, { orientation, ratio: 0.5, oncommit: () => {}, first: pane, second: pane });
      const splitter = byTestId('splitter');
      const scope = [...splitter.classList].find((c) => c.startsWith('svelte-'));
      expect(scope).toBeDefined();
      const style = injectSplitPaneCss(scope!);
      expect(getComputedStyle(splitter).cursor).toBe(cursor);
      style.remove();
      cleanup();
    }
  });
});
