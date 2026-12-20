// Sidebar: Collections/Environments switcher, filter with marks and count, multi-select with
// selection blocks, child counts and method badges, commands for new/expand/collapse, drag ghost
// (AC-15), and delete to Trash with Undo instead of a confirmation (AC-09.a/e).
//
// | Clause  | Tests |
// | AC-09.a | ac09_a_delete_two_requests_goes_to_trash_with_undo |
// | AC-09.e | ac09_e_trash_unavailable_warning_keeps_undo |
// | AC-15.a | ac15_a_switcher_has_collections_and_environments_only |
// | AC-15.b | ac15_b_filter_marks_accent_insensitive |
// | AC-15.c | ac15_c_method_exact_name_url_substring_folders_follow |
// | AC-15.d | ac15_d_clear_restores_tree |
// | AC-15.e | ac15_e_no_match_with_clear_button |
// | AC-15.f | ac15_f_mod_and_shift_click_selection_blocks |
// | AC-15.g | ac15_g_current_and_selected_rows |
// | AC-15.h | ac15_h_child_counts_and_method_badges |
// | AC-15.i | ac15_i_new_request_button_and_expand_collapse_commands |
// | AC-15.j | ac15_j_drag_ghost_and_move |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { MAC, byTestId, callCount, contextMenu, menuIds, menuItem, menus, one, openMenu, openRequest, press, row, rowIds, rows, tr, treeOf, typeInto } from '../harness';
import { ID, bootShop, calledTimes, click, dialogs, find, gone, lastArg, settle, shopRequests, statusMessage, text } from './helpers';

type Json = any;

const ALL = [ID.users, ID.auth, ID.login, ID.logout, ID.refresh, ID.list, ID.del, ID.admin, ID.stats];

async function filter(q: string): Promise<void> {
  const el = await find('sidebar-filter');
  const input = (el instanceof HTMLInputElement ? el : el.querySelector('input')) as HTMLInputElement;
  await typeInto(input, q);
  await settle(60);
}

async function expandAll(): Promise<void> {
  for (let round = 0; round < 3; round++) {
    for (const r of rows()) if (r.getAttribute('aria-expanded') === 'false') await fireEvent.click(r.querySelector('[data-testid="tree-toggle"]') ?? r);
    await settle();
  }
}

function modClick(el: HTMLElement) {
  return fireEvent.click(el, { metaKey: MAC, ctrlKey: !MAC });
}

describe('switcher and filter', () => {
  it('ac15_a_switcher_has_collections_and_environments_only', async () => {
    await bootShop();
    const sw = await find('sidebar-switcher');
    const ids = Array.from(sw.querySelectorAll('[data-testid]')).map((e) => e.getAttribute('data-testid'));
    expect(ids.filter((i) => i?.startsWith('sidebar-view-'))).toEqual(['sidebar-view-collections', 'sidebar-view-environments', 'sidebar-view-history']);
    expect(sw.classList.contains('seg') || sw.querySelector('.seg') !== null).toBe(true);
  });

  it('ac15_b_filter_marks_accent_insensitive', async () => {
    await bootShop();
    await filter('dang');
    const r = await row(ID.login);
    const mark = r.querySelector('mark');
    expect(mark?.textContent).toBe('Đăng');
    await waitFor(() => expect(text(one('sidebar-filter-count'))).toBe('1'));
  });

  it('ac15_c_method_exact_name_url_substring_folders_follow', async () => {
    await bootShop();
    await filter('post');
    await waitFor(() => expect(rowIds()).toEqual(expect.arrayContaining([ID.login, ID.logout, ID.refresh])));
    expect(rowIds()).not.toContain(ID.list);
    expect(rowIds()).not.toContain(ID.admin);
    expect(rowIds()).toContain(ID.auth);

    await filter('delete');
    await waitFor(() => expect(rowIds()).toContain(ID.del));
    expect(rowIds().filter((id) => [ID.login, ID.logout, ID.refresh, ID.list, ID.stats].includes(id))).toEqual([]);

    await filter('dele');
    await waitFor(() => expect(rowIds()).toContain(ID.del));

    await filter('get');
    await waitFor(() => expect(rowIds()).toEqual(expect.arrayContaining([ID.list, ID.stats])));
    expect(rowIds()).not.toContain(ID.login);

    await filter('/users');
    await waitFor(() => expect(rowIds()).toEqual(expect.arrayContaining([ID.list, ID.del])));
    expect(rowIds()).not.toContain(ID.stats);
    expect(rowIds()).not.toContain(ID.admin);

    await filter('nhap');
    await waitFor(() => expect(rowIds()).toContain(ID.login));
    expect(rowIds()).toContain(ID.auth);
    expect(rowIds()).not.toContain(ID.list);
  });

  it('ac15_d_clear_restores_tree', async () => {
    await bootShop();
    await expandAll();
    const full = rowIds().length;
    await filter('dang');
    await find('sidebar-filter-count');
    await click('sidebar-filter-clear');
    await waitFor(() => expect(rowIds().length).toBeGreaterThanOrEqual(full));
    expect(one('sidebar-filter-count')).toBeNull();
    expect(byTestId('tree-row').some((r) => r.querySelector('mark'))).toBe(false);
  });

  it('ac15_e_no_match_with_clear_button', async () => {
    await bootShop();
    await filter('zzz');
    await find('sidebar-no-match');
    expect(rows()).toHaveLength(0);
    await click('sidebar-clear-filter');
    await gone('sidebar-no-match');
    await waitFor(() => expect(rowIds()).toContain(ID.users));
  });
});

