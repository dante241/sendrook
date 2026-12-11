// Docs screen: navigation column, Edit/Preview, Export through its format menu and the save dialog (AC-26.a/b), and
// deleting an example without asking + Undo (AC-26.c, AC-09.c).
//
// | Clause  | Tests |
// | AC-26.a | ac26_a_docs_view_nav_and_mode |
// | AC-26.b | ac26_b_export_saves_postman, ac26_b_cancelled_save_does_not_export |
// | AC-26.c | ac09_c_delete_example_no_alert_and_undo_restores |
// | AC-09.c | ac09_c_delete_example_no_alert_and_undo_restores |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { byTestId, callCount, contextMenu, exampleSummary, menuItem, menus, openRequest, requestTab, row } from '../harness';
import { ID, bootShop, calledTimes, click, dialogs, find, lastArg, settle, statusMessage, text } from './helpers';

/** Clicks Export in `view` and runs the Postman entry of the format menu it opens. */
async function exportPostman(view: HTMLElement) {
  const before = menus.length;
  await click('docs-export', view);
  const menu = await waitFor(() => {
    if (menus.length === before) throw new Error('docs-export opened no menu');
    return menus[menus.length - 1];
  });
  const entry = menuItem(menu, 'docs-export-postman');
  if (!('action' in entry)) throw new Error('docs-export-postman has no action');
  await entry.action();
}

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn(), ask: vi.fn(), message: vi.fn(), confirm: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

beforeEach(() => {
  for (const f of Object.values(dialog)) f.mockReset();
});

const EXAMPLE = exampleSummary('01HXACCEPTE0000000000000E1', ID.list, 'Success', 200);
const UNDO = '01HXACCEPTU0000000000000U2';

async function docs() {
  await bootShop({ examples: { [ID.list]: [EXAMPLE] } });
  await contextMenu(await row(ID.users), 'ctx-collection-docs');
  // The docs view puts its navigation in the window sidebar and Edit / Preview, Export in the toolbar.
  await find('docs-view');
  return find('window');
}

describe('docs screen', () => {
  it('ac26_a_docs_view_nav_and_mode', async () => {
    const view = await docs();
    const nav = await find('docs-nav', view);
    await waitFor(() => expect(text(nav)).toContain('Overview'));
    expect(text(nav)).toContain('List users');
    await waitFor(() => expect(text(nav)).toContain('Success'));
    const mode = await find('docs-mode', view);
    expect(mode.classList.contains('seg') || mode.querySelector('.seg') !== null).toBe(true);
    expect(Array.from(mode.querySelectorAll('button')).map((b) => text(b))).toEqual(['Edit', 'Preview']);
  });

  it('ac26_b_export_saves_postman', async () => {
    const view = await docs();
    dialog.save.mockResolvedValue('/tmp/shop.json');
    await exportPostman(view);
    await waitFor(() => expect(dialog.save).toHaveBeenCalledTimes(1));
    expect(dialog.save.mock.calls[0][0].defaultPath).toMatch(/\.postman_collection\.json$/);
    await calledTimes('collection_export', 1);
    expect(lastArg('collection_export', 'id')).toBe(ID.users);
    expect(lastArg('collection_export', 'format')).toBe('postman');
    expect(lastArg('collection_export', 'path')).toBe('/tmp/shop.json');
  });

  it('ac26_b_cancelled_save_does_not_export', async () => {
    const view = await docs();
    dialog.save.mockResolvedValue(null);
    await exportPostman(view);
    await waitFor(() => expect(dialog.save).toHaveBeenCalledTimes(1));
    await settle(80);
    expect(callCount('collection_export')).toBe(0);
  });
});

describe('examples', () => {
  it('ac09_c_delete_example_no_alert_and_undo_restores', async () => {
    await bootShop({
      examples: { [ID.list]: [EXAMPLE] },
      handlers: {
        example_delete: () => ({ undo: UNDO, warnings: [] }),
        example_restore: () => null,
      },
    });
    await openRequest(ID.list, true);
    await requestTab('examples');
    const list = await find('example-list');
    const r = await waitFor(() => {
      const x = byTestId('example-row', list).find((el) => el.dataset.id === EXAMPLE.id);
      if (!x) throw new Error('no example row');
      return x;
    });
    await fireEvent.click(await find('example-delete', r));
    await calledTimes('example_delete', 1);
    expect(lastArg('example_delete', 'id')).toBe(EXAMPLE.id);
    expect(dialogs('alertdialog')).toHaveLength(0);
    expect(dialog.ask).not.toHaveBeenCalled();
    expect(dialog.confirm).not.toHaveBeenCalled();
    const msg = await statusMessage();
    expect(text(msg)).toContain('Success');
    await click('status-message-undo', msg);
    await calledTimes('example_restore', 1);
    expect(lastArg('example_restore', 'undo')).toBe(UNDO);
  });
});
