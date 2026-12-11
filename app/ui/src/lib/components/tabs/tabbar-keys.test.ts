// TabBar keyboard and menu: tab ↔ request DOM contract (D45), roving focus, keyboard context
// menu at the tab, the menu items that open beside / in a new window / detach, and no own Mod+9.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { mockWindows } from '@tauri-apps/api/mocks';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, emitEvent, mockCommands, setWindowLabel } from '../../../test/ipc-mock';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { holdEdits } from '../editor/pending';
import { ipc } from '../../ipc';
import { responses } from '../../stores/responses';
import { tabs, type Tab } from '../../stores/tabs';
import TabBar from './TabBar.svelte';

type Json = any;
type MenuItem = Extract<MenuEntry, { action: unknown }>;

const TAB_MENU_IDS = [
  'tab-pin',
  'tab-close-others',
  'tab-close-right',
  'tab-close-all',
  'tab-open-beside',
  'tab-open-window',
  'tab-detach',
];
const REQ = ['01HXTABKEYR0000000000000R1', '01HXTABKEYR0000000000000R2', '01HXTABKEYR0000000000000R3'];
const TAB = ['tab-1', 'tab-2', 'tab-3'];

let menus: { items: MenuEntry[]; at: { x: number; y: number } }[];
let order: string[];

function arg(a: Json, snake: string): Json {
  const camel = snake.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
  return a?.[snake] ?? a?.[camel];
}

function count(cmd: string): number {
  return calls(cmd as never).length;
}

function last(cmd: string): Json {
  const all = calls(cmd as never) as Json[];
  return all[all.length - 1];
}

function tab(i: number, patch: Partial<Tab> = {}): Tab {
  return {
    id: TAB[i],
    requestId: REQ[i],
    preview: false,
    pinned: false,
    dirty: false,
    revision: 0,
    ...patch,
  } as Tab;
}

function tabEls(): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>('[data-testid="tab"]')];
}

function tabEl(i: number): HTMLElement {
  const el = tabEls()[i];
  expect(el, `tab ${i}`).toBeDefined();
  return el;
}

function items(menu: { items: MenuEntry[] }): MenuItem[] {
  return menu.items.filter((e): e is MenuItem => 'id' in e);
}

function menuItem(menu: { items: MenuEntry[] }, id: string): MenuItem {
  const found = items(menu).find((i) => i.id === id);
  expect(found, id).toBeDefined();
  return found!;
}

async function rightClick(el: HTMLElement) {
  const before = menus.length;
  el.dispatchEvent(
    new MouseEvent('contextmenu', {
      bubbles: true,
      cancelable: true,
      clientX: 40,
      clientY: 12,
      button: 2,
    }),
  );
  await waitFor(() => expect(menus.length).toBe(before + 1));
  return menus[before];
}

function boot(n = 3, active = 0, props: Record<string, unknown> = {}) {
  tabs.restore(
    Array.from({ length: n }, (_, i) => tab(i)),
    TAB[active],
  );
  return render(TabBar, { props: { onopenbeside: () => {}, ...props } });
}

beforeEach(() => {
  order = [];
  const handlers: Record<string, (a: Json) => unknown> = {
    request_send: () => null,
    request_edit: () => null,
    response_close: () => null,
    window_open: () => ({
      label: 'workspace-01HXTABKEYW0000000000000W1',
      transfer_id: null,
    }),
    window_detach: () => ({
      label: 'workspace-01HXTABKEYW0000000000000W1',
      transfer_id: '01HXTABKEYT0000000000000T1',
    }),
  };
  const recorded: Record<string, (a: Json) => unknown> = {};
  for (const [cmd, h] of Object.entries(handlers)) {
    recorded[cmd] = (a) => {
      order.push(cmd);
      return h(a);
    };
  }
  mockCommands(recorded as never);
  mockWindows('main');
  setWindowLabel('main');
  menus = [];
  setMenuBackend(async (entries, at) => {
    menus.push({ items: entries, at });
  });
});

afterEach(() => {
  cleanup();
  setMenuBackend(null);
  tabs.restore([], null);
  responses.reset();
});

describe('tab and request ids in the DOM (D45)', () => {
  it('every tab carries its tab id and its request id', () => {
    boot();
    expect(tabEls().map((el) => [el.dataset.id, el.dataset.requestId])).toEqual(TAB.map((id, i) => [id, REQ[i]]));
  });
});

