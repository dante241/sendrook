// The main window shell in the mounted App: sidebar plus content area (one toolbar row holding
// the tab bar, then request panes, status bar), the toolbar title/subtitle and actions, the sidebar toggle, the
// inactive-window marker, the environments and docs views, and the App-handled commands
// (duplicate, copy as cURL, save as example, environments), also reached from the native menu.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { describe, expect, it, vi } from 'vitest';
import {
  ID,
  appInfo,
  bootWorkspace,
  callCount,
  clipboard,
  emitEvent,
  lastCall,
  localeSources,
  one,
  openRequest,
  press,
  responseView,
  showResponse,
  shown,
  tr,
  treeOf,
  defaultRequests,
} from '../../../../tests/acceptance/harness';
import { find, settle } from '../../../../tests/acceptance/m2/helpers';
import { executeCommand } from '../../commands';
import { docsTarget, treeSelection, view } from '../../stores/view';

const text = (el: Element | null) => (el?.textContent ?? '').trim();
const before = (a: Element, b: Element) => Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
const dialogs = () => Array.from(document.querySelectorAll('[role="dialog"], dialog[open]'));
const DUPLICATE = '01HXACCEPTD0000000000000D1';
const duplicating = () => ({ item_duplicate: () => [DUPLICATE, treeOf(defaultRequests())] });

describe('window layout', () => {
  it('the window holds the sidebar aside and, outside it, toolbar, request pane and status bar in order, the tab bar inside the toolbar', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    const win = await find('window');
    const sidebar = await find('sidebar', win);
    expect(sidebar.tagName).toBe('ASIDE');
    const ids = ['toolbar', 'request-pane', 'status-bar'];
    const order = ids.map((id) => one(id, win));
    order.forEach((el, i) => expect(el, ids[i]).not.toBeNull());
    for (let i = 1; i < order.length; i++) expect(before(order[i - 1]!, order[i]!), ids[i]).toBe(true);
    for (const el of order) expect(sidebar.contains(el)).toBe(false);
    expect(one('request-pane')!.contains(one('url-bar'))).toBe(true);

    // One row: the tabs, then the new-tab button and the free space; no window action buttons at its end.
    const toolbar = order[0]!;
    const tabbar = one('tabbar', toolbar)!;
    expect(tabbar).not.toBeNull();
    const add = one('tab-add', toolbar)!;
    expect(before(tabbar, add)).toBe(true);
    for (const id of ['toolbar-palette', 'toolbar-snippet', 'toolbar-inspector']) expect(one(id), id).toBeNull();
    expect(toolbar.querySelector('.glass-grp')).toBeNull();
    const space = toolbar.querySelector<HTMLElement>(':scope > .sp')!;
    expect(before(add, space)).toBe(true);
    expect(Array.from(toolbar.querySelectorAll('button')).filter((b) => before(space, b))).toEqual([]);
    expect(space.hasAttribute('data-tauri-drag-region')).toBe(true);
    expect(tabbar.closest('[data-tauri-drag-region]')).toBe(toolbar);
    expect(tabbar.hasAttribute('data-tauri-drag-region')).toBe(false);
  });

  it('with the sidebar hidden on macOS the row leaves the traffic lights free before the toggle and the first tab', async () => {
    await bootWorkspace({ info: appInfo({ platform: 'macos', appearance: null }) });
    await openRequest(ID.list, true);
    const toolbar = await find('toolbar');
    expect(toolbar.style.paddingInlineStart).toBe('');
    await executeCommand('toggle-sidebar');
    await waitFor(() => expect(one('sidebar')).toBeNull());
    await waitFor(() => expect(toolbar.style.paddingInlineStart).toBe('var(--w-traffic)'));
    const toggle = one('sidebar-toggle', toolbar)!;
    expect(before(toggle, one('tab', toolbar)!)).toBe(true);
    expect(toolbar.firstElementChild).toBe(toggle);
  });

  it('there is no titlebar strip and the toolbar is the drag region', async () => {
    await bootWorkspace();
    const toolbar = await find('toolbar');
    expect(one('titlebar')).toBeNull();
    expect(toolbar.hasAttribute('data-tauri-drag-region')).toBe(true);
  });
});

