// Tab bar: preview vs pinned-in-place tabs, dirty dot, pin, close sets, reorder,
// Mod+1…9, session restore, close-dirty prompt, conflict dialog
// (AC-12.*, AC-14.b, AC-15.i–l).

import { fireEvent, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import {
  ID,
  bootWorkspace,
  callCount,
  contextMenu,
  dataTransfer,
  emitEvent,
  has,
  lastCall,
  one,
  openRequest,
  press,
  row,
  tabIds,
  tabs,
  treeOf,
  defaultRequests,
  tabRequestId,
  typeInto,
  userSettings,
  type Json,
} from './harness';

// D45: tabs are located by `data-request-id`; `data-id` is the UI-generated tab id (D8).
function tab(id: string): HTMLElement {
  const t = tabs().find((el) => tabRequestId(el) === id);
  if (!t) throw new Error(`tab ${id} missing`);
  return t;
}

async function makeDirty(id: string) {
  await openRequest(id, true);
  const url = await screen.findByTestId('url-input');
  await typeInto(url, 'https://api.x/changed');
  await fireEvent.keyDown(url, { key: 'Enter' });
  await fireEvent.blur(url);
  await waitFor(() => expect(has(tab(id), 'data-dirty')).toBe(true));
}

async function three() {
  await bootWorkspace();
  for (const id of [ID.login, ID.list, ID.stats]) await openRequest(id, true);
  expect(tabIds()).toEqual([ID.login, ID.list, ID.stats]);
}

describe('tabs', () => {
  it('ac12_a_single_click_replaces_preview_tab', async () => {
    await bootWorkspace();
    await fireEvent.click(await row(ID.login));
    await waitFor(() => expect(tabIds()).toEqual([ID.login]));
    expect(has(tab(ID.login), 'data-preview')).toBe(true);
    await fireEvent.click(await row(ID.list));
    await waitFor(() => expect(tabIds()).toEqual([ID.list]));
    expect(tabs().filter((t) => has(t, 'data-preview')).map(tabRequestId)).toEqual([ID.list]); // D45
  });

  it('ac12_b_double_click_or_edit_makes_tab_permanent_in_place', async () => {
    await bootWorkspace();
    await openRequest(ID.login, true);
    await fireEvent.click(await row(ID.list));
    await waitFor(() => expect(tabIds()).toEqual([ID.login, ID.list]));
    await fireEvent.dblClick(await row(ID.list));
    await waitFor(() => expect(has(tab(ID.list), 'data-preview')).toBe(false));
    expect(tabIds()).toEqual([ID.login, ID.list]);

    await fireEvent.click(await row(ID.stats));
    await waitFor(() => expect(has(tab(ID.stats), 'data-preview')).toBe(true));
    const url = await screen.findByTestId('url-input');
    await typeInto(url, 'https://api.x/stats2');
    await fireEvent.keyDown(url, { key: 'Enter' });
    await waitFor(() => expect(has(tab(ID.stats), 'data-preview')).toBe(false));
    expect(tabIds()).toEqual([ID.login, ID.list, ID.stats]);
  });

  it('ac12_c_dirty_dot_and_pin_moves_left', async () => {
    await three();
    await makeDirty(ID.list);
    await contextMenu(tab(ID.stats), 'tab-pin');
    await waitFor(() => expect(tabIds()[0]).toBe(ID.stats));
    expect(has(tab(ID.stats), 'data-pinned')).toBe(true);
  });

  it('ac12_d_close_others_right_all', async () => {
    await three();
    await contextMenu(tab(ID.list), 'tab-close-others');
    await waitFor(() => expect(tabIds()).toEqual([ID.list]));

    for (const id of [ID.login, ID.stats]) await openRequest(id, true);
    expect(tabIds()).toEqual([ID.list, ID.login, ID.stats]);
    await contextMenu(tab(ID.list), 'tab-close-right');
    await waitFor(() => expect(tabIds()).toEqual([ID.list]));

    await openRequest(ID.stats, true);
    await contextMenu(tab(ID.list), 'tab-close-all');
    await waitFor(() => expect(tabIds()).toEqual([]));
  });

  it('ac12_e_drag_reorders_tabs', async () => {
    await three();
    const dt = dataTransfer();
    await fireEvent.dragStart(tab(ID.stats), { dataTransfer: dt });
    await fireEvent.dragOver(tab(ID.login), { dataTransfer: dt });
    await fireEvent.drop(tab(ID.login), { dataTransfer: dt });
    await waitFor(() => expect(tabIds()).toEqual([ID.stats, ID.login, ID.list]));
  });

  it('ac12_f_mod_digit_activates_tab_and_9_is_last', async () => {
    await three();
    press('2', { mod: true, code: 'Digit2' }, document.body);
    await waitFor(() => expect(has(tab(ID.list), 'data-active')).toBe(true));
    press('9', { mod: true, code: 'Digit9' }, document.body);
    await waitFor(() => expect(has(tab(ID.stats), 'data-active')).toBe(true));
    press('1', { mod: true, code: 'Digit1' }, document.body);
    await waitFor(() => expect(has(tab(ID.login), 'data-active')).toBe(true));
  });

  it('ac12_g_session_restored_and_saved', async () => {
    await bootWorkspace({
      local: {
        open_tabs: [
          { id: ID.stats, pinned: true },
          { id: ID.login, pinned: false },
        ],
        active_tab: ID.login,
        active_env: null,
      },
    });
    await waitFor(() => expect(tabIds()).toEqual([ID.stats, ID.login]));
    expect(has(tab(ID.stats), 'data-pinned')).toBe(true);
    expect(has(tab(ID.login), 'data-active')).toBe(true);

    const before = callCount('workspace_local_set');
    await openRequest(ID.list, true);
    await waitFor(() => expect(callCount('workspace_local_set')).toBeGreaterThan(before));
    const state = (lastCall('workspace_local_set').state ?? lastCall('workspace_local_set').s ?? Object.values(lastCall('workspace_local_set'))[0]) as Json;
    // D38/D8: the window's local state lists `tabs` as {tab_id, request_id, pinned}, `active_tab` is a tab id,
    // and active_env stays at workspace level (AC-29.d), so the window state carries its focused pane instead.
    const saved = (state.tabs as Json[]).map((t) => ({ id: t.request_id, pinned: t.pinned }));
    expect(saved).toEqual(
      expect.arrayContaining([
        { id: ID.stats, pinned: true },
        { id: ID.login, pinned: false },
        { id: ID.list, pinned: false },
      ]),
    );
    expect((state.tabs as Json[]).find((t) => t.tab_id === state.active_tab)?.request_id).toBe(ID.list);
    expect(state).toHaveProperty('focused_pane');
  });

  it('ac12_h_panel_sizes_from_user_settings', async () => {
    await bootWorkspace({
      settings: userSettings({ layout: { orientation: 'Vertical', sidebar_visible: true, sidebar_px: 333, split_ratio: 0.3 } }),
    });
    const pane = await screen.findByTestId('split-pane');
    expect(pane.outerHTML).toMatch(/30(\.0+)?%|0\.3\b/);
    expect(document.body.innerHTML).toContain('333');
  });

  it('ac12_j_missing_restored_id_ignored_silently', async () => {
    const requests = defaultRequests();
    delete requests[ID.del];
    await bootWorkspace({
      requests,
      local: {
        open_tabs: [
          { id: ID.del, pinned: false },
          { id: ID.list, pinned: false },
        ],
        active_tab: ID.del,
        active_env: null,
      },
      handlers: {
        request_get: (a: Json) => {
          if (a.id === ID.del) throw { code: 'engine.not_found', message: 'gone', detail: {} };
          return { request: requests[a.id], dirty: false, conflict: null };
        },
      },
    });
    await waitFor(() => expect(tabIds()).toEqual([ID.list]));
    await new Promise((r) => setTimeout(r, 100));
    expect(document.querySelectorAll('[data-testid="error-card"]').length).toBe(0);
  });

  it('ac14_b_mod_w_closes_clean_tab_and_asks_for_dirty', async () => {
    await three();
    press('w', { mod: true, code: 'KeyW' }, document.body);
    await waitFor(() => expect(tabIds()).toEqual([ID.login, ID.list]));

    await makeDirty(ID.list);
    press('w', { mod: true, code: 'KeyW' }, document.body);
    await screen.findByTestId('confirm-dialog');
    expect(tabIds()).toContain(ID.list);
    await fireEvent.click(await screen.findByTestId('confirm-cancel'));
    await waitFor(() => expect(one('confirm-dialog')).toBeNull());
    expect(tabIds()).toContain(ID.list);
    expect(callCount('request_discard')).toBe(0);
    expect(callCount('request_save')).toBe(0);
  });

  it('ac14_b_confirm_save_saves_then_closes', async () => {
    await bootWorkspace();
    await makeDirty(ID.list);
    press('w', { mod: true, code: 'KeyW' }, document.body);
    await fireEvent.click(await screen.findByTestId('confirm-save'));
    await waitFor(() => expect(lastCall('request_save')).toEqual({ id: ID.list }));
    await waitFor(() => expect(tabIds()).not.toContain(ID.list));
  });
});

describe('conflicts', () => {
  function conflict(kind = 'ChangedOnDisk') {
    emitEvent('workspace://changed', {
      tree: treeOf(defaultRequests()),
      changed: [ID.list],
      removed: [],
      conflicts: [[ID.list, kind]],
    });
  }

  it('ac15_i_conflict_dialog_shown', async () => {
    await bootWorkspace();
    await makeDirty(ID.list);
    conflict();
    await screen.findByTestId('conflict-dialog');
    expect(has(tab(ID.list), 'data-conflict')).toBe(true);
  });

  it('ac15_j_keep_mine_and_take_disk', async () => {
    await bootWorkspace();
    await makeDirty(ID.list);
    conflict();
    await fireEvent.click(within(await screen.findByTestId('conflict-dialog')).getByTestId('conflict-keep-mine'));
    await waitFor(() => expect(lastCall('request_resolve_conflict')).toEqual({ id: ID.list, choice: 'KeepMine' }));
    await waitFor(() => expect(one('conflict-dialog')).toBeNull());

    conflict();
    await fireEvent.click(within(await screen.findByTestId('conflict-dialog')).getByTestId('conflict-take-disk'));
    await waitFor(() => expect(lastCall('request_resolve_conflict')).toEqual({ id: ID.list, choice: 'TakeDisk' }));
  });

  it('ac15_k_close_dirty_discard', async () => {
    await bootWorkspace();
    await makeDirty(ID.list);
    press('w', { mod: true, code: 'KeyW' }, document.body);
    await fireEvent.click(await screen.findByTestId('confirm-discard'));
    await waitFor(() => expect(lastCall('request_discard')).toEqual({ id: ID.list }));
    await waitFor(() => expect(tabIds()).not.toContain(ID.list));
  });

  it('ac15_l_escape_on_conflict_dialog_keeps_draft', async () => {
    await bootWorkspace();
    await makeDirty(ID.list);
    conflict();
    const dlg = await screen.findByTestId('conflict-dialog');
    await fireEvent.keyDown(dlg, { key: 'Escape' });
    await waitFor(() => expect(one('conflict-dialog')).toBeNull());
    expect(callCount('request_resolve_conflict')).toBe(0);
    expect(has(tab(ID.list), 'data-dirty')).toBe(true);
    expect(has(tab(ID.list), 'data-conflict')).toBe(true);
  });
});
