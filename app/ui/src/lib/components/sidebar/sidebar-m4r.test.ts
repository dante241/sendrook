// The sidebar on the macOS design: section switcher, filter (accent-insensitive match ranges, count,
// clear, empty state), ⌘/⇧-click selection with blocks, the open request, child counts, the
// expand/collapse commands, the drag ghost, and delete to the Trash with Undo.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { TreeNode_Serialize, WorkspaceTree_Serialize } from '../../bindings';
import { availability, executeCommand, registerCommands } from '../../commands';
import { setLang, t } from '../../i18n';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { notify } from '../../stores/notify';
import { tabs } from '../../stores/tabs';
import { view } from '../../stores/view';
import StatusMessage from '../../ui/StatusMessage.svelte';
import { matchFilter, splitByRanges } from './filter';
import Sidebar from './Sidebar.svelte';

const AUTH = '01HXM4RSC00000000000000C01';
const ACCOUNT = '01HXM4RSF00000000000000F01';
const LOGIN = '01HXM4RSR00000000000000R01';
const LOGOUT = '01HXM4RSR00000000000000R02';
const REFRESH = '01HXM4RSR00000000000000R03';
const USERS = '01HXM4RSC00000000000000C02';
const LIST = '01HXM4RSR00000000000000R04';
const REMOVE = '01HXM4RSR00000000000000R05';

const request = (id: string, name: string, method: string, url: string): TreeNode_Serialize => ({
  id,
  kind: 'Request',
  name,
  method,
  url,
  request_kind: 'http',
  children: [],
});
const group = (id: string, kind: 'Collection' | 'Folder', name: string, children: TreeNode_Serialize[]): TreeNode_Serialize => ({
  id,
  kind,
  name,
  method: null,
  url: null,
  request_kind: null,
  children,
});

const TREE: WorkspaceTree_Serialize = {
  root: '/w',
  name: 'M4R',
  read_only: false,
  nodes: [
    group(AUTH, 'Collection', 'Auth', [
      group(ACCOUNT, 'Folder', 'Account', [
        request(LOGIN, 'Đăng nhập', 'POST', 'https://api.x/login'),
        request(LOGOUT, 'Logout', 'POST', 'https://api.x/logout'),
        request(REFRESH, 'Refresh', 'POST', 'https://api.x/refresh'),
      ]),
    ]),
    group(USERS, 'Collection', 'Users', [
      request(LIST, 'List users', 'GET', 'https://api.x/users'),
      request(REMOVE, 'Delete user', 'DELETE', 'https://api.x/users/1'),
    ]),
  ],
};

const UNDO = 11;
const MAC = /Mac/i.test(navigator.platform);

let warnings: unknown[] = [];

beforeEach(() => {
  warnings = [];
  mockCommands({
    workspace_tree: () => TREE,
    item_delete: () => ({ undo: UNDO, tree: TREE, warnings }),
    item_restore: () => TREE,
    item_move: () => TREE,
    response_close: () => null,
  });
  setMenuBackend(async () => {});
});

afterEach(() => {
  cleanup();
  notify.clear();
  tabs.restore([], null);
  view.set('requests');
  setMenuBackend(null);
  setLang('en');
});

const one = (testid: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="tree-row"]'));
const ids = () => rows().map((r) => r.dataset.id ?? '');
function row(id: string): HTMLElement {
  const el = rows().find((r) => r.dataset.id === id);
  if (!el) throw new Error(`no tree row ${id}`);
  return el;
}
/** Element `testid` once it is rendered. */
function present(testid: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(testid);
    if (!el) throw new Error(`no ${testid}`);
    return el;
  });
}
const selectedIds = () => rows().filter((r) => r.getAttribute('aria-selected') === 'true').map((r) => r.dataset.id);
const modClick = (el: HTMLElement) => fireEvent.click(el, { metaKey: MAC, ctrlKey: !MAC });

async function mount() {
  const view = render(Sidebar);
  render(StatusMessage);
  await waitFor(() => expect(ids()).toContain(LIST));
  return view;
}

async function filter(text: string) {
  await fireEvent.input(one('sidebar-filter')!, { target: { value: text } });
}