describe('selection', () => {
  it('ac15_f_mod_and_shift_click_selection_blocks', async () => {
    await bootShop();
    await expandAll();
    const selected = () => rows().filter((r) => r.getAttribute('aria-selected') === 'true').map((r) => r.dataset.id);
    const block = (id: string) => rows().find((r) => r.dataset.id === id)?.dataset.block;

    await fireEvent.click(await row(ID.logout));
    await fireEvent.click(await row(ID.list), { shiftKey: true });
    await waitFor(() => expect(selected()).toEqual([ID.logout, ID.refresh, ID.list]));
    expect([block(ID.logout), block(ID.refresh), block(ID.list)]).toEqual(['first', 'middle', 'last']);

    await modClick(await row(ID.refresh));
    await waitFor(() => expect(selected()).toEqual([ID.logout, ID.list]));
    expect(block(ID.logout)).toBe('single');
    expect(block(ID.list)).toBe('single');

    await modClick(await row(ID.stats));
    await waitFor(() => expect(selected()).toContain(ID.stats));
    await modClick(await row(ID.stats));
    await waitFor(() => expect(selected()).not.toContain(ID.stats));
  });

  it('ac15_g_current_and_selected_rows', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    await waitFor(() => expect((rows().find((r) => r.dataset.id === ID.list))?.getAttribute('aria-current')).toBe('true'));
    await modClick(await row(ID.del));
    await waitFor(() => expect((rows().find((r) => r.dataset.id === ID.del))?.getAttribute('aria-selected')).toBe('true'));
    expect(rows().filter((r) => r.getAttribute('aria-current') === 'true').map((r) => r.dataset.id)).toEqual([ID.list]);
  });

  it('ac15_h_child_counts_and_method_badges', async () => {
    await bootShop();
    await expandAll();
    expect(text(one('tree-row-count', await row(ID.auth)))).toBe('3');
    expect(text(one('tree-row-count', await row(ID.users)))).toBe('3');
    expect(text(one('tree-row-count', await row(ID.admin)))).toBe('1');
    const badge = (await row(ID.del)).querySelector('.meth');
    expect(badge?.classList.contains('m-del')).toBe(true);
    expect((await row(ID.list)).querySelector('.meth.m-get')).not.toBeNull();
    expect(one('tree-row-count', await row(ID.list))).toBeNull();
  });
});

