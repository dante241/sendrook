// Keyboard-only use: roving focus in the tab bar and the sidebar tree, native
// menus from the keyboard, modal focus trapping, a full keyboard journey and
// error cards.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { executeCommand } from '../../../src/lib/commands';
import { bindingLabel } from '../../../src/lib/shortcuts';
import {
  ID,
  bootWorkspace,
  byTestId,
  callCount,
  emitEvent,
  errorInfo,
  lastCall,
  menuIds,
  menuItem,
  menus,
  one,
  openRequest,
  press,
  responseView,
  row,
  rows,
  tabs,
  tabRequestId,
  toast,
  tr,
  userSettings,
  type Json,
} from '../harness';
import { bigWorkspace, find, gone, settle } from './helpers';

const TAB_MENU = ['tab-pin', 'tab-close-others', 'tab-close-right', 'tab-close-all', 'tab-open-beside', 'tab-open-window', 'tab-detach'];

async function threeTabs() {
  await bootWorkspace();
  for (const id of [ID.login, ID.list, ID.stats]) await openRequest(id, true);
}

async function key(el: Element, k: string, init: Json = {}) {
  await fireEvent.keyDown(el, { key: k, bubbles: true, ...init });
}

describe('tab bar keyboard', () => {
  it('arrows wrap, Home/End jump, focus is roving and Enter/Space activate', async () => {
    await threeTabs();
    const ids = () => tabs().map(tabRequestId);
    const focused = () => tabRequestId(document.activeElement as HTMLElement);
    tabs()[0].focus();
    await key(tabs()[0], 'ArrowRight');
    expect(focused()).toBe(ids()[1]);
    await key(document.activeElement!, 'End');
    expect(focused()).toBe(ids()[2]);
    await key(document.activeElement!, 'ArrowRight');
    expect(focused()).toBe(ids()[0]);
    await key(document.activeElement!, 'ArrowLeft');
    expect(focused()).toBe(ids()[2]);
    await key(document.activeElement!, 'Home');
    expect(focused()).toBe(ids()[0]);
    for (const t of tabs()) expect(t.getAttribute('tabindex')).toBe(t === document.activeElement ? '0' : '-1');

    await key(document.activeElement!, 'Enter');
    await waitFor(() => expect(tabs()[0].hasAttribute('data-active')).toBe(true));
    await key(document.activeElement!, 'ArrowRight');
    await key(document.activeElement!, ' ');
    await waitFor(() => expect(tabs()[1].hasAttribute('data-active')).toBe(true));
  });

  it.each([
    ['Shift+F10', { key: 'F10', shiftKey: true }],
    ['the ContextMenu key', { key: 'ContextMenu' }],
  ])('%s opens the tab menu at the tab', async (_name, init) => {
    await threeTabs();
    const tab = tabs()[1];
    tab.focus();
    const before = menus.length;
    await fireEvent.keyDown(tab, { bubbles: true, ...init });
    await waitFor(() => expect(menus.length).toBe(before + 1));
    const menu = menus[menus.length - 1];
    expect(menuIds(menu)).toEqual(expect.arrayContaining(TAB_MENU));
    const rect = tab.getBoundingClientRect();
    expect(menu.at.x).toBeGreaterThanOrEqual(rect.left);
    expect(menu.at.y).toBeGreaterThanOrEqual(rect.top);
  });
});

