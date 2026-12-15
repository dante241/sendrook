// T16 — keyboard access to the request tree (AC-22.b/c/d), its native row menu (AC-10.a, AC-22.c,
// AC-23.d) and the splitter regression (AC-22.f). Black-box: DOM roles/testids, the menu backend and
// the IPC log only.

import { FluentBundle, FluentResource } from '@fluent/bundle';
import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { TreeNode_Serialize, WorkspaceTree_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import type { CommandName } from '../../ipc';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { tabs } from '../../stores/tabs';
import { notify } from '../../stores/notify';
import SplitPane from '../layout/SplitPane.svelte';
import Sidebar from './Sidebar.svelte';

const AUTH = '01HXKEYSC00000000000000C01';
const ACCOUNT = '01HXKEYSF00000000000000F01';
const LOGIN = '01HXKEYSR00000000000000R01';
const LOGOUT = '01HXKEYSR00000000000000R02';
const REFRESH = '01HXKEYSR00000000000000R03';
const USERS = '01HXKEYSC00000000000000C02';
const LIST = '01HXKEYSR00000000000000R04';
const REMOVE = '01HXKEYSR00000000000000R05';

function request(id: string, name: string, method: string, url: string): TreeNode_Serialize {
  return { id, kind: 'Request', name, method, url, request_kind: 'http', children: [] };
}

function container(id: string, kind: 'Collection' | 'Folder', name: string, children: TreeNode_Serialize[]) {
  return { id, kind, name, method: null, url: null, request_kind: null, children } as TreeNode_Serialize;
}

const TREE: WorkspaceTree_Serialize = {
  root: '/w',
  name: 'Keys WS',
  read_only: false,
  nodes: [
    container(AUTH, 'Collection', 'Auth', [
      container(ACCOUNT, 'Folder', 'Account', [
        request(LOGIN, 'Login', 'POST', 'https://api.x/login'),
        request(LOGOUT, 'Logout', 'POST', 'https://api.x/logout'),
        request(REFRESH, 'Refresh', 'POST', 'https://api.x/refresh'),
      ]),
    ]),
    container(USERS, 'Collection', 'Users', [
      request(LIST, 'List users', 'GET', 'https://api.x/users'),
      request(REMOVE, 'Delete user', 'DELETE', 'https://api.x/users/1'),
    ]),
  ],
};

/** Visible order with everything expanded. */
const ORDER = [AUTH, ACCOUNT, LOGIN, LOGOUT, REFRESH, USERS, LIST, REMOVE];

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

function handlers(tree: WorkspaceTree_Serialize): Handlers {
  return {
    workspace_tree: () => tree,
    item_move: () => tree,
    item_path: () => '/w/x.req.yaml',
    item_reveal: () => null,
    request_export_snippet: () => ({ text: 'curl', warnings: [] }),
  };
}

/** Every menu handed to the native backend, newest last. */
let menus: MenuEntry[][];

beforeEach(() => {
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText: vi.fn(() => Promise.resolve()) },
    configurable: true,
  });
  tabs.closeAll();
  mockCommands(handlers(TREE));
  menus = [];
  setMenuBackend(async (items) => {
    menus.push(items);
  });
});

afterEach(() => {
  cleanup();
  tabs.closeAll();
  notify.clear();
  setMenuBackend(null);
  setLang('en');
});

const rowEls = () => Array.from(document.querySelectorAll<HTMLElement>('[role="treeitem"]'));
const visibleIds = () => rowEls().map((r) => r.dataset.id ?? '');

function row(id: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(`[role="treeitem"][data-id="${id}"]`);
  if (!el) throw new Error(`no tree row ${id}`);
  return el;
}

const focusedId = () => (document.activeElement as HTMLElement | null)?.dataset?.id;

type Callbacks = {
  onopenbeside: Mock<(id: string) => void>;
  onopenwindow: Mock<(id: string) => void>;
  oncollectiondocs: Mock<(id: string) => void>;
};

