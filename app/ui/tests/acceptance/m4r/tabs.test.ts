// Request tabs: method badge + name, preview/dirty/pinned states, `+` button, the file
// conflict Alert and the close-dirty Alert (AC-17).
//
// | Clause  | Tests |
// | AC-17.a | ac17_a_tab_method_name_preview_dirty_pinned |
// | AC-17.b | ac17_b_add_button_runs_new_request |
// | AC-17.c | ac17_c_conflict_alert_resolves_once (keep mine, take disk) |
// | AC-17.d | ac17_d_escape_closes_conflict_without_resolving |
// | AC-17.e | ac17_e_close_dirty_alert_buttons_save_on_the_right |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { callCount, contextMenu, emitEvent, one, openRequest, press, tabs, treeOf, typeInto } from '../harness';
import { ID, bootShop, calledTimes, click, find, gone, lastArg, settle, shopRequests, text } from './helpers';

function tabOf(id: string): HTMLElement {
  const t = tabs().find((el) => el.dataset.requestId === id);
  if (!t) throw new Error(`no tab for ${id}`);
  return t;
}

async function makeDirty(id: string) {
  await openRequest(id, true);
  const url = await find('url-input');
  await typeInto(url, 'https://api.shop.example/changed');
  await fireEvent.keyDown(url, { key: 'Enter' });
  await fireEvent.blur(url);
  await waitFor(() => expect(one('tab-dirty', tabOf(id))).not.toBeNull());
}

function conflict() {
  void emitEvent('workspace://changed', { tree: treeOf(shopRequests()), changed: [ID.list], removed: [], conflicts: [[ID.list, 'ChangedOnDisk']] });
}

describe('tabs', () => {
  it('ac17_a_tab_method_name_preview_dirty_pinned', async () => {
    await bootShop();
    await openRequest(ID.list);
    const preview = tabOf(ID.list);
    expect(one('tab-method', preview)?.classList.contains('meth')).toBe(true);
    expect(text(one('tab-method', preview))).toBe('GET');
    expect(text(preview)).toContain('List users');
    expect(preview.getAttribute('data-preview')).toBe('true');
    // The preview tab is italic through its class (AC-17.a).
    expect(preview.classList.contains('preview')).toBe(true);

    await makeDirty(ID.list);
    expect(tabOf(ID.list).getAttribute('data-preview')).not.toBe('true');
    expect(tabOf(ID.list).classList.contains('preview')).toBe(false);
    expect(one('tab-dirty', tabOf(ID.list))).not.toBeNull();

    await openRequest(ID.del, true);
    await contextMenu(tabOf(ID.del), 'tab-pin');
    await waitFor(() => expect(tabOf(ID.del).querySelector('svg.lucide-pin, svg[class*="lucide-pin"]')).not.toBeNull());
  });

  it('ac17_b_add_button_runs_new_request', async () => {
    await bootShop();
    await click('tab-add');
    await calledTimes('item_create', 1);
  });

  it('ac17_c_conflict_alert_resolves_once', async () => {
    for (const [button, choice] of [
      ['conflict-keep-mine', 'KeepMine'],
      ['conflict-take-disk', 'TakeDisk'],
    ] as const) {
      await bootShop();
      await makeDirty(ID.list);
      conflict();
      const alert = await find('conflict-alert');
      expect(alert.getAttribute('role') ?? alert.querySelector('[role="alertdialog"]')?.getAttribute('role')).toBe('alertdialog');
      expect(text(one('conflict-keep-mine', alert))).toBe('Keep My Edits');
      expect(text(one('conflict-take-disk', alert))).toBe('Use Version on Disk');
      await click(button, alert);
      await calledTimes('request_resolve_conflict', 1);
      expect(lastArg('request_resolve_conflict', 'id')).toBe(ID.list);
      expect(lastArg('request_resolve_conflict', 'choice')).toBe(choice);
      await gone('conflict-alert');
    }
  });

  it('ac17_d_escape_closes_conflict_without_resolving', async () => {
    await bootShop();
    await makeDirty(ID.list);
    conflict();
    const alert = await find('conflict-alert');
    press('Escape', {}, document.activeElement && alert.contains(document.activeElement) ? document.activeElement : alert);
    await gone('conflict-alert');
    await settle(50);
    expect(callCount('request_resolve_conflict')).toBe(0);
    expect(tabOf(ID.list).hasAttribute('data-conflict')).toBe(true);
  });

  it('ac17_e_close_dirty_alert_buttons_save_on_the_right', async () => {
    await bootShop();
    await makeDirty(ID.list);
    press('w', { mod: true, code: 'KeyW' }, document.body);
    const alert = await waitFor(() => {
      const a = document.querySelector<HTMLElement>('[role="alertdialog"]');
      if (!a) throw new Error('no alertdialog');
      return a;
    });
    const ids = Array.from(alert.querySelectorAll('button[data-testid]')).map((b) => b.getAttribute('data-testid'));
    expect(ids).toEqual(expect.arrayContaining(['confirm-save', 'confirm-discard', 'confirm-cancel']));
    const order = ids.filter((i) => ['confirm-save', 'confirm-discard', 'confirm-cancel'].includes(i!));
    expect(['confirm-save', 'confirm-discard', 'confirm-cancel'].map((id) => text(one(id, alert)))).toEqual(['Save', "Don't save", 'Cancel']);
    expect(order[order.length - 1]).toBe('confirm-save');
    expect(one('confirm-save', alert)!.classList.contains('def')).toBe(true);
    await click('confirm-save', alert);
    await calledTimes('request_save', 1);
  });
});