describe('sidebar tree keyboard', () => {
  function focusedRowId(): string | undefined {
    return (document.activeElement as HTMLElement | null)?.closest<HTMLElement>('[data-testid="tree-row"]')?.dataset.id;
  }

  it('arrows walk visible rows, expand and collapse, Home/End jump and Enter opens', async () => {
    await bootWorkspace();
    await executeCommand('collapse-all');
    await waitFor(() => expect(rows().map((r) => r.dataset.id)).toEqual([ID.users, ID.admin]));
    const users = await row(ID.users);
    users.focus();
    expect(users.getAttribute('role')).toBe('treeitem');

    await key(users, 'ArrowDown');
    expect(focusedRowId()).toBe(ID.admin);
    await key(document.activeElement!, 'ArrowUp');
    expect(focusedRowId()).toBe(ID.users);
    await key(document.activeElement!, 'ArrowRight');
    await waitFor(() => expect(currentRow(ID.users).getAttribute('aria-expanded')).toBe('true'));
    await key(document.activeElement!, 'ArrowRight');
    expect(focusedRowId()).toBe(ID.auth);
    await key(document.activeElement!, 'ArrowLeft');
    expect(focusedRowId()).toBe(ID.users);
    await key(document.activeElement!, 'ArrowLeft');
    await waitFor(() => expect(rows().map((r) => r.dataset.id)).toEqual([ID.users, ID.admin]));

    await key(document.activeElement!, 'End');
    expect(focusedRowId()).toBe(rows()[rows().length - 1].dataset.id);
    await key(document.activeElement!, 'Home');
    expect(focusedRowId()).toBe(ID.users);
    for (const r of rows()) expect(r.getAttribute('tabindex')).toBe(r.dataset.id === ID.users ? '0' : '-1');

    await key(document.activeElement!, 'ArrowRight');
    await key(document.activeElement!, 'ArrowRight');
    // AC-22.b: Auth (collapsed) → List → Delete user; one step back lands on List.
    await key(document.activeElement!, 'ArrowDown');
    await key(document.activeElement!, 'ArrowDown');
    await key(document.activeElement!, 'ArrowUp');
    expect(focusedRowId()).toBe(ID.list);
    await key(document.activeElement!, 'Enter');
    await waitFor(() => expect(tabs().map(tabRequestId)).toContain(ID.list));
  });

  it('Shift+F10 opens the row menu; move up/down reorder within the parent and are disabled at the ends', async () => {
    await bootWorkspace();
    const open = async (id: string) => {
      const r = await row(id);
      r.focus();
      const before = menus.length;
      await fireEvent.keyDown(r, { key: 'F10', shiftKey: true, bubbles: true });
      await waitFor(() => expect(menus.length).toBe(before + 1));
      return menus[menus.length - 1];
    };
    const first = await open(ID.auth);
    expect(menuItem(first, 'ctx-move-up').enabled).toBe(false);
    expect(menuItem(first, 'ctx-move-down').enabled).not.toBe(false);
    const last = await open(ID.del);
    expect(menuItem(last, 'ctx-move-down').enabled).toBe(false);

    const middle = await open(ID.list);
    await menuItem(middle, 'ctx-move-down').action();
    await waitFor(() => expect(callCount('item_move')).toBe(1));
    const call = lastCall('item_move');
    expect(call.ids).toEqual([ID.list]);
    expect(call.parent).toEqual({ Collection: ID.users });
    expect(call.index).toBeGreaterThan(1);
  });

  it('End in a 5,000-row tree renders and focuses the last row', async () => {
    const big = bigWorkspace(5000);
    await bootWorkspace({ requests: big.requests, handlers: big.handlers });
    const first = await row(ID.users);
    first.focus();
    await key(first, 'End');
    const lastId = big.ids[big.ids.length - 1];
    await waitFor(() => expect(focusedRowId()).toBe(lastId));
    expect(rows().some((r) => r.dataset.id === lastId)).toBe(true);
  });
});

/** Re-finds a tree row (rows re-render on expand). */
function currentRow(id: string): HTMLElement {
  const r = rows().find((el) => el.dataset.id === id);
  if (!r) throw new Error(`no row ${id}`);
  return r;
}

describe('modal focus', () => {
  function focusables(root: HTMLElement): HTMLElement[] {
    return Array.from(root.querySelectorAll<HTMLElement>('button, input, select, textarea, [tabindex]:not([tabindex="-1"])')).filter(
      (el) => !(el as HTMLButtonElement).disabled && !el.closest('[hidden], [inert]'),
    );
  }

  it('Tab cycles inside the dialog, the rest of the app is inert, and closing returns focus', async () => {
    await bootWorkspace();
    const opener = await row(ID.list);
    opener.focus();
    // The shortcut sheet stands for every modal dialog (Settings is a window of its own).
    await executeCommand('cheatsheet');
    const dialog = (await find('cheatsheet')).closest<HTMLElement>('[role="dialog"]') ?? one('cheatsheet')!;
    const chrome = one('window')!;
    expect(chrome.hasAttribute('inert') || chrome.querySelector('[inert]') !== null).toBe(true);
    expect(dialog.closest('[inert]')).toBeNull();
    // A hidden control first and a disabled one last: the trap must skip both when it wraps.
    const hidden = document.createElement('div');
    hidden.hidden = true;
    hidden.appendChild(document.createElement('button'));
    const disabled = document.createElement('button');
    disabled.disabled = true;
    dialog.prepend(hidden);
    dialog.append(disabled);

    const inside = focusables(dialog);
    expect(inside.length).toBeGreaterThan(1);
    inside[inside.length - 1].focus();
    press('Tab');
    await settle();
    expect(document.activeElement).toBe(inside[0]);
    press('Tab', { shift: true });
    await settle();
    expect(document.activeElement).toBe(inside[inside.length - 1]);
    expect(dialog.contains(document.activeElement)).toBe(true);

    press('Escape');
    await gone('cheatsheet');
    expect(document.activeElement).toBe(opener);
  });

  it('when the opener is gone, focus lands inside the app chrome without errors', async () => {
    await bootWorkspace();
    const temp = document.createElement('button');
    one('window')!.appendChild(temp);
    temp.focus();
    await executeCommand('cheatsheet');
    await find('cheatsheet');
    temp.remove();
    press('Escape');
    await gone('cheatsheet');
    expect(document.activeElement?.closest('[data-testid="window"]')).not.toBeNull();
  });
});