/** Renders the sidebar and puts keyboard focus on the tree's tab stop (the roving row). */
async function mount(expectId = AUTH): Promise<Callbacks> {
  const cb: Callbacks = {
    onopenbeside: vi.fn<(id: string) => void>(),
    onopenwindow: vi.fn<(id: string) => void>(),
    oncollectiondocs: vi.fn<(id: string) => void>(),
  };
  render(Sidebar, { ...cb });
  await waitFor(() => expect(visibleIds()).toContain(expectId));
  const stop = rowEls().find((r) => r.getAttribute('tabindex') === '0');
  if (!stop) throw new Error('the tree has no tab stop row');
  stop.focus();
  return cb;
}

/** Presses `key` on the focused element. */
async function press(key: string, init: KeyboardEventInit = {}) {
  const target = document.activeElement ?? document.body;
  await fireEvent.keyDown(target, { key, ...init });
}

async function expectFocus(id: string) {
  await waitFor(() => expect(focusedId()).toBe(id));
}

/** Moves keyboard focus to `id` by walking down from the first row. */
async function walkTo(id: string) {
  await press('Home');
  await expectFocus(ORDER[0]);
  for (const next of ORDER.slice(1, ORDER.indexOf(id) + 1)) {
    await press('ArrowDown');
    await expectFocus(next);
  }
}

function entryIds(items: MenuEntry[]): string[] {
  return items.flatMap((e) => ('id' in e ? [e.id] : []));
}

function entry(items: MenuEntry[], id: string) {
  const found = items.find((e) => 'id' in e && e.id === id);
  if (!found || !('action' in found)) throw new Error(`no menu entry ${id}`);
  return found;
}

/** Shift+F10 on the focused row; resolves with the menu the native backend received. */
async function keyboardMenu(): Promise<MenuEntry[]> {
  const before = menus.length;
  await press('F10', { shiftKey: true });
  await waitFor(() => expect(menus.length).toBe(before + 1));
  return menus[menus.length - 1];
}

