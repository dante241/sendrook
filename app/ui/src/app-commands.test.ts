// Command handlers of the main window: `toggle-history` switching to the History view and back,
// `compare-previous` turning the focused viewer's comparison on (previous response, else the newest
// stored send, harmless without either), and the data folder notice shown once at start-up.
//
// Clause → test (AC-15.b default keys / CheatSheet and AC-15.g ↑/↓ belong to the sidebar task; the
// History view clauses live in src/lib/components/history/history-view.test.ts):
//   AC-15.b toggle-history handler   ac15_b switches to the History view and back to the requests when run again
//   AC-18.c compare-previous         ac18_c turns the comparison on against the previous response;
//                                    ac18_c without a previous response compares with the newest stored send;
//                                    ac18_c run while the comparison is on keeps it on;
//                                    ac18_c with neither a previous response nor stored sends it does not fail
//   AC-19.m start-up notice          ac19_m a moved data folder shows the move with its warnings, asked once;
//                                    ac19_m warnings alone show a warning message with its warnings button;
//                                    ac19_m no notice shows nothing
//   AC-20.b notice strings           ac20_b the notice strings exist in en and vi without an em dash
//   AC-24.b request://open           ac24_b_request_open_opens_the_request_in_the_active_tab,
//                                    ac24_b_request_open_of_an_open_request_activates_its_tab
//   AC-17.d native menu item         ac17_d_menu_run_collection_opens_the_runner

import { cleanup, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it } from 'vitest';
import App from './App.svelte';
import { calls, emitEvent, mockCommands } from './test/ipc-mock';
import type { DataDirNotice_Serialize, Diagnostic_Serialize, HistorySummary_Serialize, ResponseView_Serialize } from './lib/bindings';
import { executeCommand } from './lib/commands';
import { setLang, t } from './lib/i18n';
import type { CommandName } from './lib/ipc';
import { historySelected } from './lib/stores/history-view';
import { notify } from './lib/stores/notify';
import { responses } from './lib/stores/responses';
import { settings } from './lib/stores/settings';
import { tabs } from './lib/stores/tabs';
import { view } from './lib/stores/view';

type Json = any;
type Handlers = Partial<Record<CommandName, (args: Json) => unknown>>;