describe('roving focus (AC-22.a)', () => {
  it('ac22_a_only_the_active_tab_is_in_the_tab_order', () => {
    boot(3, 1);
    expect(tabEls().map((el) => el.tabIndex)).toEqual([-1, 0, -1]);
  });

  it('ac22_a_arrow_right_and_left_move_focus_and_wrap_around', async () => {
    boot(3, 0);
    tabEl(0).focus();

    await fireEvent.keyDown(tabEl(0), { key: 'ArrowRight' });
    expect(document.activeElement).toBe(tabEl(1));
    expect(tabEls().map((el) => el.tabIndex)).toEqual([-1, 0, -1]);

    await fireEvent.keyDown(tabEl(1), { key: 'ArrowRight' });
    await fireEvent.keyDown(tabEl(2), { key: 'ArrowRight' });
    expect(document.activeElement).toBe(tabEl(0));
    expect(tabEls().map((el) => el.tabIndex)).toEqual([0, -1, -1]);

    await fireEvent.keyDown(tabEl(0), { key: 'ArrowLeft' });
    expect(document.activeElement).toBe(tabEl(2));
    expect(tabEls().map((el) => el.tabIndex)).toEqual([-1, -1, 0]);
  });

  it('ac22_a_home_and_end_jump_to_the_first_and_last_tab', async () => {
    boot(3, 1);
    tabEl(1).focus();

    await fireEvent.keyDown(tabEl(1), { key: 'End' });
    expect(document.activeElement).toBe(tabEl(2));
    expect(tabEl(2).tabIndex).toBe(0);

    await fireEvent.keyDown(tabEl(2), { key: 'Home' });
    expect(document.activeElement).toBe(tabEl(0));
    expect(tabEls().map((el) => el.tabIndex)).toEqual([0, -1, -1]);
  });

  it('ac22_a_enter_and_space_activate_the_focused_tab', async () => {
    boot(3, 0);
    tabEl(0).focus();
    await fireEvent.keyDown(tabEl(0), { key: 'ArrowRight' });
    await fireEvent.keyDown(tabEl(1), { key: 'Enter' });
    expect(get(tabs).active).toBe(TAB[1]);

    await fireEvent.keyDown(tabEl(1), { key: 'ArrowRight' });
    await fireEvent.keyDown(tabEl(2), { key: ' ' });
    expect(get(tabs).active).toBe(TAB[2]);
  });

  it.each([
    ['Shift+F10', { key: 'F10', shiftKey: true }],
    ['ContextMenu', { key: 'ContextMenu' }],
  ])('ac22_a_%s_on_a_tab_opens_the_tab_menu_at_the_tab', async (_name, key) => {
    boot(3, 0);
    const el = tabEl(1);
    el.getBoundingClientRect = () =>
      ({
        left: 200,
        top: 10,
        right: 320,
        bottom: 40,
        x: 200,
        y: 10,
        width: 120,
        height: 30,
        toJSON() {},
      }) as DOMRect;
    el.focus();

    await fireEvent.keyDown(el, key);
    await waitFor(() => expect(menus.length).toBe(1));

    expect(new Set(items(menus[0]).map((i) => i.id))).toEqual(new Set(TAB_MENU_IDS));
    const { x, y } = menus[0].at;
    expect(x).toBeGreaterThanOrEqual(200);
    expect(x).toBeLessThanOrEqual(320);
    expect(y).toBeGreaterThanOrEqual(10);
    expect(y).toBeLessThanOrEqual(40);

    // The menu acts on that tab.
    await menuItem(menus[0], 'tab-close-others').action();
    await waitFor(() => expect(get(tabs).items.map((t) => t.id)).toEqual([TAB[1]]));
  });
});

describe('no own Mod+9 listener (AC-03.g)', () => {
  it('ac03_g_tabbar_does_not_handle_mod_9_itself', async () => {
    boot(3, 0);
    for (const init of [{ ctrlKey: true }, { metaKey: true }]) {
      await fireEvent.keyDown(window, { key: '9', code: 'Digit9', ...init });
      await fireEvent.keyDown(tabEl(0), { key: '9', code: 'Digit9', ...init });
    }
    expect(get(tabs).active).toBe(TAB[0]);
  });
});

describe('tab menu items (AC-10.a, AC-28.c, AC-28.e, AC-28.h)', () => {
  it('ac10_a_open_beside_calls_the_prop_with_the_tab_id', async () => {
    const onopenbeside = vi.fn();
    boot(3, 0, { onopenbeside });
    await menuItem(await rightClick(tabEl(2)), 'tab-open-beside').action();
    expect(onopenbeside).toHaveBeenCalledWith(TAB[2]);
  });

  it('ac28_h_open_in_new_window_opens_a_request_window_and_keeps_the_tab', async () => {
    boot(3, 0);
    await menuItem(await rightClick(tabEl(1)), 'tab-open-window').action();
    await waitFor(() => expect(count('window_open')).toBe(1));
    expect(last('window_open').target).toEqual({
      type: 'request',
      request_id: REQ[1],
    });
    expect(get(tabs).items.map((t) => t.id)).toEqual(TAB);
  });

  it('ac28_e_detach_flushes_the_pending_edit_then_calls_window_detach_with_the_tab_id', async () => {
    boot(3, 0);
    const release = holdEdits(() =>
      ipc.call('request_edit', {
        id: REQ[1],
        edit: { Url: 'https://api.x/?p=9' },
      }),
    );
    try {
      await menuItem(await rightClick(tabEl(1)), 'tab-detach').action();
      await waitFor(() => expect(count('window_detach')).toBe(1));
    } finally {
      release();
    }
    expect(arg(last('window_detach'), 'tab_id')).toBe(TAB[1]);
    expect(order.indexOf('request_edit')).toBeGreaterThanOrEqual(0);
    expect(order.indexOf('request_edit')).toBeLessThan(order.indexOf('window_detach'));
  });

  it('ac28_c_detach_and_new_window_are_off_while_the_tab_is_sending_and_on_after', async () => {
    boot(3, 0);
    await responses.send(TAB[1], REQ[1]);
    expect(responses.isSending(TAB[1])).toBe(true);

    const during = await rightClick(tabEl(1));
    expect(menuItem(during, 'tab-detach').enabled).toBe(false);
    expect(menuItem(during, 'tab-open-window').enabled).toBe(false);
    // Another tab is not affected.
    const other = await rightClick(tabEl(0));
    expect(menuItem(other, 'tab-detach').enabled).not.toBe(false);

    await emitEvent(`response://${TAB[1]}`, 'Cancelled');
    await waitFor(() => expect(responses.isSending(TAB[1])).toBe(false));
    const after = await rightClick(tabEl(1));
    expect(menuItem(after, 'tab-detach').enabled).not.toBe(false);
    expect(menuItem(after, 'tab-open-window').enabled).not.toBe(false);
  });
});
