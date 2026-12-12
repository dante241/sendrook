// The assembled App: axe over the mounted app and every overlay, the global palette, commands
// shared by shortcuts and the palette, the keyboard-only journey, the console toggle, booting a
// window opened on a workspace, the docs/examples sub-tabs of the editor and the window commands
// that are off while the active tab sends.

import { fireEvent, waitFor } from '@testing-library/svelte';
import axe from 'axe-core';
import { describe, expect, it } from 'vitest';
import {
  ID,
  boot,
  bootWorkspace,
  byTestId,
  callCount,
  calls,
  contextMenu,
  defaultRequests,
  diffRow,
  emitEvent,
  exampleSummary,
  ipcLog,
  lastCall,
  one,
  openRequest,
  press,
  requestTab,
  responseView,
  reveal,
  row,
  sendActive,
  showResponse,
  tabRequestId,
  tabs,
  typeInto,
  type Json,
} from '../../tests/acceptance/harness';
import SettingsWindow from '../SettingsWindow.svelte';
import { activate, find, gone, openPalette, option, paletteInput, query, runFromPalette, settle } from '../../tests/acceptance/m2/helpers';
import { commandList, executeCommand } from './commands';
import { tabs as tabStore } from './stores/tabs';
import { REQUEST_TABS } from './components/editor/request-tabs';

const AXE_OPTIONS: axe.RunOptions = {
  runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa'] },
  rules: { 'color-contrast': { enabled: false } },
};