const sources = import.meta.glob('../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const WS = '01HXAPPCMW0000000000000W01';
const COL = '01HXAPPCMC0000000000000C01';
const REQ = '01HXAPPCMR0000000000000R01';
const CURRENT = '01HXAPPCMS0000000000000S02';
const PREVIOUS = '01HXAPPCMS0000000000000S01';
const H1 = '01HXAPPCMH0000000000000H01';
const H2 = '01HXAPPCMH0000000000000H02';
const BODY = 'a\nB\nc\n';
const URL_USERS = 'https://api.x/users';

const TREE = {
  root: '/w',
  name: 'Commands WS',
  read_only: false,
  nodes: [
    {
      id: COL,
      kind: 'Collection',
      name: 'Users',
      method: null,
      url: null,
      children: [{ id: REQ, kind: 'Request', name: 'Users', method: 'GET', url: URL_USERS, children: [] }],
    },
  ],
};

function stored(id: string, ago: number): HistorySummary_Serialize {
  return {
    id,
    workspace_id: WS,
    request_id: REQ,
    request_name: 'Users',
    environment_id: null,
    environment_name: null,
    started_unix_ms: Date.now() - ago * 60_000,
    elapsed_us: 2000,
    method: 'GET',
    url: URL_USERS,
    outcome: 'completed',
    status: 200,
    reason: 'OK',
    error_code: null,
    body_len: BODY.length,
    truncated: false,
    redacted: false,
    preview: '/users',
  };
}

function response(previous: string | null): ResponseView_Serialize {
  return {
    snapshot_id: CURRENT,
    previous_snapshot_id: previous,
    history_id: null,
    source: { type: 'live' },
    status: 200,
    reason: 'OK',
    version: 'HTTP/1.1',
    url: URL_USERS,
    headers: [['content-type', 'text/plain']],
    cookies: [],
    size: { headers: 40, wire: BODY.length, body: BODY.length } as Json,
    timing: { dns: 0, connect: 0, tls: 0, ttfb: 1000, download: 1000, total: 2000 } as Json,
    redirects: [],
    tls: null,
    sent: { method: 'GET', url: URL_USERS, version: 'HTTP/1.1', headers: [], body_size: 0 },
    encoding: null,
    body: { len: BODY.length, mime: 'text/plain', is_text: true, wire_len: null } as Json,
    warnings: [],
  };
}

function request(id: string): Json {
  return {
    id,
    name: 'Users',
    method: 'GET',
    url: URL_USERS,
    params: [],
    path_params: [],
    headers: [],
    disabled_auto_headers: [],
    body: { type: 'none' },
    auth: { type: 'inherit' },
    settings: {},
  };
}

function userSettings(): Json {
  return {
    language: 'en',
    theme: 'Light',
    editor_font: null,
    editor_font_size: 13,
    ui_zoom_pct: 100,
    layout: { orientation: 'Vertical', sidebar_visible: true, sidebar_px: 260, split_ratio: 0.5 },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2097152,
    allow_outside_workspace: false,
    recent_workspaces: ['/w'],
    history: { max_days: 30, max_entries: 5000, max_body_bytes: 1_048_576, per_request: 10 },
  };
}

interface World {
  /** Stored sends of the request, newest first. */
  history: HistorySummary_Serialize[];
  notice: DataDirNotice_Serialize | null;
}

function backend(w: World, extra: Handlers = {}): Handlers {
  const initial = userSettings();
  const lines = BODY.split('\n');
  return {
    app_info: () => ({
      version: '0.1.0',
      system_locale: 'en-US',
      settings_path: '/data/settings.json',
      data_dir: '/data',
      data_dir_warnings: [],
      history_error: null,
      startup_ms: 1,
      settings_error: null,
      platform: 'linux',
      appearance: null,
    }),
    app_data_dir_notice: () => w.notice,
    settings_get: () => ({ settings: initial, revision: 0 }),
    settings_set: (a) => ({ settings: a.settings, revision: 1 }),
    window_bootstrap: () => ({
      label: 'main',
      window_key: 'main',
      workspace: null,
      startup_workspace: '/w',
      tabs: [],
      active_tab: null,
      secondary_tab: null,
      settings: { settings: initial, revision: 0 },
    }),
    workspace_open: () => ({ tree: TREE, warnings: [] }),
    workspace_tree: () => TREE,
    workspace_recent: () => ['/w'],
    workspace_local_get: () => ({ tabs: [], active_tab: null, secondary_tab: null, focused_pane: 'primary' }),
    workspace_local_set: () => null,
    workspace_dirty: () => [],
    template_list: () => ({ workspace: null, items: [], warnings: [] }),
    plugin_list: () => ({ plugins: [], auth_types: [], functions: [], limits: { timeout_ms: 5000, memory_bytes: 67108864 }, warnings: [] }),
    env_list: () => ({ environments: [], globals: [], active: null, revision: 1 }),
    request_get: (a) => ({ request: request(a.id), dirty: false, conflict: null }),
    request_auto_headers: () => [],
    request_inherited_headers: () => [],
    request_send: () => null,
    example_list: () => [],
    history_list: (a) => {
      const q = a.query;
      const list = q.request_id ? w.history.filter((e) => e.request_id === q.request_id) : w.history;
      return { entries: list.slice(0, q.limit || 50), next: null, revision: 1 };
    },
    response_close: () => null,
    response_text: ({ start, count }: Json) => ({ start, lines: lines.slice(start, start + count), total_lines: lines.length }),
    response_search: () => [],
    response_diff: ({ job }: Json) => ({ id: job, total_lines: 2, bytes: 2 }),
    response_diff_page: ({ start }: Json) => ({ start, rows: [], total_rows: 0 }),
    response_document_close: () => null,
    response_transform_cancel: () => true,
    ...extra,
  };
}

const one = (testid: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const settle = (ms = 30) => new Promise((r) => setTimeout(r, ms));

function present(testid: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(testid, root);
    if (!el) throw new Error(`no ${testid}`);
    return el;
  });
}