describe('keyboard-only journey', () => {
  it('create, address, send, read the status, save and close without a mouse', async () => {
    let mouse = 0;
    const count = () => (mouse += 1);
    for (const t of ['mousedown', 'mouseup', 'click', 'pointerdown']) document.addEventListener(t, count, true);
    try {
      await bootWorkspace();
      press('n', { mod: true, code: 'KeyN' });
      await waitFor(() => expect(callCount('item_create')).toBe(1));
      await waitFor(() => expect(tabs().length).toBe(1));

      press('l', { mod: true, code: 'KeyL' });
      const url = await waitFor(() => {
        const el = document.activeElement as HTMLInputElement | null;
        if (el?.dataset.testid !== 'url-input') throw new Error('url not focused');
        return el;
      });
      await fireEvent.input(url, { target: { value: 'https://api.x/new' } });
      press('Enter', { mod: true, code: 'Enter' }, url);
      await waitFor(() => expect(callCount('request_send')).toBe(1));
      const tab = lastCall('request_send').tabId;
      await emitEvent(`response://${tab}`, 'Started');
      await emitEvent(`response://${tab}`, { Completed: responseView() });
      const status = await find('status-badge');
      const region = status.closest<HTMLElement>('[role="region"], [tabindex], section') ?? status;
      const reachable = region.matches('[tabindex]:not([tabindex="-1"])') || focusablesIn(region).length > 0;
      expect(reachable).toBe(true);
      expect(status.textContent).toContain('200');

      press('s', { mod: true, code: 'KeyS' });
      await waitFor(() => expect(callCount('request_save')).toBe(1));
      press('w', { mod: true, code: 'KeyW' });
      await waitFor(() => expect(tabs()).toHaveLength(0));
      expect(mouse).toBe(0);
    } finally {
      for (const t of ['mousedown', 'mouseup', 'click', 'pointerdown']) document.removeEventListener(t, count, true);
    }
  });
});

function focusablesIn(root: HTMLElement): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>('button, input, select, textarea, a[href], [tabindex]:not([tabindex="-1"])'));
}

describe('error cards', () => {
  it('are alerts, each inserted once', async () => {
    await bootWorkspace({
      handlers: {
        item_reveal: () => {
          throw errorInfo('workspace.read_only');
        },
        item_path: () => {
          throw errorInfo('engine.not_found');
        },
      },
    });
    await openRequest(ID.list, true);
    const r = await row(ID.list);
    r.focus();
    await fireEvent.keyDown(r, { key: 'F10', shiftKey: true, bubbles: true });
    await waitFor(() => expect(menus.length).toBeGreaterThan(0));
    await menuItem(menus[menus.length - 1], 'ctx-reveal').action();
    const first = await toast('workspace.read_only');
    expect(first.getAttribute('role')).toBe('alert');
    const textNode = first.firstChild;

    await fireEvent.keyDown(r, { key: 'F10', shiftKey: true, bubbles: true });
    await waitFor(() => expect(menus.length).toBeGreaterThan(1));
    await menuItem(menus[menus.length - 1], 'ctx-copy-path').action();
    await toast('engine.not_found');
    expect(byTestId('error-card').find((t) => t.dataset.code === 'workspace.read_only')).toBe(first);
    expect(first.firstChild).toBe(textNode);
  });
});

describe('empty tab area hint', () => {
  const F2 = { key: 'F2', code: 'F2', mod_key: false, alt: false, shift: false };
  const hint = () => one('app-tabs-empty');

  it('ac03_ac04_f_names_the_effective_new_request_binding_and_follows_settings', async () => {
    const booted = await bootWorkspace({ settings: userSettings({ shortcuts: { 'new-request': [F2] } }) });
    expect(tabs()).toHaveLength(0);
    await waitFor(() => expect(hint()?.textContent).toBe(tr('en', 'app-tabs-empty', { combo: bindingLabel(F2) })));

    await emitEvent('settings://changed', { settings: userSettings(), revision: booted.world.revision + 1 });
    const mod = { key: 'n', code: 'KeyN', mod_key: true, alt: false, shift: false };
    await waitFor(() => expect(hint()?.textContent).toBe(tr('en', 'app-tabs-empty', { combo: bindingLabel(mod) })));

    await emitEvent('settings://changed', {
      settings: userSettings({ shortcuts: { 'new-request': [] } }),
      revision: booted.world.revision + 2,
    });
    // Without a binding the hint names no combo; the empty pane still says what to do.
    await waitFor(() => expect(hint()?.textContent).toBe(tr('en', 'app-tabs-empty-plain')));
  });
});