describe('toolbar', () => {
  it.for([
    [ID.list, false],
    [ID.login, true],
  ] as const)('request %s (unsaved: %s): no toolbar title or subtitle, the active tab names it', async ([id, dirty]) => {
    const name = defaultRequests()[id].name;
    await bootWorkspace({ dirty: dirty ? [id] : [] });
    await openRequest(id, true);
    const active = await waitFor(() => {
      const tab = document.querySelector<HTMLElement>('[data-testid="tab"][data-active]');
      expect(text(tab)).toContain(name);
      return tab!;
    });
    expect(active.hasAttribute('data-dirty')).toBe(dirty);
    const toolbar = await find('toolbar');
    expect(one('toolbar-title')).toBeNull();
    expect(one('toolbar-subtitle')).toBeNull();
    expect(toolbar.contains(active)).toBe(true);
  });

  it('environments, docs and a multi-item selection keep their toolbar title and subtitle', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    treeSelection.set([ID.list, ID.login]);
    await waitFor(() => expect(text(one('toolbar-title'))).toBe(tr('en', 'app-toolbar-selected', { count: 2 })));
    expect(text(one('toolbar-subtitle'))).not.toBe('');
    // A selection names itself before the tabs, which stay in the row.
    expect(before(one('toolbar-title')!, one('tabbar', one('toolbar')!)!)).toBe(true);
    treeSelection.set([ID.list]);
    await waitFor(() => expect(one('toolbar-title')).toBeNull());
    expect(one('tabbar', one('toolbar')!)).not.toBeNull();

    // A view without request tabs shows its title in their place.
    await executeCommand('collection-docs');
    await waitFor(() => expect(text(one('toolbar-title'))).toBe('Users'));
    expect(text(one('toolbar-subtitle'))).toBe(tr('en', 'docs-subtitle'));
    expect(one('tabbar')).toBeNull();

    await executeCommand('toggle-environments');
    await waitFor(() => expect(get(view)).toBe('environments'));
    await waitFor(() => expect(text(one('toolbar-title'))).not.toBe(''));
    expect(text(one('toolbar-subtitle'))).not.toBe('');
    expect(one('tabbar')).toBeNull();
  });

  it('the palette opens with its shortcut and from the View menu, the code snippet from the section tab row', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    press('k', { mod: true, code: 'KeyK' }, document.body);
    await find('palette-input');
    await fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    await waitFor(() => expect(one('palette-input')).toBeNull());
    await emitEvent('menu://command', { command: 'palette' });
    await find('palette-input');
    await fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    await waitFor(() => expect(one('palette-input')).toBeNull());
    await fireEvent.click(await find('request-snippet'));
    await find('snippet-copy');
  });

  it('ac22_a has no Assistant control in the toolbar and no window action buttons', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    const toolbar = await find('toolbar');
    const ids = Array.from(toolbar.querySelectorAll('[data-testid]')).map((e) => e.getAttribute('data-testid')!);
    expect(ids.filter((id) => /assistant/i.test(id))).toEqual([]);
    const controls = Array.from(toolbar.querySelectorAll('button, [role="button"], select, input, a'));
    const names = controls.map((c) => `${c.getAttribute('aria-label') ?? ''} ${c.getAttribute('title') ?? ''}`);
    expect(names.filter((n) => /assistant/i.test(n))).toEqual([]);
    expect(toolbar.querySelector('[role="toolbar"]')).toBeNull();
    expect(toolbar.querySelector('.glass-grp')).toBeNull();
    const space = toolbar.querySelector<HTMLElement>(':scope > .sp')!;
    expect(space).not.toBeNull();
    // `before`: this file's document-order helper.
    expect(Array.from(toolbar.querySelectorAll('button')).filter((b) => before(space, b))).toEqual([]);
  });

  it('ac22_c toggle-assistant opens assistant-panel outside the toolbar, and again unmounts it', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    expect(one('assistant-panel')).toBeNull();
    await executeCommand('toggle-assistant');
    const panel = await find('assistant-panel');
    expect(one('toolbar')!.contains(panel)).toBe(false);
    await executeCommand('toggle-assistant');
    await waitFor(() => expect(one('assistant-panel')).toBeNull());
    expect(document.querySelector('[data-testid*="assistant"]')).toBeNull();
  });

  it('with no tab open there is no title, the pane shows its empty state and nothing logs an error', async () => {
    const errors = vi.spyOn(console, 'error');
    try {
      await bootWorkspace();
      const pane = await find('request-pane');
      expect(await find('toolbar')).not.toBeNull();
      expect(one('toolbar-title')).toBeNull();
      expect(one('url-bar', pane)).toBeNull();
      expect(text(pane)).not.toBe('');
      await settle(50);
      expect(errors).not.toHaveBeenCalled();
    } finally {
      errors.mockRestore();
    }
  });
});

describe('inspector', () => {
  it('the View menu and the Mod+Alt+B shortcut hide and show the response pane and save it per window', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    await find('response-viewer');

    await emitEvent('menu://command', { command: 'toggle-inspector' });
    await waitFor(() => expect(one('response-viewer')).toBeNull());
    expect(one('url-bar', one('request-pane')!)).not.toBeNull();
    await waitFor(() => expect(lastCall('workspace_local_set')?.state.inspector_hidden).toBe(true));

    press('b', { mod: true, alt: true, code: 'KeyB' }, document.body);
    await find('response-viewer');
    await waitFor(() => expect(lastCall('workspace_local_set').state).not.toHaveProperty('inspector_hidden'));
  });

  it('a window whose local state hides the inspector opens without the response pane', async () => {
    await bootWorkspace({
      local: { tabs: [{ tab_id: ID.list, request_id: ID.list, pinned: true }], active_tab: ID.list, inspector_hidden: true },
    });
    await find('url-bar');
    expect(one('response-viewer')).toBeNull();
    await executeCommand('toggle-inspector');
    await find('response-viewer');
  });
});