describe('matchFilter', () => {
  it('marks the accent-insensitive match on the original name, in UTF-16 units', () => {
    expect(matchFilter({ name: 'Đăng nhập', url: null, method: 'POST' }, 'dang')).toEqual({ match: true, ranges: [[0, 4]] });
    expect(matchFilter({ name: 'Đăng nhập', url: null, method: 'POST' }, ' NHAP ')).toEqual({ match: true, ranges: [[5, 9]] });
  });

  it('keeps combining marks of a decomposed name inside the range', () => {
    const decomposed = 'Đăng nhập'.normalize('NFD');
    const { ranges } = matchFilter({ name: decomposed, url: null, method: null }, 'dang');
    expect(decomposed.slice(...ranges[0]).normalize('NFC')).toBe('Đăng');
  });

  it('lists every occurrence and leaves the rest of the name unmarked', () => {
    const { ranges } = matchFilter({ name: 'user users', url: null, method: null }, 'user');
    expect(ranges).toEqual([
      [0, 4],
      [5, 9],
    ]);
    expect(splitByRanges('user users', ranges)).toEqual([
      { text: 'user', hit: true },
      { text: ' ', hit: false },
      { text: 'user', hit: true },
      { text: 's', hit: false },
    ]);
  });

  it('matches the method only exactly and the URL as a substring, without ranges on the name', () => {
    const del = { name: 'Remove', url: 'https://api.x/users/1', method: 'DELETE' };
    expect(matchFilter(del, 'delete')).toEqual({ match: true, ranges: [] });
    expect(matchFilter(del, 'dele').match).toBe(false);
    expect(matchFilter(del, '/users')).toEqual({ match: true, ranges: [] });
    expect(matchFilter({ name: 'Delete user', url: null, method: 'GET' }, 'delete').ranges).toEqual([[0, 6]]);
  });

  it('an empty or blank query matches everything without ranges', () => {
    expect(matchFilter({ name: 'Any', url: null, method: null }, '  ')).toEqual({ match: true, ranges: [] });
  });
});

describe('switcher', () => {
  it('offers Collections, Environments and History, and switches the content view', async () => {
    await mount();
    const sw = one('sidebar-switcher')!;
    expect(sw.classList.contains('seg')).toBe(true);
    expect(sw.classList.contains('nav')).toBe(true);
    expect(Array.from(sw.querySelectorAll('button')).map((b) => b.dataset.testid)).toEqual([
      'sidebar-view-collections',
      'sidebar-view-environments',
      'sidebar-view-history',
    ]);
    expect(one('sidebar-view-collections')!.getAttribute('aria-pressed')).toBe('true');
    await fireEvent.click(one('sidebar-view-environments')!);
    expect(get(view)).toBe('environments');
    await fireEvent.click(one('sidebar-view-collections')!);
    expect(get(view)).toBe('requests');
  });
});

describe('filter', () => {
  it('marks the match, counts matching requests and keeps the parents of a hit', async () => {
    await mount();
    expect(one('sidebar-filter-count')).toBeNull();
    await filter('dang');
    await waitFor(() => expect(ids()).toEqual([AUTH, ACCOUNT, LOGIN]));
    expect(row(LOGIN).querySelector('mark.hl')?.textContent).toBe('Đăng');
    expect(one('sidebar-filter-count')!.textContent).toBe('1');
    expect(row(ACCOUNT).getAttribute('aria-expanded')).toBe('true');
    expect(one('tree-row-count', row(ACCOUNT))!.textContent).toBe('1');
  });

  it('counts only requests, and a method filter marks nothing', async () => {
    await mount();
    await filter('post');
    await waitFor(() => expect(ids()).toEqual([AUTH, ACCOUNT, LOGIN, LOGOUT, REFRESH]));
    expect(one('sidebar-filter-count')!.textContent).toBe('3');
    expect(document.querySelector('mark')).toBeNull();
  });

  it('the clear button empties the field and brings back the whole tree', async () => {
    await mount();
    const full = ids();
    await filter('dang');
    await waitFor(() => expect(ids()).toHaveLength(3));
    await fireEvent.click(one('sidebar-filter-clear')!);
    await waitFor(() => expect(ids()).toEqual(full));
    expect(one('sidebar-filter-count')).toBeNull();
    expect((one('sidebar-filter') as HTMLInputElement).value).toBe('');
  });

  it('no match shows the empty state with Clear Filter', async () => {
    await mount();
    await filter('zzz');
    const empty = await present('sidebar-no-match');
    expect(empty.classList.contains('side-empty')).toBe(true);
    expect(empty.textContent).toContain(t('sidebar-no-match', { query: 'zzz' }));
    expect(rows()).toHaveLength(0);
    await fireEvent.click(one('sidebar-clear-filter')!);
    await waitFor(() => expect(ids()).toContain(LIST));
    expect(one('sidebar-no-match')).toBeNull();
  });
});