async function boot(w: World, extra: Handlers = {}) {
  cleanup();
  settings.reset();
  responses.reset();
  tabs.restore([], null);
  notify.clear();
  historySelected.set(null);
  mockCommands(backend(w, extra));
  render(App);
  await waitFor(() => expect(one('split-pane') ?? one('request-pane')).not.toBeNull());
  setLang('en');
}

/** Opens the request in a tab and lets a send of it complete with `view`. */
async function sendAndComplete(shown: ResponseView_Serialize) {
  tabs.openPinned(REQ);
  const tab = get(tabs).active!;
  await present('url-input');
  await executeCommand('send');
  await waitFor(() => expect(calls('request_send')).toHaveLength(1));
  await emitEvent(`response://${tab}`, { Completed: shown });
  await present('status-badge');
}

// AC-24.b: the Runner's Open Request reaches this window as `request://open {request_id}`, which opens
// the request in a tab like choosing it in the sidebar.
describe('request://open', () => {
  const activeRequest = () => {
    const s = get(tabs);
    return s.items.find((tab) => tab.id === s.active)?.requestId ?? null;
  };

  it('ac24_b_request_open_opens_the_request_in_the_active_tab', async () => {
    await boot({ history: [], notice: null });
    expect(activeRequest()).toBeNull();
    await emitEvent('request://open', { request_id: REQ }, 'main');
    await waitFor(() => expect(activeRequest()).toBe(REQ));
    await present('url-input');
    await waitFor(() => expect(calls('request_get')).toContainEqual({ id: REQ }));
  });

  it('ac24_b_request_open_of_an_open_request_activates_its_tab', async () => {
    await boot({ history: [], notice: null });
    await emitEvent('request://open', { request_id: REQ }, 'main');
    await waitFor(() => expect(activeRequest()).toBe(REQ));
    await emitEvent('request://open', { request_id: REQ }, 'main');
    await settle();
    expect(get(tabs).items.filter((tab) => tab.requestId === REQ)).toHaveLength(1);
    expect(activeRequest()).toBe(REQ);
  });
});

// AC-17.d: the native Request menu's "Run Folder…" arrives as `menu://command` `run-collection` and opens
// the Runner on the selected node's container (nothing selected → the first collection).
describe('menu run-collection', () => {
  it('ac17_d_menu_run_collection_opens_the_runner', async () => {
    await boot({ history: [], notice: null }, { window_open_runner: () => 'runner-01HXAPPCMN0000000000000N1' });
    await present('tree-row');
    await emitEvent('menu://command', { command: 'run-collection' }, 'main');
    await waitFor(() => expect(calls('window_open_runner')).toEqual([{ target: { kind: 'item', id: COL } }]));
  });
});

afterEach(() => {
  cleanup();
  view.set('requests');
  tabs.restore([], null);
  responses.reset();
  notify.clear();
  settings.reset();
});

describe('toggle-history', () => {
  it('ac15_b switches to the History view and back to the requests when run again', async () => {
    await boot({ history: [stored(H1, 1)], notice: null });
    await executeCommand('toggle-history');
    await waitFor(() => expect(get(view)).toBe('history'));
    await present('history-list');
    await executeCommand('toggle-history');
    await waitFor(() => expect(get(view)).toBe('requests'));
    await waitFor(() => expect(one('history-list')).toBeNull());
  });
});

