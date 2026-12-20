// Sidebar: filter, collapse, context menu, selection, drag & drop, inline rename,
// delete to the Trash with Undo in the status message (AC-02.c, AC-03.*).

import { fireEvent, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import {
  ID,
  bootWorkspace,
  callCount,
  clipboard,
  commit,
  contextMenu,
  menuItem,
  openMenu,
  lastCall,
  one,
  row,
  rowIds,
  rows,
  tr,
  typeInto,
} from './harness';

async function filter(text: string) {
  await typeInto(await screen.findByTestId('sidebar-filter'), text);
}

async function select(ids: string[]) {
  const mod = /Mac/i.test(navigator.platform) ? { metaKey: true } : { ctrlKey: true };
  await fireEvent.click(await row(ids[0]));
  for (const id of ids.slice(1)) await fireEvent.click(await row(id), mod);
}

describe('sidebar', () => {
  it('ac03_a_filter_without_diacritics_keeps_ancestors', async () => {
    await bootWorkspace();
    await filter('dang nhap');
    await waitFor(() => expect(new Set(rowIds())).toEqual(new Set([ID.users, ID.auth, ID.login])));
  });

  it('ac03_b_filter_by_method_and_url', async () => {
    await bootWorkspace();
    await filter('GET');
    await waitFor(() => {
      const ids = rowIds();
      expect(ids).toContain(ID.list);
      expect(ids).toContain(ID.stats);
      expect(ids).not.toContain(ID.login);
      expect(ids).not.toContain(ID.del);
    });
    await filter('/users');
    await waitFor(() => {
      const ids = rowIds();
      expect(ids).toContain(ID.list);
      expect(ids).not.toContain(ID.stats);
      expect(ids).not.toContain(ID.login);
    });
  });

  it('ac03_c_collapse_all_leaves_collections', async () => {
    await bootWorkspace();
    await contextMenu(await row(ID.users), 'collapse-all');
    await waitFor(() => {
      expect(rows().length).toBe(2);
      expect(rows().every((r) => r.dataset.kind === 'Collection')).toBe(true);
    });
    await contextMenu(await row(ID.users), 'expand-all');
    await waitFor(() => expect(rowIds()).toContain(ID.login));
  });

  it('ac03_d_copy_curl_writes_exported_text', async () => {
    await bootWorkspace();
    await contextMenu(await row(ID.list), 'ctx-copy-curl');
    await waitFor(() => expect(lastCall('request_export_snippet')).toMatchObject({ id: ID.list, lang: 'curl' }));
    await waitFor(() => expect(clipboard.writeText).toHaveBeenCalledWith("curl 'https://api.x/users'"));
  });

  it('ac03_e_reveal_and_copy_path', async () => {
    await bootWorkspace();
    await contextMenu(await row(ID.list), 'ctx-reveal');
    await waitFor(() => expect(lastCall('item_reveal')).toMatchObject({ id: ID.list }));
    await contextMenu(await row(ID.list), 'ctx-copy-path');
    await waitFor(() => expect(lastCall('item_path')).toMatchObject({ id: ID.list }));
    await waitFor(() =>
      expect(clipboard.writeText).toHaveBeenCalledWith(`/w/collections/${ID.list}.req.yaml`),
    );
  });

  it('ac03_f_request_rows_carry_method', async () => {
    await bootWorkspace();
    expect((await row(ID.login)).dataset.method).toBe('POST');
    expect((await row(ID.list)).dataset.method).toBe('GET');
    expect((await row(ID.del)).dataset.method).toBe('DELETE');
  });

  it('ac03_g_capital_d_with_stroke_matches_d', async () => {
    await bootWorkspace();
    await filter('Đ');
    await waitFor(() => {
      const ids = rowIds();
      expect(ids).toContain(ID.login);
      expect(ids).toContain(ID.del);
      expect(ids).not.toContain(ID.stats);
      expect(ids).not.toContain(ID.list);
    });
  });

  it('ac03_h_clearing_filter_restores_expansion', async () => {
    await bootWorkspace();
    await contextMenu(await row(ID.users), 'collapse-all');
    await waitFor(() => expect(rows().length).toBe(2));
    await filter('stats');
    await waitFor(() => expect(rowIds()).toContain(ID.stats));
    await filter('');
    await waitFor(() => {
      expect(rows().length).toBe(2);
      expect(rowIds()).not.toContain(ID.stats);
    });
  });

  it('ac03_i_drop_selection_into_folder_at_index', async () => {
    await bootWorkspace();
    await select([ID.list, ID.del]);
    await fireEvent.pointerDown(await row(ID.del), { button: 0, pointerId: 1, clientX: 100, clientY: 0 });
    const target = await row(ID.refresh);
    expect(target.dataset.index).toBe('2');
    // jsdom has no layout: the row is 0 px tall, so the pointer reads as its top half (before it).
    await fireEvent.pointerMove(target, { pointerId: 1, buttons: 1, clientX: 10, clientY: 0 });
    await fireEvent.pointerUp(target, { pointerId: 1, button: 0 });
    await waitFor(() =>
      expect(lastCall('item_move')).toEqual({ ids: [ID.list, ID.del], parent: { Folder: ID.auth }, index: 2 }),
    );
  });

  it('ac03_j_multi_select_delete_key', async () => {
    await bootWorkspace();
    await select([ID.list, ID.del]);
    expect((await row(ID.list)).hasAttribute('data-selected')).toBe(true);
    expect((await row(ID.del)).hasAttribute('data-selected')).toBe(true);
    await fireEvent.keyDown(await row(ID.del), { key: 'Delete' });
    await waitFor(() => expect(lastCall('item_delete')).toEqual({ ids: [ID.list, ID.del] }));
  });

  it('ac03_k_inline_rename_enter', async () => {
    await bootWorkspace();
    await contextMenu(await row(ID.list), 'ctx-rename');
    await commit(await screen.findByTestId('tree-rename-input'), 'Mới');
    await waitFor(() => expect(lastCall('item_rename')).toEqual({ id: ID.list, name: 'Mới' }));
  });

  it('ac03_l_rename_escape_or_empty_does_nothing', async () => {
    await bootWorkspace();
    await contextMenu(await row(ID.list), 'ctx-rename');
    const input = await screen.findByTestId('tree-rename-input');
    await typeInto(input, 'Khác');
    await fireEvent.keyDown(input, { key: 'Escape' });
    await waitFor(() => expect(one('tree-rename-input')).toBeNull());

    await contextMenu(await row(ID.list), 'ctx-rename');
    await commit(await screen.findByTestId('tree-rename-input'), '');
    await new Promise((r) => setTimeout(r, 100));
    expect(callCount('item_rename')).toBe(0);
  });

  it('ac03_m_duplicate_and_new_request_use_translated_names', async () => {
    await bootWorkspace();
    await contextMenu(await row(ID.list), 'ctx-duplicate');
    await waitFor(() =>
      expect(lastCall('item_duplicate')).toEqual({
        id: ID.list,
        name: tr('en', 'sidebar-duplicate-name', { name: 'List users' }),
      }),
    );
    const { menu } = await openMenu(await row(ID.users));
    const newRequest = menuItem(menu, 'ctx-new-request').items ?? [];
    const http = newRequest.find((e) => 'id' in e && e.id === 'ctx-new-request-http');
    if (!http || !('action' in http)) throw new Error('no ctx-new-request-http');
    await http.action();
    await waitFor(() =>
      expect(lastCall('item_create')).toEqual({
        parent: { Collection: ID.users },
        kind: 'Request',
        name: tr('en', 'sidebar-request-new-name'),
        index: null,
      }),
    );
  });

  it('ac02_c_delete_toast_undo_restores', async () => {
    await bootWorkspace();
    await contextMenu(await row(ID.list), 'ctx-delete');
    await waitFor(() => expect(lastCall('item_delete')).toEqual({ ids: [ID.list] }));
    await fireEvent.click(await screen.findByTestId('status-message-undo'));
    await waitFor(() => expect(lastCall('item_restore')).toEqual({ undo: 7 }));
  });
});
