import { cleanup, render, waitFor } from '@testing-library/svelte';
import { tick } from 'svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { mockCommands } from '../../../test/ipc-mock';
import { t } from '../../i18n';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { tabs, type Tab } from '../../stores/tabs';
import TabBar from './TabBar.svelte';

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

/** Menus handed to the native backend, newest last. */
let menus: MenuEntry[][];

/** Tab `id` showing a request of its own. */
function tab(id: string, pinned = false): Tab {
  return { id, requestId: `${id}-request`, preview: false, pinned, dirty: false, revision: 0 };
}

/** The open tab at `index` in the bar, in open order. */
function tabEl(index: number): HTMLElement {
  const found = document.querySelectorAll<HTMLElement>('[data-testid="tab"]')[index];
  expect(found, `tab ${index}`).toBeDefined();
  return found;
}

/** Right-clicks `el` like the webview does and returns the event plus the items of the menu it opened. */
async function rightClick(el: HTMLElement): Promise<{ event: MouseEvent; items: MenuItem[] }> {
  const before = menus.length;
  const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 12 });
  el.dispatchEvent(event);
  await waitFor(() => expect(menus.length).toBe(before + 1));
  return { event, items: menus[before].filter((e): e is MenuItem => !('separator' in e)) };
}

function menuItem(items: MenuItem[], id: string): MenuItem {
  const found = items.find((i) => i.id === id);
  expect(found, id).toBeDefined();
  return found!;
}

function openIds(): string[] {
  return get(tabs).items.map((x) => x.id);
}

beforeEach(() => {
  mockCommands({});
  menus = [];
  setMenuBackend(async (items) => {
    menus.push(items);
  });
});

afterEach(() => {
  cleanup();
  setMenuBackend(null);
  tabs.restore([], null);
});

describe('tab context menu', () => {
  it('right-click on a tab suppresses the webview menu and opens the native one with pin and close items', async () => {
    tabs.restore([tab('req-a'), tab('req-b'), tab('req-c')], 'req-a');
    render(TabBar);

    const { event, items } = await rightClick(tabEl(1));

    expect(event.defaultPrevented).toBe(true);
    expect(items.map((i) => i.id)).toEqual(TAB_MENU_IDS);
    expect(menuItem(items, 'tab-pin').label).toBe(t('tabs-pin'));
    expect(menuItem(items, 'tab-close-others').label).toBe(t('tabs-close-others'));
    expect(menuItem(items, 'tab-close-right').label).toBe(t('tabs-close-right'));
    expect(menuItem(items, 'tab-close-all').label).toBe(t('tabs-close-all'));
  });

  it('a pinned tab offers to unpin it, and the item unpins that tab', async () => {
    tabs.restore([tab('req-a', true), tab('req-b')], 'req-b');
    render(TabBar);

    const { items } = await rightClick(tabEl(0));

    expect(items.map((i) => i.id)).toEqual(TAB_MENU_IDS);
    expect(menuItem(items, 'tab-pin').label).toBe(t('tabs-unpin'));

    await menuItem(items, 'tab-pin').action();
    await waitFor(() => expect(get(tabs).items.find((x) => x.id === 'req-a')?.pinned).toBe(false));
  });

  it('the menu items act on the right-clicked tab', async () => {
    tabs.restore([tab('req-a'), tab('req-b'), tab('req-c')], 'req-a');
    render(TabBar);

    await menuItem((await rightClick(tabEl(1))).items, 'tab-pin').action();
    await waitFor(() => expect(get(tabs).items.find((x) => x.id === 'req-b')?.pinned).toBe(true));

    tabs.restore([tab('req-a'), tab('req-b'), tab('req-c')], 'req-a');
    await tick();
    await menuItem((await rightClick(tabEl(1))).items, 'tab-close-right').action();
    await waitFor(() => expect(openIds()).toEqual(['req-a', 'req-b']));

    tabs.restore([tab('req-a'), tab('req-b'), tab('req-c')], 'req-a');
    await tick();
    await menuItem((await rightClick(tabEl(1))).items, 'tab-close-others').action();
    await waitFor(() => expect(openIds()).toEqual(['req-b']));

    tabs.restore([tab('req-a'), tab('req-b'), tab('req-c')], 'req-a');
    await tick();
    await menuItem((await rightClick(tabEl(1))).items, 'tab-close-all').action();
    await waitFor(() => expect(openIds()).toEqual([]));
  });

  it('no menu is drawn in the page after a right-click on a tab', async () => {
    tabs.restore([tab('req-a'), tab('req-b')], 'req-a');
    render(TabBar);

    await rightClick(tabEl(0));
    await tick();

    expect(document.querySelector('[role="menu"]')).toBeNull();
    for (const id of TAB_MENU_IDS) expect(document.querySelector(`[data-testid="${id}"]`), id).toBeNull();
  });
});
