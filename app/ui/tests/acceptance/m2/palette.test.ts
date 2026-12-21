// Command palette: opening and closing with focus return, fuzzy search over the
// whole request tree, keyboard selection, the shared command catalogue.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { searchPalette, flattenRequests, type PaletteRequest } from '../../../src/lib/palette-search';
import { COMMAND_IDS, commandList, executeCommand } from '../../../src/lib/commands';
import {
  ID,
  defaultRequests,
  ipcLog,
  treeOf,
  bootWorkspace,
  boot,
  callCount,
  errorInfo,
  lastCall,
  one,
  openRequest,
  press,
  row,
  tabs,
  tabIds,
  tabRequestId,
  toast,
  tr,
  typeInto,
  userSettings,
} from '../harness';
import {
  activate,
  bigWorkspace,
  find,
  gone,
  hasKey,
  ipcCount,
  openPalette,
  option,
  options,
  paletteInput,
  query,
  runFromPalette,
  settle,
  waitOption,
} from './helpers';

function req(id: string, name: string, url: string): PaletteRequest {
  return { id, name, url, method: 'GET', path: [] };
}

function requestIds(items: ReturnType<typeof searchPalette>['items']): string[] {
  return items.flatMap((i) => (i.kind === 'request' ? [i.request.id] : []));
}

describe('opening and closing the palette', () => {
  it('opens as a modal dialog with the input focused and closes back to the previous focus', async () => {
    await bootWorkspace();
    const before = await row(ID.list);
    before.focus();
    await openPalette();
    const dialog = one('palette')!;
    expect(dialog.getAttribute('role')).toBe('dialog');
    expect(dialog.getAttribute('aria-modal')).toBe('true');

    press('k', { mod: true, code: 'KeyK' });
    await gone('palette');
    expect(document.activeElement).toBe(before);

    await openPalette();
    press('Escape', {}, paletteInput());
    await gone('palette');
    expect(document.activeElement).toBe(before);
  });
});

describe('palette search', () => {
  it('matches accent-free queries and returns names verbatim', () => {
    const { items } = searchPalette('dang nhap', [req('a', 'Logout', 'https://x/logout'), req('b', 'Đăng nhập', 'https://x/login')], []);
    expect(items[0].kind).toBe('request');
    if (items[0].kind !== 'request') return;
    expect(items[0].request.id).toBe('b');
    expect(items[0].request.name).toBe('Đăng nhập');
  });

  it('matches URLs and ranks exact over prefix over contiguous over scattered, ties by name then id', () => {
    const login = req('u', 'Sign in', 'https://x/auth/login');
    expect(requestIds(searchPalette('lgn', [login], []).items)).toEqual(['u']);

    const list = [
      req('scattered', 'u-s-e-r-s', 'https://z/1'),
      req('contiguous', 'all users here', 'https://z/2'),
      req('prefix', 'users list', 'https://z/3'),
      req('exact', 'users', 'https://z/4'),
    ];
    expect(requestIds(searchPalette('users', list, []).items)).toEqual(['exact', 'prefix', 'contiguous', 'scattered']);

    const ties = [req('2', 'beta', 'https://z/b'), req('3', 'alpha', 'https://z/a'), req('1', 'alpha', 'https://z/c')];
    expect(requestIds(searchPalette('zz', ties.map((r) => ({ ...r, url: `https://zz/${r.id}` })), []).items)).toEqual(['1', '3', '2']);
  });

  it('every whitespace-separated token must match the name or the URL', () => {
    const users = req('l', 'List users', 'https://x/users');
    expect(requestIds(searchPalette('usr lst', [users], []).items)).toEqual(['l']);
    expect(requestIds(searchPalette('usr zzz', [users], []).items)).toEqual([]);
    const blank = searchPalette('   ', [users], [{ id: 'save', label: 'Save' }]);
    expect(blank).toEqual(searchPalette('', [users], [{ id: 'save', label: 'Save' }]));
    expect(requestIds(blank.items)).toEqual(['l']);
  });

  it('answers 20 queries over 5,000 requests within 50 ms each at the 95th percentile', () => {
    const requests: PaletteRequest[] = [];
    for (let i = 0; i < 5000; i++) {
      const pad = 'segment'.repeat(1 + (i % 9)).slice(0, 10 + (i % 60));
      requests.push(req(`r${i}`, `Request ${i} ${pad.slice(0, 8)}`, `https://api.example.com/${pad}/${i}`.slice(0, 20 + (i % 60))));
    }
    const queries = ['req', 'r 1', 'api', 'seg', 'xmp', '12', '4999', 'request 7', 'ex co', 'sgmt', 'q', 'a', 'zz', 'https', 'ple', 'rq 99', 'nt', 'm/se', 'st 3', 'e'];
    // Warm-up (JIT), then each query is timed several times and stands for its median, so one
    // scheduler hiccup under a loaded machine does not become the p95; a slow search still fails.
    for (const q of queries.slice(0, 3)) searchPalette(q, requests, []);
    const RUNS = 5;
    const times: number[] = [];
    for (const q of queries) {
      const runs: number[] = [];
      for (let r = 0; r < RUNS; r++) {
        const t0 = performance.now();
        const { items } = searchPalette(q, requests, []);
        runs.push(performance.now() - t0);
        expect(items.length).toBeLessThanOrEqual(50);
      }
      runs.sort((a, b) => a - b);
      times.push(runs[Math.floor(RUNS / 2)]);
    }
    times.sort((a, b) => a - b);
    expect(times[Math.ceil(times.length * 0.95) - 1]).toBeLessThanOrEqual(50);
  });
});