async function violations(root: Element = document.body): Promise<string[]> {
  const result = await axe.run(root, AXE_OPTIONS);
  return result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`);
}

const SNAPSHOT = '01HXACCEPTS0000000000000S2';
const PREVIOUS = '01HXACCEPTS0000000000000S1';

/** A workspace with List users open and its response shown (with a previous snapshot to compare). */
async function withResponse() {
  await bootWorkspace({ diffRows: [diffRow('equal', 1, 1, 'a'), diffRow('insert', null, 2, 'b')] });
  await showResponse(ID.list, responseView({ snapshot_id: SNAPSHOT, previous_snapshot_id: PREVIOUS }));
}

function activeRequest(): string | null {
  const active = tabs().find((t) => t.hasAttribute('data-active'));
  return active ? tabRequestId(active) : null;
}

function command(id: string) {
  const c = commandList().find((c) => c.id === id);
  if (!c) throw new Error(`no command ${id}`);
  return c;
}

/** The settings window booted on its own (`?view=settings`) on `section`. */
async function settingsWindow(section: string) {
  window.history.replaceState(null, '', `/?view=settings&section=${section}`);
  try {
    await boot({ label: 'settings', windowKey: 'settings' }, { app: SettingsWindow });
  } finally {
    window.history.replaceState(null, '', '/');
  }
  await find('settings-window');
}

const OVERLAYS: [string, () => Promise<unknown>][] = [
  ['palette', async () => {
    await bootWorkspace();
    await openPalette();
  }],
  ['shortcut editor', async () => {
    await settingsWindow('shortcuts');
    await find('shortcut-editor');
  }],
  ['settings', () => settingsWindow('general')],
  ['console panel', async () => {
    await bootWorkspace();
    await fireEvent.click(await find('console-toggle'));
    await find('console-panel');
  }],
  ['collection docs', async () => {
    await bootWorkspace();
    await contextMenu(await row(ID.users), 'ctx-collection-docs');
    await find('collection-docs');
  }],
  ['example save dialog', async () => {
    await withResponse();
    await fireEvent.click(await find('resp-save-example'));
    await find('example-save-dialog');
  }],
  ['filter and diff view', async () => {
    await withResponse();
    const input = await reveal('resp-filter-input');
    await typeInto(input, '$.id');
    await fireEvent.keyDown(input, { key: 'Enter' });
    await find('resp-filter-result');
    await fireEvent.click(await reveal('resp-compare'));
    await fireEvent.change(await find('resp-compare-with'), { target: { value: 'previous' } });
    await find('diff-view');
  }],
  ['split with two panes', async () => {
    await bootWorkspace();
    await openRequest(ID.login, true);
    await openRequest(ID.list, true);
    await executeCommand('open-beside');
    await waitFor(() => expect(byTestId('request-pane')).toHaveLength(2));
  }],
];

describe('axe-core over the assembled app', () => {
  it('ac23_c disables exactly the colour-contrast rule over the WCAG 2.0 A/AA and 2.1 AA tags', () => {
    expect(Object.keys(AXE_OPTIONS.rules ?? {})).toEqual(['color-contrast']);
    expect(AXE_OPTIONS.rules).toEqual({ 'color-contrast': { enabled: false } });
    expect(AXE_OPTIONS.runOnly).toEqual({ type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa'] });
  });

  it('ac23_a the mounted app with a request and its response has no violations', async () => {
    await withResponse();
    expect(await violations()).toEqual([]);
  }, 20000);

  it.each(OVERLAYS)('ac23_b the %s has no violations', async (_name, open) => {
    await open();
    expect(await violations()).toEqual([]);
  }, 20000);
});

describe('the palette on the mounted app', () => {
  it('ac01_a Mod+K opens a modal palette with its input focused; Mod+K or Escape closes back to the prior focus', async () => {
    await bootWorkspace();
    const before = await row(ID.list);
    before.focus();
    press('k', { mod: true, code: 'KeyK' });
    const dialog = await find('palette');
    expect(dialog.getAttribute('role')).toBe('dialog');
    expect(dialog.getAttribute('aria-modal')).toBe('true');
    await waitFor(() => expect(document.activeElement).toBe(paletteInput()));

    press('k', { mod: true, code: 'KeyK' });
    await gone('palette');
    expect(document.activeElement).toBe(before);

    await openPalette();
    press('Escape', {}, paletteInput());
    await gone('palette');
    expect(document.activeElement).toBe(before);
  });

  it('ac01_f arrows move the active option; Enter on a request activates its tab and restores focus (or the window when gone)', async () => {
    await bootWorkspace();
    const before = await row(ID.stats);
    before.focus();
    const input = await openPalette();
    await query('a');
    expect(one('palette')!.querySelector('[role="listbox"]')).not.toBeNull();
    expect(byTestId('palette-row').every((o) => o.getAttribute('role') === 'option')).toBe(true);
    const seen: (string | null)[] = [];
    for (const key of ['ArrowDown', 'ArrowUp', 'End', 'Home']) {
      await fireEvent.keyDown(input, { key });
      seen.push(input.getAttribute('aria-activedescendant'));
    }
    const ids = byTestId('palette-row').map((o) => o.id);
    expect(seen[0]).not.toBe(seen[1]);
    expect(seen[2]).toBe(ids[ids.length - 1]);
    expect(seen[3]).toBe(ids[0]);

    await query('list users');
    await activate(option(ID.list)!);
    await fireEvent.keyDown(input, { key: 'Enter' });
    await gone('palette');
    await waitFor(() => expect(activeRequest()).toBe(ID.list));
    expect(document.activeElement).toBe(before);

    const temp = document.createElement('button');
    document.body.appendChild(temp);
    temp.focus();
    await openPalette();
    temp.remove();
    await query('stats');
    await activate(option(ID.stats)!);
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    await gone('palette');
    await waitFor(() => expect(activeRequest()).toBe(ID.stats));
    expect(document.activeElement?.closest('[data-testid="window"]')).not.toBeNull();
  });
});

describe('commands with real handlers', () => {
  it('ac02_c theme-dark saves Dark and sets data-theme; new-request makes the same call as Mod+N', async () => {
    await bootWorkspace();
    await runFromPalette('theme-dark', '>dark');
    await waitFor(() => expect(lastCall('settings_set')?.settings.theme).toBe('Dark'));
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('dark'));

    await runFromPalette('new-request', '>new');
    await waitFor(() => expect(callCount('item_create')).toBe(1));
    const viaPalette = lastCall('item_create');

    await bootWorkspace();
    press('n', { mod: true, code: 'KeyN' });
    await waitFor(() => expect(callCount('item_create')).toBe(1));
    expect(lastCall('item_create')).toEqual(viaPalette);
  });

  it('ac02_d send from the palette sends once, after the pending URL edit was committed', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    const url = await find('url-input');
    await fireEvent.input(url, { target: { value: 'https://api.x/users?page=2' } });
    await runFromPalette('send', '>send');
    await waitFor(() => expect(callCount('request_send')).toBe(1));
    await settle();
    expect(callCount('request_send')).toBe(1);
    const lastEdit = ipcLog.lastIndexOf('request_edit');
    expect(lastEdit).toBeGreaterThanOrEqual(0);
    expect(lastEdit).toBeLessThan(ipcLog.indexOf('request_send'));
  });

  it('ac03_g Mod+9 activates the last tab, changing the active tab exactly once', async () => {
    await bootWorkspace();
    for (const id of [ID.login, ID.list, ID.stats]) await openRequest(id, true);
    await fireEvent.click(tabs()[0]);
    await waitFor(() => expect(activeRequest()).toBe(ID.login));
    const changes: (string | null)[] = [];
    let last: string | null | undefined;
    const stop = tabStore.subscribe(({ active }) => {
      if (last !== undefined && active !== last) changes.push(active);
      last = active;
    });
    try {
      press('9', { mod: true, code: 'Digit9' });
      await waitFor(() => expect(activeRequest()).toBe(ID.stats));
      await settle();
      const lastTab = tabs()[tabs().length - 1];
      expect(tabRequestId(lastTab)).toBe(ID.stats);
      expect(lastTab.hasAttribute('data-active')).toBe(true);
      expect(changes).toEqual([lastTab.dataset.id]);
    } finally {
      stop();
    }
  });

  it('ac28_c detach-tab and open-window are off while the active tab sends and on again after', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    expect(command('detach-tab').available().enabled).toBe(true);
    expect(command('open-window').available().enabled).toBe(true);
    const tab = await sendActive();
    await waitFor(() => expect(command('detach-tab').available().enabled).toBe(false));
    expect(command('open-window').available().enabled).toBe(false);

    await emitEvent(`response://${tab}`, 'Started');
    await emitEvent(`response://${tab}`, { Completed: responseView() });
    await find('status-badge');
    await waitFor(() => expect(command('detach-tab').available().enabled).toBe(true));
    expect(command('open-window').available().enabled).toBe(true);
  });
});