describe('selection', () => {
  it('⇧-click selects the visible range from the anchor; adjacent selected rows form a block', async () => {
    await mount();
    await fireEvent.click(row(LOGOUT));
    await fireEvent.click(row(LIST), { shiftKey: true });
    expect(selectedIds()).toEqual([LOGOUT, REFRESH, USERS, LIST]);
    expect([LOGOUT, REFRESH, USERS, LIST].map((id) => row(id).dataset.block)).toEqual(['first', 'middle', 'middle', 'last']);
    // The range runs from the anchor, so ⇧-clicking above it turns the range around.
    await fireEvent.click(row(LOGIN), { shiftKey: true });
    expect(selectedIds()).toEqual([LOGIN, LOGOUT]);
  });

  it('⌘-click toggles one row and splits a block into singles', async () => {
    await mount();
    await fireEvent.click(row(LOGIN));
    await fireEvent.click(row(REFRESH), { shiftKey: true });
    await modClick(row(LOGOUT));
    expect(selectedIds()).toEqual([LOGIN, REFRESH]);
    expect([row(LOGIN).dataset.block, row(REFRESH).dataset.block]).toEqual(['single', 'single']);
    expect(row(LOGOUT).dataset.block).toBeUndefined();
    await modClick(row(LOGOUT));
    expect(selectedIds()).toEqual([LOGIN, LOGOUT, REFRESH]);
  });

  it('the open request is aria-current and drawn on; rows picked besides it are tinted', async () => {
    await mount();
    tabs.openPinned(LIST);
    await waitFor(() => expect(row(LIST).getAttribute('aria-current')).toBe('true'));
    expect(row(LIST).classList.contains('on')).toBe(true);
    await modClick(row(REMOVE));
    expect(row(REMOVE).getAttribute('aria-selected')).toBe('true');
    expect(row(REMOVE).classList.contains('multi')).toBe(true);
    expect(row(REMOVE).hasAttribute('aria-current')).toBe(false);
    expect(rows().filter((r) => r.getAttribute('aria-current') === 'true').map((r) => r.dataset.id)).toEqual([LIST]);
  });
});

describe('rows', () => {
  it('folders and collections show their direct child count; requests a method badge', async () => {
    await mount();
    expect(one('tree-row-count', row(AUTH))!.textContent).toBe('1');
    expect(one('tree-row-count', row(ACCOUNT))!.textContent).toBe('3');
    expect(one('tree-row-count', row(USERS))!.textContent).toBe('2');
    expect(one('tree-row-count', row(LIST))).toBeNull();
    expect(row(LIST).querySelector('.meth.m-get')).not.toBeNull();
    expect(row(REMOVE).querySelector('.meth.m-del')).not.toBeNull();
    expect(row(LIST).classList.contains('row')).toBe(true);
  });

  it('lays folder and request rows on one lead grid: chevron column, icon column, then the name', async () => {
    await mount();
    // Account (a folder) and List users (a request) sit at one depth.
    expect(row(ACCOUNT).getAttribute('aria-level')).toBe(row(LIST).getAttribute('aria-level'));
    expect(row(ACCOUNT).style.paddingInlineStart).toBe(row(LIST).style.paddingInlineStart);
    const lead = (el: HTMLElement) => Array.from(el.children, (c) => c.classList);
    const [fChev, fIcon, fName] = lead(row(ACCOUNT));
    const [rChev, rIcon, rName] = lead(row(LIST));
    expect(fChev.contains('chevron') && rChev.contains('chevron')).toBe(true);
    // A request keeps the chevron column, empty.
    expect(one('tree-row-chevron', row(ACCOUNT))!.querySelector('svg')).not.toBeNull();
    expect(one('tree-row-chevron', row(LIST))!.childElementCount).toBe(0);
    expect(fIcon.contains('lead')).toBe(true);
    expect(rIcon.contains('meth')).toBe(true);
    expect(fName.contains('name') && rName.contains('name')).toBe(true);
  });

  it('dragging a row draws a ghost with its name', async () => {
    await mount();
    await fireEvent.pointerDown(row(REMOVE), { button: 0, pointerId: 1, clientX: 10, clientY: 10 });
    await fireEvent.pointerMove(row(REMOVE), { pointerId: 1, buttons: 1, clientX: 40, clientY: 30 });
    const ghost = document.querySelector('.ghost');
    expect(ghost?.textContent).toContain('Delete user');
    expect(row(REMOVE).classList.contains('dragging')).toBe(true);
    await fireEvent.pointerUp(row(REMOVE), { pointerId: 1, button: 0 });
    expect(document.querySelector('.ghost')).toBeNull();
  });
});