describe('palette results', () => {
  it('finds requests inside folders collapsed in the sidebar', async () => {
    await bootWorkspace();
    await executeCommand('collapse-all');
    await waitFor(() => expect(document.querySelector(`[data-testid="tree-row"][data-id="${ID.logout}"]`)).toBeNull());
    await openPalette();
    const all = flattenRequests(treeOf(defaultRequests()).nodes[0]).map((r) => r.id);
    expect(all).toEqual(expect.arrayContaining([ID.login, ID.logout, ID.refresh, ID.list, ID.del]));
    await query('logout');
    await waitFor(() => expect(option(ID.logout)).toBeDefined());
  });

  it('renders at most 50 options and reports the full count', async () => {
    const big = bigWorkspace(120);
    await bootWorkspace({ requests: big.requests, handlers: big.handlers });
    await openPalette();
    await query('item');
    await waitFor(() => expect(options().filter((o) => o.dataset.kind === 'request')).toHaveLength(50));
    // D2: commands share the result list (`Switch environment` fuzzy-matches `item`), so the count is the full match total; AR-125: Intl-formatted.
    const commands = commandList().map((c) => ({ id: c.id, label: tr('en', c.labelKey), keywords: c.keywords }));
    const total = searchPalette('item', big.ids.map((id) => req(id, big.requests[id].name, big.requests[id].url)), commands).total;
    expect(one('palette-count')!.textContent).toContain(new Intl.NumberFormat('en').format(total));
  });

  it('with 5,000 requests a one-letter query renders at most 50 options and counts every match', async () => {
    const big = bigWorkspace(5000);
    await bootWorkspace({ requests: big.requests, handlers: big.handlers });
    await openPalette();
    await query('7');
    await waitFor(() => expect(options().length).toBeGreaterThan(0));
    expect(options().length).toBeLessThanOrEqual(50);
    const commands = commandList().map((c) => ({ id: c.id, label: tr('en', c.labelKey), keywords: c.keywords }));
    const requests = big.ids.map((id) => req(id, big.requests[id].name, big.requests[id].url));
    const expected = searchPalette('7', requests, commands).total;
    expect(expected).toBeGreaterThan(50);
    // AR-125: numbers are Intl-formatted per locale (`1,356` in en).
    expect(one('palette-count')!.textContent).toContain(new Intl.NumberFormat('en').format(expected));
  });

  it('arrow keys move the active option and Enter opens the request and restores focus', async () => {
    await bootWorkspace();
    const before = await row(ID.stats);
    before.focus();
    const input = await openPalette();
    await query('a');
    expect(one('palette')!.querySelector('[role="listbox"]')).not.toBeNull();
    expect(options().every((o) => o.getAttribute('role') === 'option')).toBe(true);
    const seen: (string | null)[] = [];
    for (const key of ['ArrowDown', 'ArrowDown', 'ArrowUp', 'End', 'Home']) {
      await fireEvent.keyDown(input, { key });
      seen.push(input.getAttribute('aria-activedescendant'));
    }
    const ids = options().map((o) => o.id);
    expect(seen[0]).not.toBe(seen[1]);
    expect(seen[2]).toBe(seen[0]);
    expect(seen[3]).toBe(ids[ids.length - 1]);
    expect(seen[4]).toBe(ids[0]);

    await query('list users');
    await activate(option(ID.list)!);
    await fireEvent.keyDown(input, { key: 'Enter' });
    await gone('palette');
    await waitFor(() => {
      const active = tabs().find((t) => t.hasAttribute('data-active'));
      expect(active && tabRequestId(active)).toBe(ID.list);
    });
    expect(document.activeElement).toBe(before);
  });

  it('returns focus to the app chrome when the element focused before opening is gone', async () => {
    await bootWorkspace();
    const temp = document.createElement('button');
    document.body.appendChild(temp);
    temp.focus();
    await openPalette();
    temp.remove();
    await query('stats');
    await activate(option(ID.stats)!);
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    await gone('palette');
    expect(document.activeElement?.closest('[data-testid="window"]')).not.toBeNull();
  });

  it('a query without matches shows the empty state and Enter does nothing', async () => {
    await bootWorkspace();
    await openPalette();
    await query('qqqqzzzzxxxx');
    await find('palette-empty');
    expect(options()).toHaveLength(0);
    expect(one('palette-count')!.textContent).toContain('0');
    const before = ipcCount();
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    await settle();
    expect(ipcCount()).toBe(before);
    expect(one('palette')).not.toBeNull();
  });

  it('typing a query sends no command to the backend', async () => {
    await bootWorkspace();
    await openPalette();
    await settle();
    const before = ipcCount();
    let text = '';
    for (const ch of 'list users') {
      text += ch;
      await fireEvent.input(paletteInput(), { target: { value: text } });
    }
    await settle(50);
    expect(text).toHaveLength(10);
    expect(ipcCount()).toBe(before);
  });
});