describe('console toggle', () => {
  it('ac21_a the console-toggle button and toggle-console open a labelled region even with no tab', async () => {
    await boot();
    expect(tabs()).toHaveLength(0);
    const toggle = await find('console-toggle');
    // D56: the toggle names the panel it controls; the panel carries id="console-panel".
    expect(toggle.getAttribute('aria-controls')).toBe('console-panel');
    await fireEvent.click(toggle);
    const panel = await find('console-panel');
    expect(panel.id).toBe('console-panel');
    expect(panel.getAttribute('role')).toBe('region');
    expect((panel.getAttribute('aria-label') ?? '').trim()).not.toBe('');
    await fireEvent.click(toggle);
    await gone('console-panel');

    await executeCommand('toggle-console');
    await find('console-panel');
    await executeCommand('toggle-console');
    await gone('console-panel');
  });
});

describe('booting a secondary window', () => {
  it('ac26_g a window bootstrapped on a workspace opens it, not the recent one, with the bootstrap tabs', async () => {
    await boot({
      label: 'workspace-01HXACCEPTW0000000000000W2',
      windowKey: 'w-01HXACCEPTW0000000000000W2',
      bootWorkspace: '/other',
      local: { tabs: [{ tab_id: 'tab-a', request_id: ID.stats, pinned: true }], active_tab: 'tab-a', secondary_tab: null, focused_pane: 'primary' },
    });
    await waitFor(() => expect(callCount('window_bootstrap')).toBeGreaterThan(0));
    await waitFor(() => expect(tabs().map(tabRequestId)).toEqual([ID.stats]));
    expect(tabs()[0].dataset.id).toBe('tab-a');
    expect((calls('workspace_open' as never) as Json[]).some((c) => c.path === '/w')).toBe(false);
  });
});