describe('commands', () => {
  it('New Request in the + menu runs the new-request command when nothing is selected', async () => {
    const run = vi.fn();
    const off = registerCommands({ 'new-request': { run } });
    const shown: MenuEntry[][] = [];
    setMenuBackend(async (items) => void shown.push(items));
    try {
      await mount();
      await fireEvent.click(one('sidebar-new-request')!);
      await waitFor(() => expect(shown).toHaveLength(1));
      const submenu = shown[0].find((e) => 'id' in e && e.id === 'new-menu-request');
      const entry = submenu && 'items' in submenu ? submenu.items.find((e) => 'id' in e && e.id === 'new-menu-request-http') : undefined;
      if (!entry || !('action' in entry)) throw new Error('no new-menu-request-http');
      await entry.action();
      await waitFor(() => expect(run).toHaveBeenCalledTimes(1));
    } finally {
      off();
    }
  });

  it('expand-all and collapse-all are commands while the sidebar is mounted, with no buttons', async () => {
    const { unmount } = await mount();
    expect(one('expand-all')).toBeNull();
    expect(one('collapse-all')).toBeNull();
    await executeCommand('collapse-all');
    await waitFor(() => expect(ids()).toEqual([AUTH, USERS]));
    await executeCommand('expand-all');
    await waitFor(() => expect(ids()).toContain(LOGIN));
    unmount();
    expect(availability('expand-all').enabled).toBe(false);
    expect(availability('collapse-all').enabled).toBe(false);
  });
});

describe('delete', () => {
  it('Delete on the selection moves it to the Trash without asking; Undo restores once', async () => {
    await mount();
    await fireEvent.click(row(LIST));
    await modClick(row(REMOVE));
    await fireEvent.keyDown(row(REMOVE), { key: 'Delete' });
    await waitFor(() => expect(calls('item_delete')).toEqual([{ ids: [LIST, REMOVE] }]));
    expect(document.querySelector('[role="alertdialog"]')).toBeNull();
    const msg = await present('status-message');
    expect(msg.textContent).toContain('2 requests moved to Trash');
    await fireEvent.click(one('status-message-undo', msg)!);
    await waitFor(() => expect(calls('item_restore')).toEqual([{ undo: UNDO }]));
  });

  it('Delete on a focused row outside the selection removes only that row', async () => {
    await mount();
    await fireEvent.click(row(LIST));
    row(LOGIN).focus();
    await fireEvent.keyDown(row(LOGIN), { key: 'Delete' });
    await waitFor(() => expect(calls('item_delete')).toEqual([{ ids: [LOGIN] }]));
  });

  it('Delete on a focused row with nothing selected removes that row', async () => {
    await mount();
    expect(selectedIds()).toEqual([]);
    row(REFRESH).focus();
    await fireEvent.keyDown(row(REFRESH), { key: 'Delete' });
    await waitFor(() => expect(calls('item_delete')).toEqual([{ ids: [REFRESH] }]));
    expect((await present('status-message')).textContent).toContain('1 request moved to Trash');
  });

  it('without the Trash the message adds the translated warning and keeps Undo', async () => {
    warnings = [{ code: 'workspace.trash_unavailable', args: { path: '/w/users/list.req.yaml' }, message: 'm' }];
    await mount();
    await fireEvent.click(row(LIST));
    await fireEvent.keyDown(row(LIST), { key: 'Delete' });
    const msg = await present('status-message');
    expect(msg.textContent).toContain('1 request moved to Trash');
    expect(msg.textContent).toContain(t('workspace-trash_unavailable', { path: '/w/users/list.req.yaml' }));
    expect(one('status-message-undo', msg)).not.toBeNull();
    expect(one('status-message-warnings', msg)).not.toBeNull();
    expect(calls('item_restore')).toEqual([]);
  });
});