const REQUEST_MENU = [
  'ctx-copy-curl',
  'ctx-copy-snippet',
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
const FOLDER_MENU = [
  'ctx-copy-path',
  'ctx-reveal',
  'ctx-new-request',
  'ctx-new-template',
  'ctx-new-folder',
  'ctx-import',
  'ctx-export',
  'ctx-rename',
  'ctx-duplicate',
  'ctx-move-up',
  'ctx-move-down',
  'ctx-run',
  'ctx-load-test',
  'configure',
  'expand-all',
  'collapse-all',
  'ctx-delete',
];

/** The move puts `id` one place up (`-1`) or down (`1`) among the children of `parentId`, whether the
 *  index counts the siblings before or after the moved item is taken out. */
function expectOneStep(call: unknown, id: string, parentId: string, from: number, step: -1 | 1) {
  const c = call as { ids: string[]; parent: unknown; index: number };
  expect(c.ids).toEqual([id]);
  expect(JSON.stringify(c.parent)).toContain(parentId);
  expect(step === -1 ? [from - 1] : [from + 1, from + 2]).toContain(c.index);
}

describe('AC-22.b tree keyboard navigation with a roving tabindex', () => {
  it('ac22_b_exactly_one_row_is_the_tab_stop', async () => {
    await mount();
    const stops = rowEls().filter((r) => r.getAttribute('tabindex') === '0');
    expect(stops).toHaveLength(1);
    expect(rowEls().filter((r) => r.getAttribute('tabindex') !== '0').every((r) => r.getAttribute('tabindex') === '-1')).toBe(
      true,
    );
  });

  it('ac22_b_arrow_down_and_up_move_focus_to_the_next_and_previous_visible_row', async () => {
    await mount();
    await press('Home');
    await expectFocus(AUTH);
    await press('ArrowDown');
    await expectFocus(ACCOUNT);
    await press('ArrowDown');
    await expectFocus(LOGIN);
    await press('ArrowUp');
    await expectFocus(ACCOUNT);
  });

  it('ac22_b_the_focused_row_has_tabindex_0_and_every_other_row_minus_1', async () => {
    await mount();
    await walkTo(LOGOUT);
    expect(row(LOGOUT).getAttribute('tabindex')).toBe('0');
    for (const r of rowEls().filter((r) => r.dataset.id !== LOGOUT)) expect(r.getAttribute('tabindex')).toBe('-1');
  });

  it('ac22_b_arrow_left_collapses_an_open_folder_and_arrow_down_skips_its_hidden_children', async () => {
    await mount();
    await walkTo(ACCOUNT);
    await press('ArrowLeft');
    await waitFor(() => expect(row(ACCOUNT).getAttribute('aria-expanded')).toBe('false'));
    expect(visibleIds()).not.toContain(LOGIN);
    expect(focusedId()).toBe(ACCOUNT);
    await press('ArrowDown');
    await expectFocus(USERS);
  });

  it('ac22_b_arrow_right_opens_a_closed_folder_then_moves_to_its_first_child', async () => {
    await mount();
    await walkTo(ACCOUNT);
    await press('ArrowLeft');
    await waitFor(() => expect(row(ACCOUNT).getAttribute('aria-expanded')).toBe('false'));

    await press('ArrowRight');
    await waitFor(() => expect(row(ACCOUNT).getAttribute('aria-expanded')).toBe('true'));
    expect(visibleIds()).toContain(LOGIN);
    if (focusedId() === ACCOUNT) await press('ArrowRight');
    await expectFocus(LOGIN);
  });

  it('ac22_b_arrow_left_on_a_child_moves_focus_to_its_parent', async () => {
    await mount();
    await walkTo(LOGOUT);
    await press('ArrowLeft');
    await expectFocus(ACCOUNT);
    expect(row(ACCOUNT).getAttribute('aria-expanded')).toBe('true');
  });

  it('ac22_b_home_and_end_go_to_the_first_and_last_visible_row', async () => {
    await mount();
    await press('End');
    await expectFocus(REMOVE);
    expect(row(REMOVE).getAttribute('tabindex')).toBe('0');
    await press('Home');
    await expectFocus(AUTH);
    expect(row(AUTH).getAttribute('tabindex')).toBe('0');
  });

  it('ac22_b_enter_opens_the_focused_request', async () => {
    await mount();
    await walkTo(LIST);
    await press('Enter');
    // D8: tab ids are UI-generated; compare the request the active tab shows.
    await waitFor(() => expect(get(tabs).items.find((t) => t.id === get(tabs).active)?.requestId).toBe(LIST));
    expect(get(tabs).items.map((t) => t.requestId)).toContain(LIST);
  });
});

describe('AC-22.c keyboard row menu and reorder', () => {
  it('ac22_c_shift_f10_opens_the_native_menu_of_the_focused_row', async () => {
    await mount();
    await walkTo(LIST);
    const items = await keyboardMenu();
    expect(entryIds(items)).toEqual(REQUEST_MENU);
    await entry(items, 'ctx-copy-path').action();
    await waitFor(() => expect(calls('item_path')).toEqual([{ id: LIST }]));
    expect(document.querySelector('[role="menu"]')).toBeNull();
  });

  it('ac22_c_folder_and_collection_menus_drop_the_request_only_entries', async () => {
    await mount();
    await walkTo(ACCOUNT);
    expect(entryIds(await keyboardMenu())).toEqual(FOLDER_MENU);
    await walkTo(USERS);
    const collection = entryIds(await keyboardMenu());
    expect(collection).toContain('ctx-collection-docs');
    expect(collection.filter((id) => id !== 'ctx-collection-docs')).toEqual(FOLDER_MENU);
  });

  it('ac22_c_move_up_and_move_down_reorder_a_request_within_its_parent', async () => {
    await mount();
    await walkTo(LOGOUT);
    await entry(await keyboardMenu(), 'ctx-move-up').action();
    await waitFor(() => expect(calls('item_move')).toHaveLength(1));
    expectOneStep(calls('item_move')[0], LOGOUT, ACCOUNT, 1, -1);

    await entry(await keyboardMenu(), 'ctx-move-down').action();
    await waitFor(() => expect(calls('item_move')).toHaveLength(2));
    expectOneStep(calls('item_move')[1], LOGOUT, ACCOUNT, 1, 1);
  });

  it('ac22_c_move_up_is_disabled_on_the_first_child_and_move_down_on_the_last', async () => {
    await mount();
    await walkTo(LOGIN);
    const first = await keyboardMenu();
    expect(entry(first, 'ctx-move-up').enabled).toBe(false);
    expect(entry(first, 'ctx-move-down').enabled).not.toBe(false);

    await walkTo(REFRESH);
    const last = await keyboardMenu();
    expect(entry(last, 'ctx-move-up').enabled).not.toBe(false);
    expect(entry(last, 'ctx-move-down').enabled).toBe(false);
  });

  it('ac22_c_a_folder_reorders_too_and_an_only_child_can_move_neither_way', async () => {
    await mount();
    await walkTo(ACCOUNT);
    const only = await keyboardMenu();
    expect(entry(only, 'ctx-move-up').enabled).toBe(false);
    expect(entry(only, 'ctx-move-down').enabled).toBe(false);
  });

  it('ac22_c_the_mouse_context_menu_carries_the_same_reorder_entries', async () => {
    await mount();
    await fireEvent.contextMenu(row(REMOVE));
    await waitFor(() => expect(menus).toHaveLength(1));
    await entry(menus[0], 'ctx-move-up').action();
    await waitFor(() => expect(calls('item_move')).toHaveLength(1));
    expectOneStep(calls('item_move')[0], REMOVE, USERS, 1, -1);
  });
});

describe('AC-10.a open beside, open in window and collection docs from the sidebar menu', () => {
  it('ac10_a_ctx_open_beside_hands_the_request_id_to_onopenbeside', async () => {
    const cb = await mount();
    await walkTo(LIST);
    await entry(await keyboardMenu(), 'ctx-open-beside').action();
    await waitFor(() => expect(cb.onopenbeside).toHaveBeenCalledWith(LIST));
    expect(cb.onopenwindow).not.toHaveBeenCalled();
  });

  it('ac10_a_ctx_open_window_hands_the_request_id_to_onopenwindow', async () => {
    const cb = await mount();
    await walkTo(LIST);
    await entry(await keyboardMenu(), 'ctx-open-window').action();
    await waitFor(() => expect(cb.onopenwindow).toHaveBeenCalledWith(LIST));
    expect(cb.onopenbeside).not.toHaveBeenCalled();
  });

  it('ac10_a_ctx_collection_docs_hands_the_collection_id_to_oncollectiondocs', async () => {
    const cb = await mount();
    await walkTo(USERS);
    await entry(await keyboardMenu(), 'ctx-collection-docs').action();
    await waitFor(() => expect(cb.oncollectiondocs).toHaveBeenCalledWith(USERS));
  });
});

const sources = import.meta.glob('../../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

function bundle(language: string): FluentBundle {
  const b = new FluentBundle(language, { useIsolating: false });
  for (const [path, text] of Object.entries(sources)) {
    if (path.includes(`/locales/${language}/`)) b.addResource(new FluentResource(text));
  }
  return b;
}

/** Message ids whose plain value in `language` is exactly `text`. */
function idsWithText(language: string, text: string): string[] {
  const b = bundle(language);
  const out: string[] = [];
  for (const [path, source] of Object.entries(sources)) {
    if (!path.includes(`/locales/${language}/`)) continue;
    for (const m of source.matchAll(/^([a-z][a-z0-9-]*)\s*=/gm)) {
      const message = b.getMessage(m[1]);
      if (message?.value && b.formatPattern(message.value, {}, []) === text) out.push(m[1]);
    }
  }
  return out;
}

describe('AC-23.d new menu entries are named from a key present in en and vi', () => {
  const NEW = ['ctx-move-up', 'ctx-move-down', 'ctx-open-beside', 'ctx-open-window', 'ctx-collection-docs'];

  async function labels(): Promise<Record<string, string>> {
    await mount();
    await walkTo(LIST);
    const request = await keyboardMenu();
    await walkTo(USERS);
    const collection = await keyboardMenu();
    const out: Record<string, string> = {};
    for (const items of [request, collection]) {
      for (const e of items) if ('id' in e && NEW.includes(e.id)) out[e.id] = e.label;
    }
    cleanup();
    return out;
  }

  it('ac23_d_each_new_entry_label_is_one_translation_key_in_both_languages', async () => {
    const en = await labels();
    setLang('vi');
    const vi = await labels();
    for (const id of NEW) {
      expect(en[id], id).toBeTruthy();
      expect(vi[id], id).toBeTruthy();
      expect(en[id]).not.toBe(id);
      const shared = idsWithText('en', en[id]).filter((key) => idsWithText('vi', vi[id]).includes(key));
      expect(shared, `${id}: "${en[id]}" / "${vi[id]}"`).not.toHaveLength(0);
    }
  });

  it('ac23_d_every_sidebar_control_has_an_accessible_name', async () => {
    await mount();
    const controls = Array.from(document.querySelectorAll<HTMLElement>('button, input, select'));
    expect(controls.length).toBeGreaterThan(0);
    for (const c of controls) {
      const name = c.getAttribute('aria-label') ?? c.getAttribute('aria-labelledby') ?? c.textContent?.trim();
      expect(name, c.outerHTML).toBeTruthy();
    }
  });
});

describe('AC-22.d a 5,000-row tree keeps the focused row rendered', () => {
  const BIG = '01HXKEYSC00000000000000C99';
  const children = Array.from({ length: 4999 }, (_, i) =>
    request(`01HXKEYSR${String(i).padStart(17, '0')}`, `Request ${i}`, 'GET', `https://api.x/${i}`),
  );
  const LAST = children[children.length - 1].id;
  const big: WorkspaceTree_Serialize = { ...TREE, nodes: [container(BIG, 'Collection', 'Big', children)] };

  it('ac22_d_end_renders_the_last_row_and_focuses_it', async () => {
    mockCommands(handlers(big));
    await mount(BIG);
    expect(rowEls().length).toBeLessThan(5000);
    expect(visibleIds()).not.toContain(LAST);
    await press('End');
    await waitFor(() => expect(visibleIds()).toContain(LAST));
    await expectFocus(LAST);
    expect(document.activeElement).toBe(row(LAST));
    expect(row(LAST).getAttribute('tabindex')).toBe('0');

    await press('Home');
    await expectFocus(BIG);
    expect(document.activeElement).toBe(row(BIG));
  });
});

describe('AC-22.f the splitter keeps its separator role and keys (regression)', () => {
  const pane = createRawSnippet(() => ({ render: () => '<div></div>' }));

  function splitter(oncommit: (r: number) => void, orientation: 'Vertical' | 'Horizontal' = 'Vertical') {
    render(SplitPane, { orientation, ratio: 0.5, oncommit, first: pane, second: pane });
    const sep = document.querySelector<HTMLElement>('[role="separator"]');
    if (!sep) throw new Error('no separator');
    return sep;
  }

  it('ac22_f_separator_exposes_value_now_min_and_max', () => {
    const sep = splitter(() => {});
    const now = Number(sep.getAttribute('aria-valuenow'));
    const min = Number(sep.getAttribute('aria-valuemin'));
    const max = Number(sep.getAttribute('aria-valuemax'));
    expect(sep.hasAttribute('aria-valuenow')).toBe(true);
    expect(sep.hasAttribute('aria-valuemin')).toBe(true);
    expect(sep.hasAttribute('aria-valuemax')).toBe(true);
    expect(min).toBeLessThan(now);
    expect(now).toBeLessThan(max);
    expect(sep.getAttribute('tabindex')).toBe('0');
  });

  it('ac22_f_arrow_keys_home_and_end_change_the_ratio', async () => {
    const oncommit = vi.fn();
    const sep = splitter(oncommit);
    await fireEvent.keyDown(sep, { key: 'ArrowRight' });
    const right = oncommit.mock.lastCall?.[0];
    expect(right).toBeGreaterThan(0.5);
    await fireEvent.keyDown(sep, { key: 'ArrowLeft' });
    const left = oncommit.mock.lastCall?.[0];
    expect(left).toBeLessThan(0.5);
    await fireEvent.keyDown(sep, { key: 'Home' });
    expect(oncommit.mock.lastCall?.[0]).toBeLessThan(left);
    await fireEvent.keyDown(sep, { key: 'End' });
    expect(oncommit.mock.lastCall?.[0]).toBeGreaterThan(right);
  });

  it('ac22_f_stacked_panes_use_arrow_up_and_down', async () => {
    const oncommit = vi.fn();
    const sep = splitter(oncommit, 'Horizontal');
    await fireEvent.keyDown(sep, { key: 'ArrowDown' });
    expect(oncommit.mock.lastCall?.[0]).toBeGreaterThan(0.5);
    await fireEvent.keyDown(sep, { key: 'ArrowUp' });
    expect(oncommit.mock.lastCall?.[0]).toBeLessThan(0.5);
  });
});