describe('sidebar toggle', () => {
  it('sits in the side-top and hides the sidebar', async () => {
    await bootWorkspace();
    const toggle = await find('sidebar-toggle');
    expect(toggle.closest('.side-top')).not.toBeNull();
    expect(one('sidebar')!.contains(toggle)).toBe(true);
    await fireEvent.click(toggle);
    await waitFor(() => expect(shown(one('sidebar'))).toBe(false));
    // The content area is all the window holds; the toggle to bring the sidebar back is in the toolbar.
    const win = one('window')!;
    expect(win.children).toHaveLength(1);
    expect(win.children[0].contains(one('toolbar'))).toBe(true);
    expect(one('toolbar')!.contains(one('sidebar-toggle'))).toBe(true);
  });
});

describe('inactive window', () => {
  it('blur marks <html data-window-inactive>, focus clears it', async () => {
    await bootWorkspace();
    const root = document.documentElement;
    await settle(20);
    await emitEvent('tauri://blur', null);
    await waitFor(() => expect(root.hasAttribute('data-window-inactive')).toBe(true));
    await emitEvent('tauri://focus', null);
    await waitFor(() => expect(root.hasAttribute('data-window-inactive')).toBe(false));
  });
});

describe('views', () => {
  it('toggle-environments switches the content area to environments (not a dialog) and back', async () => {
    await bootWorkspace();
    expect(get(view)).toBe('requests');
    await executeCommand('toggle-environments');
    await waitFor(() => expect(get(view)).toBe('environments'));
    const envs = await find('environments-view');
    expect(one('window')!.contains(envs)).toBe(true);
    expect(one('sidebar')!.contains(envs)).toBe(false);
    expect(one('request-pane')).toBeNull();
    await settle(30);
    expect(dialogs()).toEqual([]);
    await executeCommand('toggle-environments');
    await waitFor(() => expect(get(view)).toBe('requests'));
    await waitFor(() => expect(one('environments-view')).toBeNull());
  });

  it('collection-docs shows the docs of the collection as the docs view, not a dialog', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    await executeCommand('collection-docs');
    await waitFor(() => expect(get(view)).toBe('docs'));
    expect(get(docsTarget)).toBe(ID.users);
    const docs = await find('collection-docs');
    expect(one('window')!.contains(docs)).toBe(true);
    expect(one('sidebar')!.contains(docs)).toBe(false);
    expect(one('request-pane')).toBeNull();
    await settle(30);
    expect(dialogs()).toEqual([]);
  });
});

describe('App commands', () => {
  it.for(['duplicate', 'copy-curl', 'save-example', 'toggle-environments', 'toggle-inspector'])('%s has a palette label in en and vi', (id) => {
    const sources = localeSources();
    for (const lang of ['en', 'vi']) {
      const all = Object.entries(sources)
        .filter(([path]) => path.includes(`/${lang}/`))
        .map(([, src]) => src)
        .join('\n');
      expect(all, `${lang} palette-cmd-${id}`).toMatch(new RegExp(`^palette-cmd-${id} = \\S`, 'm'));
    }
  });

  it('duplicate duplicates the focused request with item_duplicate', async () => {
    await bootWorkspace({ handlers: duplicating() });
    await openRequest(ID.list, true);
    await executeCommand('duplicate');
    await waitFor(() => expect(callCount('item_duplicate')).toBe(1));
    expect(lastCall('item_duplicate').id).toBe(ID.list);
  });

  it('copy-curl copies the curl snippet of the focused request and leaves a status message', async () => {
    await bootWorkspace({ handlers: { request_export_snippet: () => ({ text: 'curl https://api.x/users', warnings: [] }) } });
    await openRequest(ID.list, true);
    await executeCommand('copy-curl');
    await waitFor(() => expect(callCount('request_export_snippet')).toBe(1));
    expect(lastCall('request_export_snippet')).toEqual({ id: ID.list, lang: 'curl', resolve: true });
    await waitFor(() => expect(clipboard.writeText).toHaveBeenCalledWith('curl https://api.x/users'));
    await waitFor(() => expect(text(one('status-message'))).toContain(tr('en', 'app-curl-copied')));
  });

  it('save-example opens the save-as-example dialog for the shown response', async () => {
    await bootWorkspace();
    await showResponse(ID.list, responseView());
    expect(dialogs()).toEqual([]);
    await executeCommand('save-example');
    await waitFor(() => expect(dialogs()).toHaveLength(1));
  });

  it('a Duplicate menu event duplicates exactly once', async () => {
    await bootWorkspace({ handlers: duplicating() });
    await openRequest(ID.list, true);
    await emitEvent('menu://command', { command: 'duplicate' });
    await waitFor(() => expect(callCount('item_duplicate')).toBe(1));
    await settle(60);
    expect(callCount('item_duplicate')).toBe(1);
  });
});