describe('commands', () => {
  it('ac15_i_new_request_button_and_expand_collapse_commands', async () => {
    await bootShop();
    const before = menus.length;
    await click('sidebar-new-request');
    const plus = await waitFor(() => {
      if (menus.length === before) throw new Error('no + menu');
      return menus[menus.length - 1];
    });
    expect(menuIds(plus)).toEqual(['new-menu-request', 'new-menu-template', 'new-menu-folder', 'new-menu-collection']);
    const http = (menuItem(plus, 'new-menu-request').items ?? []).find((e) => 'id' in e && e.id === 'new-menu-request-http');
    if (!http || !('action' in http)) throw new Error('no new-menu-request-http');
    await http.action();
    await calledTimes('item_create', 1);
    expect(one('expand-all')).toBeNull();
    expect(one('collapse-all')).toBeNull();

    const { menu } = await openMenu(await row(ID.users));
    expect(menuIds(menu)).toEqual(expect.arrayContaining(['expand-all', 'collapse-all']));
    await contextMenu(await row(ID.users), 'collapse-all');
    await waitFor(() => expect(rowIds()).not.toContain(ID.login));
    await contextMenu(await row(ID.users), 'expand-all');
    await waitFor(() => expect(rowIds()).toContain(ID.login));

    press('k', { mod: true, code: 'KeyK' });
    const input = (await find('palette-input')) as HTMLInputElement;
    await fireEvent.input(input, { target: { value: '>' } });
    await settle(60);
    const labels = byTestId('palette-row').filter((r) => r.dataset.kind === 'command').map((r) => text(r));
    for (const id of ['expand-all', 'collapse-all']) expect(labels.some((l) => l.includes(tr('en', `palette-cmd-${id}`))), id).toBe(true);
  });

  it('ac15_j_drag_ghost_and_move', async () => {
    await bootShop();
    await expandAll();
    await fireEvent.pointerDown(await row(ID.del), { button: 0, pointerId: 1, clientX: 100, clientY: 0 });
    const target = await row(ID.list);
    await fireEvent.pointerMove(target, { pointerId: 1, buttons: 1, clientX: 10, clientY: 1 });
    await waitFor(() => {
      const ghost = document.querySelector('.ghost');
      expect(ghost?.textContent).toContain('Delete user');
    });
    await fireEvent.pointerUp(target, { pointerId: 1, button: 0, clientX: 10, clientY: 1 });
    await calledTimes('item_move', 1);
    expect(lastArg('item_move', 'ids')).toEqual([ID.del]);
  });
});

describe('delete to trash', () => {
  it('ac09_a_delete_two_requests_goes_to_trash_with_undo', async () => {
    await bootShop({ handlers: { item_delete: () => ({ undo: 7, tree: treeOf(shopRequests()), warnings: [] }) } as Json });
    await expandAll();
    await fireEvent.click(await row(ID.list));
    await modClick(await row(ID.del));
    await fireEvent.keyDown(await row(ID.del), { key: 'Delete' });
    await calledTimes('item_delete', 1);
    expect([...lastArg('item_delete', 'ids')].sort()).toEqual([ID.list, ID.del].sort());
    expect(dialogs('alertdialog')).toHaveLength(0);
    const msg = await statusMessage();
    expect(text(msg)).toContain(tr('en', 'notify-moved-to-trash', { count: 2 }));
    expect(text(msg)).toContain('2 requests moved to Trash');
    await click('status-message-undo', msg);
    await calledTimes('item_restore', 1);
    expect(lastArg('item_restore', 'undo')).toBe(7);
  });

  it('ac09_e_trash_unavailable_warning_keeps_undo', async () => {
    const warning = { code: 'workspace.trash_unavailable', args: { path: '/w/collections/users/list.req.yaml' }, message: 'm' };
    await bootShop({ handlers: { item_delete: () => ({ undo: 9, tree: treeOf(shopRequests()), warnings: [warning] }) } as Json });
    await fireEvent.click(await row(ID.list));
    await fireEvent.keyDown(await row(ID.list), { key: 'Delete' });
    await calledTimes('item_delete', 1);
    const msg = await statusMessage();
    // A file warning has no `target`, so the message shows its default (file deleted permanently) variant.
    expect(text(msg)).toContain(tr('en', 'workspace-trash_unavailable', { ...warning.args, target: 'file' }));
    expect(one('status-message-undo', msg)).not.toBeNull();
    expect(callCount('item_restore')).toBe(0);
  });
});