describe('compare-previous', () => {
  it('ac18_c turns the comparison on against the previous response', async () => {
    await boot({ history: [stored(H1, 1), stored(H2, 2)], notice: null });
    await sendAndComplete(response(PREVIOUS));
    await executeCommand('compare-previous');
    await waitFor(() => expect(one('resp-compare')?.getAttribute('aria-pressed')).toBe('true'));
    await waitFor(() => expect(calls('response_diff').length).toBeGreaterThan(0));
    const baseline = (calls('response_diff').at(-1) as Json).baseline;
    expect(baseline).toEqual({ type: 'snapshot', id: PREVIOUS });
  });

  it('ac18_c without a previous response compares with the newest stored send', async () => {
    await boot({ history: [stored(H1, 1), stored(H2, 2)], notice: null });
    await sendAndComplete(response(null));
    await executeCommand('compare-previous');
    await waitFor(() => expect(one('resp-compare')?.getAttribute('aria-pressed')).toBe('true'));
    await waitFor(() => expect(calls('response_diff').length).toBeGreaterThan(0));
    expect((calls('response_diff').at(-1) as Json).baseline).toEqual({ type: 'history', id: H1 });
  });

  it('ac18_c run while the comparison is on keeps it on', async () => {
    await boot({ history: [], notice: null });
    await sendAndComplete(response(PREVIOUS));
    await executeCommand('compare-previous');
    await waitFor(() => expect(one('resp-compare')?.getAttribute('aria-pressed')).toBe('true'));
    await executeCommand('compare-previous');
    await settle();
    expect(one('resp-compare')?.getAttribute('aria-pressed')).toBe('true');
  });

  it('ac18_c with neither a previous response nor stored sends it does not fail', async () => {
    await boot({ history: [], notice: null });
    await sendAndComplete(response(null));
    await executeCommand('compare-previous');
    await settle(50);
    expect(get(notify.errors)).toHaveLength(0);
  });
});

describe('data folder notice at start-up', () => {
  const CLEANUP: Diagnostic_Serialize = {
    code: 'settings.data_dir_cleanup_failed',
    args: { path: '/Users/a/Old' },
    message: 'The data was moved, but the old folder /Users/a/Old could not be removed',
  };
  const UNAVAILABLE: Diagnostic_Serialize = {
    code: 'settings.data_dir_unavailable',
    args: { path: '/Volumes/Gone' },
    message: 'The data folder /Volumes/Gone is not available',
  };

  function warningsButton(): HTMLElement | undefined {
    const message = one('status-message');
    if (!message) return undefined;
    return [...message.querySelectorAll<HTMLElement>('button')].find((b) => text(b) === t('notify-warnings', { count: 1 }));
  }

  it('ac19_m a moved data folder shows the move with its warnings, asked once', async () => {
    await boot({ history: [], notice: { moved: { from: '/Users/a/Old', to: '/Users/a/Data', warnings: [CLEANUP] }, warnings: [] } });
    const message = await present('status-message');
    await waitFor(() => expect(text(message)).toContain(t('app-data-dir-moved', { path: '/Users/a/Data' })));
    expect(t('app-data-dir-moved', { path: '/Users/a/Data' })).toMatch(/^Data folder moved/);
    expect(t('app-data-dir-moved', { path: '/Users/a/Data' })).toContain('/Users/a/Data');
    await waitFor(() => expect(warningsButton()).toBeTruthy());
    await settle();
    expect(calls('app_data_dir_notice')).toHaveLength(1);
  });

  it('ac19_m warnings alone show a warning message with its warnings button', async () => {
    await boot({ history: [], notice: { moved: null, warnings: [UNAVAILABLE] } });
    const message = await present('status-message');
    await waitFor(() => expect(text(message)).toContain(t('app-data-dir-warning', { count: 1 })));
    expect(t('app-data-dir-warning', { count: 1 })).not.toBe('app-data-dir-warning');
    await waitFor(() => expect(warningsButton()).toBeTruthy());
    expect(calls('app_data_dir_notice')).toHaveLength(1);
  });

  it('ac19_m no notice shows nothing', async () => {
    await boot({ history: [], notice: null });
    await waitFor(() => expect(calls('app_data_dir_notice')).toHaveLength(1));
    await settle(50);
    expect(one('status-message')).toBeNull();
  });

  it('ac20_b the notice strings exist in en and vi without an em dash', () => {
    for (const lang of ['en', 'vi']) {
      const files = Object.entries(sources)
        .filter(([path]) => path.includes(`/locales/${lang}/`))
        .map(([, body]) => body)
        .join('\n');
      for (const key of ['app-data-dir-moved', 'app-data-dir-warning']) {
        const line = files.split('\n').find((l) => l.startsWith(`${key} =`) || l.startsWith(`${key}=`));
        expect(line, `${lang} ${key}`).toBeTruthy();
        expect(line).not.toContain('—');
      }
    }
  });
});