describe('commands in the palette', () => {
  it('an empty query lists the requests then the commands; a leading > lists commands only', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    await openPalette();
    await query('');
    const kinds = options().map((o) => o.dataset.kind);
    expect(kinds.lastIndexOf('request')).toBeLessThan(kinds.indexOf('command'));
    expect(options().some((o) => o.dataset.kind === 'request' && o.textContent?.includes('List users'))).toBe(true);
    await query('>');
    expect(options().length).toBeGreaterThan(0);
    expect(options().every((o) => o.dataset.kind === 'command')).toBe(true);
  });

  it('the catalogue holds every planned command with labels in both languages', () => {
    const planned = [
      'send', 'save', 'new-request', 'new-request-graphql', 'new-request-websocket', 'new-request-sse', 'close-tab', 'focus-url', 'cancel', 'cheatsheet', 'toggle-orientation', 'toggle-sidebar',
      'tab-1', 'tab-2', 'tab-3', 'tab-4', 'tab-5', 'tab-6', 'tab-7', 'tab-8', 'tab-9',
      'palette', 'theme-light', 'theme-dark', 'theme-system', 'open-settings', 'edit-shortcuts', 'toggle-console',
      'open-window', 'detach-tab', 'open-beside', 'collection-docs', 'compare-previous', 'env-switch',
      // M3B AC-16.a
      'cookies-open',
      // M4 AC-14.b, AC-14.d
      'import-open', 'request-code',
      // M4R AC-07.f, AC-11.f, D38
      'undo', 'duplicate', 'copy-curl', 'save-example', 'toggle-environments', 'expand-all', 'collapse-all',
      'new-workspace', 'open-folder', 'open-workspaces',
      // M4R D49
      'toggle-inspector',
      // request history
      'toggle-history',
      // M5C AC-17.a
      'run-collection',
      // M6B AC-08.a
      'load-test', 'monitors',
      // M7B AC-03.f
      'new-request-grpc', 'new-request-mcp',
      // M8A AC-03.f
      'new-request-socketio',
      // M8B AC-03.f
      'new-request-mqtt', 'new-request-soap',
      // M9A AC-23.f
      'api-design',
      // M10 AC-22.e
      'git-open',
      // M11A AC-26.d, AC-26.g, AC-27.c, AC-27.d
      'extensions-open', 'template-save', 'snippet-save-body', 'snippet-insert',
      // M12A AC-22.b
      'toggle-assistant',
      // M13 AC-07.a
      'update-check',
    ];
    expect([...COMMAND_IDS].sort()).toEqual([...planned].sort());
    for (const c of commandList()) {
      expect(c.labelKey).toBe(`palette-cmd-${c.id}`);
      expect(hasKey('en', c.labelKey), `en ${c.labelKey}`).toBe(true);
      expect(hasKey('vi', c.labelKey), `vi ${c.labelKey}`).toBe(true);
    }
  });

  // M13 AC-07.a: "Check for Updates…" is rendered in the palette with its label, in en and in vi.
  it('the update check command is shown in the palette with its label in en and vi', async () => {
    for (const language of ['en', 'vi'] as const) {
      await bootWorkspace({ settings: userSettings({ language }) });
      await openPalette();
      const label = tr(language, 'palette-cmd-update-check');
      expect(label.trim()).not.toBe('');
      expect(label).not.toBe('palette-cmd-update-check');
      await query(`>${label}`);
      const shown = await waitOption('update-check');
      expect(shown.dataset.kind).toBe('command');
      expect(shown.textContent).toContain(label);
      press('Escape', {}, paletteInput());
      await gone('palette');
    }
  });

  it('choosing the dark theme saves it and applies it; new request matches its shortcut', async () => {
    await bootWorkspace();
    await runFromPalette('theme-dark', '>dark');
    await waitFor(() => expect(lastCall('settings_set')?.settings.theme).toBe('Dark'));
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('dark'));

    const viaPalette = callCount('item_create');
    await runFromPalette('new-request', '>new');
    await waitFor(() => expect(callCount('item_create')).toBe(viaPalette + 1));
    const paletteArgs = lastCall('item_create');

    await bootWorkspace();
    press('n', { mod: true, code: 'KeyN' });
    await waitFor(() => expect(callCount('item_create')).toBe(1));
    expect(Object.keys(lastCall('item_create')).sort()).toEqual(Object.keys(paletteArgs).sort());
    expect(lastCall('item_create').kind).toEqual(paletteArgs.kind);
  });

  it('send from the palette flushes the pending edit first, like the shortcut', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    const url = await find('url-input');
    await typeInto(url, 'https://api.x/users?page=2');
    await runFromPalette('send', '>send');
    await waitFor(() => expect(callCount('request_send')).toBe(1));
    await settle();
    expect(callCount('request_send')).toBe(1);
    const order = ipcLog;
    const lastEdit = order.lastIndexOf('request_edit');
    expect(lastEdit).toBeGreaterThanOrEqual(0);
    expect(lastEdit).toBeLessThan(order.indexOf('request_send'));
  });

  // Superseded by M3 AC-04.c and M4R AC-23.d: env-switch is enabled once a workspace is open and
  // reopens the palette on its environments.
  it('the environment switcher is enabled with a workspace and reopens the palette on the environments', async () => {
    await bootWorkspace();
    await openPalette();
    await query('>');
    const env = await waitOption('env-switch');
    expect(env.getAttribute('aria-disabled')).not.toBe('true');
    await activate(env);
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    await waitFor(() => expect(paletteInput().value).toBe('@'));
    await waitFor(() => expect(options().length).toBeGreaterThan(0));
    expect(options().every((o) => o.dataset.kind === 'env')).toBe(true);
  });

  it('the environment switcher is disabled with a translated reason without a workspace and does nothing', async () => {
    await boot({ settings: userSettings({ recent_workspaces: [] }) });
    await openPalette();
    await query('>');
    const env = await waitOption('env-switch');
    expect(env.getAttribute('aria-disabled')).toBe('true');
    expect(env.textContent).toContain(tr('en', 'app-cmd-no-workspace'));
    await activate(env);
    const before = ipcCount();
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    await settle();
    expect(ipcCount()).toBe(before);
    expect(one('palette')).not.toBeNull();
  });

  it('a running command is not started twice and a failing one shows a translated toast', async () => {
    let release: (v: unknown) => void = () => {};
    await bootWorkspace({
      handlers: { request_save: () => new Promise((r) => (release = r)) },
    });
    await openRequest(ID.list, true);
    const first = executeCommand('save');
    const second = executeCommand('save');
    await settle();
    expect(callCount('request_save')).toBe(1);
    release({ request: null, dirty: false, conflict: null });
    await Promise.allSettled([first, second]);

    await bootWorkspace({
      handlers: {
        request_save: () => {
          throw errorInfo('workspace.read_only');
        },
      },
    });
    await openRequest(ID.list, true);
    await runFromPalette('save', '>save');
    await toast('workspace.read_only');
  });

  it('send without any tab is disabled with a reason and calls nothing', async () => {
    await boot();
    await openPalette();
    await query('>send');
    const send = await waitOption('send');
    expect(tabIds()).toEqual([]);
    expect(send.getAttribute('aria-disabled')).toBe('true');
    expect((send.textContent ?? '').length).toBeGreaterThan(tr('en', 'palette-cmd-send').length);
    await activate(send);
    const before = ipcCount();
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    await settle();
    expect(ipcCount()).toBe(before);
    expect(callCount('request_send')).toBe(0);
  });
});