describe('keyboard-only journey', () => {
  it('ac22_g Mod+N, type the URL, Mod+Enter, Tab to the status, Mod+S, Mod+W without any mouse event', async () => {
    let mouse = 0;
    const count = () => (mouse += 1);
    const kinds = ['mousedown', 'mouseup', 'click', 'pointerdown'];
    for (const t of kinds) document.addEventListener(t, count, true);
    try {
      await bootWorkspace();
      press('n', { mod: true, code: 'KeyN' });
      await waitFor(() => expect(tabs()).toHaveLength(1));
      press('l', { mod: true, code: 'KeyL' });
      const url = await waitFor(() => {
        const el = document.activeElement as HTMLInputElement | null;
        if (el?.dataset.testid !== 'url-input') throw new Error('url not focused');
        return el;
      });
      await fireEvent.input(url, { target: { value: 'https://api.x/new' } });
      press('Enter', { mod: true, code: 'Enter' }, url);
      await waitFor(() => expect(callCount('request_send')).toBe(1));
      const tab = lastCall('request_send').tabId ?? lastCall('request_send').tab_id;
      await emitEvent(`response://${tab}`, 'Started');
      await emitEvent(`response://${tab}`, { Completed: responseView() });
      const status = await find('status-badge');
      expect(status.textContent).toContain('200');
      const region = status.closest<HTMLElement>('[role="region"], section, [tabindex]') ?? status;
      const reachable =
        region.matches('[tabindex]:not([tabindex="-1"])') ||
        region.querySelector('button, input, select, textarea, a[href], [tabindex]:not([tabindex="-1"])') !== null;
      expect(reachable).toBe(true);

      press('s', { mod: true, code: 'KeyS' });
      await waitFor(() => expect(callCount('request_save')).toBe(1));
      press('w', { mod: true, code: 'KeyW' });
      await waitFor(() => expect(tabs()).toHaveLength(0));
      expect(mouse).toBe(0);
    } finally {
      for (const t of kinds) document.removeEventListener(t, count, true);
    }
  });
});

describe('docs and examples sub-tabs of the editor', () => {
  it('ac17_b ac14_d the editor sub-tabs end with docs and examples', async () => {
    expect(REQUEST_TABS).toEqual(['params', 'auth', 'headers', 'body', 'scripts', 'settings', 'docs', 'examples']);
    await bootWorkspace();
    await openRequest(ID.list, true);
    for (const key of ['docs', 'examples']) expect(await find(`req-tab-${key}`)).not.toBeNull();
  });

  it('ac17_b editing the request description dirties the tab and Mod+S saves the request', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    await requestTab('docs');
    const editor = await find('desc-editor');
    await fireEvent.click(one('desc-edit', editor)!);
    const input = await find('desc-input', editor);
    await typeInto(input, 'New text');
    await waitFor(() => expect(lastCall('request_edit')?.edit).toEqual({ Description: 'New text' }));
    await waitFor(() => expect(tabs().find((t) => tabRequestId(t) === ID.list)?.hasAttribute('data-dirty')).toBe(true));
    press('s', { mod: true, code: 'KeyS' }, input);
    await waitFor(() => expect(lastCall('request_save')).toEqual({ id: ID.list }));
  });

  it('ac17_b a collection description is saved with item_set_description', async () => {
    await bootWorkspace();
    await contextMenu(await row(ID.users), 'ctx-collection-docs');
    const docs = await find('collection-docs');
    const editor = await find('desc-editor', docs);
    // The collection description's Edit / Preview switch sits in the docs toolbar.
    await fireEvent.click(one('docs-mode-edit', await find('docs-mode'))!);
    const input = await find('desc-input', editor);
    await typeInto(input, 'Users API');
    press('s', { mod: true, code: 'KeyS' }, input);
    await settle();
    if (callCount('item_set_description') === 0 && one('docs-mode-preview')) await fireEvent.click(one('docs-mode-preview')!);
    await waitFor(() => expect(lastCall('item_set_description')).toEqual({ id: ID.users, value: 'Users API' }));
  });

  it('ac14_d the examples sub-tab lists name and status per example and renames inline', async () => {
    const ok = exampleSummary('01HXACCEPTE0000000000000E1', ID.list, 'Success', 200);
    const missing = exampleSummary('01HXACCEPTE0000000000000E2', ID.list, 'Not found', 404);
    await bootWorkspace({ requests: defaultRequests(), examples: { [ID.list]: [ok, missing] } });
    await openRequest(ID.list, true);
    await requestTab('examples');
    const list = await find('example-list');
    await waitFor(() => expect(byTestId('example-row', list)).toHaveLength(2));
    const target = byTestId('example-row', list).find((r) => r.dataset.id === missing.id)!;
    expect(target.textContent).toContain('Not found');
    expect(target.textContent).toContain('404');

    await fireEvent.click(one('example-rename', target)!);
    const input = await waitFor(() => {
      const el = target.querySelector<HTMLInputElement>('input');
      if (!el) throw new Error('no inline rename input');
      return el;
    });
    await typeInto(input, 'Missing user');
    await fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(lastCall('example_rename')).toEqual({ id: missing.id, name: 'Missing user' }));
  });
});
