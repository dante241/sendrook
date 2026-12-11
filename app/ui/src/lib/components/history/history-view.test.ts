// The History view in the main window: picking a stored send shows it in the content area with the
// request name and a send summary in the toolbar, Request / Response / Compare modes (Response by
// default, the stored response opened once per picked entry and closed when another is picked), the
// error card of a failed send, Open as an unsaved tab, Save to Collection, saving an unsaved tab with
// the save command, closing an edited unsaved tab, and the warnings of masked fields.
//
// Clause → test (AC-15.b handler, AC-18.c and AC-19.m live in src/app-commands.test.ts):
//   AC-15.g Enter → focus history-view  ac15_g Enter in the list keeps the pick and moves the focus…
//   AC-16.a title + subtitle            ac16_a picking a row shows history-view…; ac16_a a failed send names its error code…
//   AC-16.b modes, Response default     ac16_b history-mode offers Request, Response and Compare, Response first
//   AC-16.c Request mode, redacted note ac16_c shows the sent method, URL, masked header…; ac16_c an entry with nothing masked…
//   AC-16.d history_view once / close   ac16_d opens the stored response once per pick and closes the old one…
//   AC-16.e failed → history-error      ac16_e a failed send shows history-error with its code…
//   AC-16.f Open → unsaved tab          ac16_f Open makes an active unsaved tab under the view id…
//   AC-16.g Save to Collection          ac16_g Save to Collection saves the entry under the chosen folder…
//   AC-16.h save on unsaved tab         ac16_h the save command on an unsaved tab asks where…
//   AC-16.i no collection               ac16_i without any collection the sheet cannot save and says why
//   AC-16.j close edited unsaved tab    ac16_j closing an edited unsaved tab asks to save or discard…
//   AC-16.k masked_fields warnings      ac16_k masked fields left by Open…; ac16_k masked fields left by Save to Collection…
//   AC-20.b strings en + vi, no —, no literal in .svelte
//                                       ac20_b the toolbar subtitle string…; ac20_b the History view components show no literal text

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { parse } from 'svelte/compiler';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it } from 'vitest';
import App from '../../../App.svelte';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type {
  Diagnostic_Serialize,
  HistoryEntry_Serialize,
  HistorySummary_Serialize,
  ResponseView_Serialize,
  WorkspaceTree_Serialize,
} from '../../bindings';
import { executeCommand } from '../../commands';
import { setLang, t } from '../../i18n';
import type { CommandName } from '../../ipc';
import { historyNow, historySelected } from '../../stores/history-view';
import { historyText } from '../../stores/history';
import { notify } from '../../stores/notify';
import { responses } from '../../stores/responses';
import { settings } from '../../stores/settings';
import { tabs } from '../../stores/tabs';
import { view } from '../../stores/view';

type Json = any;
type Handlers = Partial<Record<CommandName, (args: Json) => unknown>>;

const sources = import.meta.glob('../../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const components = import.meta.glob('/src/**/*.svelte', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;

const WS = '01HXHVIEWW0000000000000W01';
const COL = '01HXHVIEWC0000000000000C01';
const AUTH = '01HXHVIEWF0000000000000F01';
const REQ = '01HXHVIEWR0000000000000R01';
const DRAFT = '01HXHVIEWD0000000000000D01';
const SAVED = '01HXHVIEWS0000000000000S01';
const H = {
  login: '01HXHVIEWH0000000000000H01',
  refresh: '01HXHVIEWH0000000000000H02',
  failed: '01HXHVIEWH0000000000000H03',
};
const URL_LOGIN = 'https://api.x/auth/login';
const BODY = '{"token":"abc"}';

/** Local time on a December 2026 day. */
const at = (day: number, hour: number, minute: number) => new Date(2026, 11, day, hour, minute).getTime();
const NOW = at(11, 23, 30);

function summary(id: string, patch: Partial<HistorySummary_Serialize> = {}): HistorySummary_Serialize {
  return {
    id,
    workspace_id: WS,
    request_id: REQ,
    request_name: 'Login',
    environment_id: '01HXHVIEWE0000000000000E01',
    environment_name: 'Development',
    started_unix_ms: at(11, 23, 4),
    elapsed_us: 182_000,
    method: 'POST',
    url: URL_LOGIN,
    outcome: 'completed',
    status: 200,
    reason: 'OK',
    error_code: null,
    body_len: BODY.length,
    truncated: false,
    redacted: true,
    preview: '/auth/login',
    ...patch,
  };
}

/** Newest first: Login (masked secrets), Refresh token (cut body, nothing masked), a failed send. */
const ENTRIES: HistorySummary_Serialize[] = [
  summary(H.login),
  summary(H.refresh, {
    request_name: 'Refresh token',
    started_unix_ms: at(11, 22, 51),
    status: 401,
    reason: 'Unauthorized',
    truncated: true,
    redacted: false,
    url: 'https://api.x/auth/refresh',
    preview: '/auth/refresh',
  }),
  summary(H.failed, {
    request_name: 'Revoke token',
    method: 'DELETE',
    started_unix_ms: at(11, 21, 30),
    outcome: 'failed',
    status: null,
    reason: null,
    error_code: 'http.connect',
    elapsed_us: null,
    redacted: false,
    url: 'https://api.x/auth/tokens/current',
    preview: '/auth/tokens/current',
  }),
];

const byId = (id: string) => ENTRIES.find((e) => e.id === id)!;

function request(id: string, name = 'Login'): Json {
  return {
    id,
    name,
    method: 'POST',
    url: URL_LOGIN,
    params: [],
    path_params: [],
    headers: [{ key: 'Authorization', value: '***', enabled: true }],
    disabled_auto_headers: [],
    body: { type: 'raw', content_type: 'application/json', text: '{"password":"***"}' },
    auth: { type: 'inherit' },
    settings: {},
  };
}

function storedEntry(id: string): HistoryEntry_Serialize {
  const s = byId(id);
  return {
    summary: s,
    parent_id: AUTH,
    request: request(s.request_id, s.request_name),
    sent: {
      method: s.method,
      url: s.url,
      version: 'HTTP/1.1',
      headers: [
        { name: 'Authorization', value: '***', origin: { kind: 'request', id: null, name: null } as Json },
        { name: 'Content-Type', value: 'application/json', origin: { kind: 'request', id: null, name: null } as Json },
      ],
      body_size: 18,
    },
    request_body: { type: 'text', text: '{"password":"***"}', truncated: false },
    response:
      s.outcome === 'failed'
        ? null
        : {
            status: s.status!,
            reason: s.reason!,
            version: 'HTTP/1.1',
            headers: [['content-type', 'application/json']],
            size: { headers: 40, wire: BODY.length, body: BODY.length } as Json,
            timing: null,
            mime: 'application/json',
          },
    warnings: [],
  };
}

function stored(id: string): ResponseView_Serialize {
  const s = byId(id);
  return {
    snapshot_id: `01HXHVIEWN00000000000000${id.slice(-2)}`,
    previous_snapshot_id: null,
    history_id: id,
    source: { type: 'history', history_id: id, truncated: s.truncated },
    status: s.status ?? 0,
    reason: s.reason ?? '',
    version: 'HTTP/1.1',
    url: s.url,
    headers: [['content-type', 'application/json']],
    cookies: [],
    size: { headers: 40, wire: BODY.length, body: BODY.length } as Json,
    timing: null,
    redirects: [],
    tls: null,
    sent: null,
    encoding: null,
    body: { len: BODY.length, mime: 'application/json', is_text: true, wire_len: null } as Json,
    warnings: [],
  };
}

const MASKED: Diagnostic_Serialize = {
  code: 'history.masked_fields',
  args: { fields: 'headers.X-Api-Key' },
  message: 'Masked values were not restored: headers.X-Api-Key',
};

function treeWith(nodes: Json[]): WorkspaceTree_Serialize {
  return { root: '/w', name: 'History WS', read_only: false, nodes } as WorkspaceTree_Serialize;
}

const reqNode = (id: string, name: string) => ({ id, kind: 'Request', name, method: 'POST', url: URL_LOGIN, children: [] });

/** Collection `Users` › folder `Auth` › `Login`, plus whatever was saved into `Auth`. */
function collections(saved: Json[] = []): WorkspaceTree_Serialize {
  return treeWith([
    {
      id: COL,
      kind: 'Collection',
      name: 'Users',
      method: null,
      url: null,
      children: [{ id: AUTH, kind: 'Folder', name: 'Auth', method: null, url: null, children: [reqNode(REQ, 'Login'), ...saved] }],
    },
  ]);
}

interface World {
  tree: WorkspaceTree_Serialize;
  openWarnings: Diagnostic_Serialize[];
  saveWarnings: Diagnostic_Serialize[];
}
let world: World;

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

function backend(extra: Handlers = {}): Handlers {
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
    app_data_dir_notice: () => null,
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
    workspace_open: () => ({ tree: world.tree, warnings: [] }),
    workspace_tree: () => world.tree,
    workspace_recent: () => ['/w'],
    workspace_local_get: () => ({ tabs: [], active_tab: null, secondary_tab: null, focused_pane: 'primary' }),
    workspace_local_set: () => null,
    workspace_dirty: () => [],
    env_list: () => ({ environments: [], globals: [], active: null, revision: 1 }),
    request_get: (a) => ({ request: request(a.id), dirty: false, conflict: null }),
    request_auto_headers: () => [],
    request_inherited_headers: () => [],
    request_save: () => null,
    request_discard: (a) => ({ request: request(a.id), dirty: false, conflict: null }),
    request_edit: (a) => ({ request: { ...request(a.id), url: a.edit?.Url ?? URL_LOGIN }, dirty: true, conflict: null }),
    example_list: () => [],
    history_list: (a) => {
      const q = a.query;
      const list = q.request_id ? ENTRIES.filter((e) => e.request_id === q.request_id) : ENTRIES;
      return { entries: list.slice(0, q.limit || 50), next: null, revision: 1 };
    },
    history_get: (a) => storedEntry(a.id),
    history_view: (a) => (byId(a.id).outcome === 'failed' ? null : stored(a.id)),
    history_open: (a) => ({
      draft: { request: request(DRAFT, byId(a.id).request_name), dirty: false, conflict: null },
      parent_id: AUTH,
      view: byId(a.id).outcome === 'failed' ? null : stored(a.id),
      warnings: world.openWarnings,
    }),
    history_save: () => ({ request_id: SAVED, warnings: world.saveWarnings }),
    request_save_as: (a) => {
      world.tree = collections([reqNode(a.id, a.name ?? 'Login')]);
      return { request_id: a.id, warnings: [] };
    },
    response_close: () => null,
    response_text: ({ start, count }: Json) => ({ start, lines: lines.slice(start, start + count), total_lines: lines.length }),
    response_search: () => [],
    response_document_close: () => null,
    ...extra,
  };
}

// ---------------------------------------------------------------- DOM helpers

const one = (testid: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const all = (testid: string, root: ParentNode = document) => Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`));
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const settle = (ms = 20) => new Promise((r) => setTimeout(r, ms));

function present(testid: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(testid, root);
    if (!el) throw new Error(`no ${testid}`);
    return el;
  });
}

function rowOf(id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = all('history-row').find((r) => r.dataset.historyId === id);
    if (!el) throw new Error(`no history row ${id}`);
    return el;
  });
}

/** Whether a control is turned off, natively or for assistive technology. */
const disabled = (el: HTMLElement) => (el as HTMLButtonElement).disabled === true || el.getAttribute('aria-disabled') === 'true';

/** Everything a control says about itself: its text, tooltip and description. */
function explained(el: HTMLElement): string {
  const described = (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => text(document.getElementById(id)));
  return [el.title, el.getAttribute('aria-description') ?? '', ...described].join(' ').trim();
}

/** Picks the collection or folder named `name` in the sheet's parent chooser. */
async function chooseParent(sheet: HTMLElement, name: string, id: string) {
  const parent = await present('stc-parent', sheet);
  if (parent instanceof HTMLSelectElement) {
    const option = [...parent.options].find((o) => o.value === id || text(o) === name);
    expect(option, `parent option ${name}`).toBeTruthy();
    await fireEvent.change(parent, { target: { value: option!.value } });
    return;
  }
  const choice = await waitFor(() => {
    const el = [...parent.querySelectorAll<HTMLElement>('[role="option"], [role="treeitem"], [role="radio"], button, li')].find(
      (e) => text(e) === name,
    );
    if (!el) throw new Error(`no parent choice ${name}`);
    return el;
  });
  await fireEvent.click(choice);
}

/** The status message's button that lists its warnings. */
function warningsButton(): HTMLElement | undefined {
  const message = one('status-message');
  if (!message) return undefined;
  return [...message.querySelectorAll<HTMLElement>('button')].find((b) => text(b) === t('notify-warnings', { count: 1 }));
}

// ---------------------------------------------------------------- mounting

async function boot(extra: Handlers = {}) {
  cleanup();
  settings.reset();
  responses.reset();
  tabs.restore([], null);
  notify.clear();
  historySelected.set(null);
  historyText.set('');
  mockCommands(backend(extra));
  render(App);
  await waitFor(() => expect(one('split-pane') ?? one('request-pane')).not.toBeNull());
  setLang('en');
  historyNow.set(NOW);
}

/** Switches the sidebar to History and waits for its rows. */
async function showHistory() {
  await fireEvent.click(await present('sidebar-view-history'));
  await rowOf(H.login);
  historyNow.set(NOW);
}

/** Picks the row of entry `id` and waits for the content area to show it. */
async function pick(id: string): Promise<HTMLElement> {
  await fireEvent.click(await rowOf(id));
  return present('history-view');
}

/** Opens the picked entry as an unsaved tab and waits for it. */
async function openDraft(id: string) {
  await showHistory();
  await pick(id);
  await fireEvent.click(await present('history-open'));
  await waitFor(() => expect(document.querySelector('[data-testid="tab"][data-unsaved="true"]')).not.toBeNull());
}

function freshWorld(patch: Partial<World> = {}) {
  world = { tree: collections(), openWarnings: [], saveWarnings: [], ...patch };
}

afterEach(() => {
  cleanup();
  historySelected.set(null);
  historyText.set('');
  view.set('requests');
  tabs.restore([], null);
  responses.reset();
  notify.clear();
  settings.reset();
});

// ---------------------------------------------------------------- the view

describe('History view: picked entry', () => {
  it('ac16_a picking a row shows history-view with the request name and send summary in the toolbar', async () => {
    freshWorld();
    await boot();
    await showHistory();
    await pick(H.login);
    await waitFor(() => expect(text(one('toolbar-title'))).toBe('Login'));
    await waitFor(() =>
      expect(text(one('toolbar-subtitle'))).toMatch(/^Today (23:04|11:04\sPM) · Development · 200 OK · 182 ms$/u),
    );
  });

  it('ac16_a a failed send names its error code in the toolbar subtitle', async () => {
    freshWorld();
    await boot();
    await showHistory();
    await pick(H.failed);
    await waitFor(() => expect(text(one('toolbar-title'))).toBe('Revoke token'));
    await waitFor(() => expect(text(one('toolbar-subtitle'))).toContain('http.connect'));
    expect(text(one('toolbar-subtitle'))).toContain('Development');
  });

  it('ac16_b history-mode offers Request, Response and Compare, Response first', async () => {
    freshWorld();
    await boot();
    await showHistory();
    const pane = await pick(H.login);
    const mode = await present('history-mode');
    for (const id of ['history-mode-request', 'history-mode-response', 'history-mode-compare']) {
      expect(one(id, mode), id).not.toBeNull();
    }
    await present('response-viewer', pane);
    expect(one('history-request')).toBeNull();
    await fireEvent.click(one('history-mode-request', mode)!);
    await present('history-request', pane);
    await fireEvent.click(one('history-mode-compare', mode)!);
    await present('history-compare', pane);
  });

  it('ac15_g Enter in the list keeps the pick and moves the focus into history-view', async () => {
    freshWorld();
    await boot();
    await showHistory();
    const row = await rowOf(H.refresh);
    await fireEvent.click(row);
    const pane = await present('history-view');
    const list = await present('history-list');
    const active = document.activeElement as HTMLElement | null;
    await fireEvent.keyDown(active && list.contains(active) ? active : row, { key: 'Enter' });
    expect(get(historySelected)?.id).toBe(H.refresh);
    await waitFor(() => expect(pane.contains(document.activeElement)).toBe(true));
  });
});

describe('History view: Request mode', () => {
  it('ac16_c shows the sent method, URL, masked header and masked body, read-only, with the redacted note', async () => {
    freshWorld();
    await boot();
    await showHistory();
    await pick(H.login);
    await fireEvent.click(await present('history-mode-request'));
    const req = await present('history-request');
    await waitFor(() => expect(text(req)).toContain(URL_LOGIN));
    expect(text(req)).toContain('POST');
    // The header is one line or row: its name and masked value together, nothing else.
    const header = [...req.querySelectorAll<HTMLElement>('*')].find((el) => /^Authorization:?\s*\*\*\*$/.test(text(el)));
    expect(header, 'a line or row reading "Authorization: ***"').toBeTruthy();
    expect(text(req)).toContain('***');
    expect(text(req)).toContain('"password":"***"');
    expect(text(req)).not.toContain('abc');
    const editable = req.querySelectorAll(
      'input:not([disabled]):not([readonly]), textarea:not([disabled]):not([readonly]), select:not([disabled]), [contenteditable="true"], [contenteditable=""]',
    );
    expect(editable).toHaveLength(0);
    await present('history-redacted-note');
  });

  it('ac16_c an entry with nothing masked has no redacted note', async () => {
    freshWorld();
    await boot();
    await showHistory();
    await pick(H.refresh);
    await fireEvent.click(await present('history-mode-request'));
    const req = await present('history-request');
    await waitFor(() => expect(text(req)).toContain('https://api.x/auth/refresh'));
    await settle();
    expect(one('history-redacted-note')).toBeNull();
  });
});

describe('History view: Response mode', () => {
  it('ac16_d opens the stored response once per pick and closes the old one when another row is picked', async () => {
    freshWorld();
    await boot();
    await showHistory();
    const pane = await pick(H.login);
    await waitFor(() => expect(calls('history_view')).toHaveLength(1));
    const first = calls('history_view')[0] as Json;
    expect(first.id).toBe(H.login);
    expect(typeof first.viewId).toBe('string');
    const viewer = await present('response-viewer', pane);
    await present('history-view-badge', viewer);
    expect(one('history-truncated')).toBeNull();
    await settle();
    expect(calls('history_view')).toHaveLength(1);

    await fireEvent.click(await rowOf(H.refresh));
    await waitFor(() => expect(calls('history_view')).toHaveLength(2));
    const second = calls('history_view')[1] as Json;
    expect(second.id).toBe(H.refresh);
    expect(second.viewId).not.toBe(first.viewId);
    await waitFor(() =>
      expect(calls('response_close').some((c) => Object.values(c as Json).includes(first.viewId))).toBe(true),
    );
    await present('history-truncated', await present('history-view'));
    await present('history-view-badge');
  });

  it('ac16_e a failed send shows history-error with its code and turns Response and Compare off', async () => {
    freshWorld();
    await boot();
    await showHistory();
    const pane = await pick(H.failed);
    const card = await present('history-error', pane);
    expect(text(card)).toContain('http.connect');
    await waitFor(() => expect(disabled(one('history-mode-response')!)).toBe(true));
    expect(disabled(one('history-mode-compare')!)).toBe(true);
    expect(disabled(one('history-mode-request')!)).toBe(false);
  });
});

// ---------------------------------------------------------------- Open, Save, save as

describe('History actions', () => {
  it('ac16_f Open makes an active unsaved tab under the view id with the stored response, back on requests', async () => {
    freshWorld();
    await boot();
    await showHistory();
    await pick(H.login);
    await fireEvent.click(await present('history-open'));
    await waitFor(() => expect(calls('history_open')).toHaveLength(1));
    const { viewId, id } = calls('history_open')[0] as Json;
    expect(id).toBe(H.login);
    await waitFor(() => expect(get(tabs).active).toBe(viewId));
    expect(get(tabs).items.find((tab) => tab.id === viewId)?.requestId).toBe(DRAFT);
    await waitFor(() => expect(get(view)).toBe('requests'));
    const tab = await waitFor(() => {
      const el = document.querySelector<HTMLElement>('[data-testid="tab"][data-unsaved="true"]');
      if (!el) throw new Error('no unsaved tab');
      return el;
    });
    expect(tab.getAttribute('aria-selected')).toBe('true');
    const viewer = await present('response-viewer');
    await waitFor(() => expect(text(one('status-badge', viewer))).toContain('200'));
    expect(calls('history_open')).toHaveLength(1);
  });

  it('ac16_k masked fields left by Open show a status message whose warnings list the field', async () => {
    freshWorld({ openWarnings: [MASKED] });
    await boot();
    await openDraft(H.login);
    await present('status-message');
    const button = await waitFor(() => {
      const b = warningsButton();
      if (!b) throw new Error('no warnings button');
      return b;
    });
    await fireEvent.click(button);
    await waitFor(() => expect(document.body.textContent).toContain('headers.X-Api-Key'));
  });

  it('ac16_g Save to Collection saves the entry under the chosen folder with its default name', async () => {
    freshWorld();
    await boot();
    await showHistory();
    await pick(H.login);
    await fireEvent.click(await present('history-save'));
    const sheet = await present('save-to-collection');
    await chooseParent(sheet, 'Auth', AUTH);
    const name = (await present('stc-name', sheet)) as HTMLInputElement;
    expect(name.value).toBe('Login');
    const save = await present('stc-save', sheet);
    await waitFor(() => expect(disabled(save)).toBe(false));
    await fireEvent.click(save);
    await waitFor(() => expect(calls('history_save')).toHaveLength(1));
    expect(calls('history_save')[0]).toEqual({ id: H.login, parent: AUTH, name: 'Login' });
    await present('status-message');
    await settle();
    expect(calls('history_save')).toHaveLength(1);
  });

  it('ac16_k masked fields left by Save to Collection show the warnings button too', async () => {
    freshWorld({ saveWarnings: [MASKED] });
    await boot();
    await showHistory();
    await pick(H.login);
    await fireEvent.click(await present('history-save'));
    const sheet = await present('save-to-collection');
    await chooseParent(sheet, 'Auth', AUTH);
    await fireEvent.click(await present('stc-save', sheet));
    await waitFor(() => expect(calls('history_save')).toHaveLength(1));
    const button = await waitFor(() => {
      const b = warningsButton();
      if (!b) throw new Error('no warnings button');
      return b;
    });
    await fireEvent.click(button);
    await waitFor(() => expect(document.body.textContent).toContain('headers.X-Api-Key'));
  });

  it('ac16_i without any collection the sheet cannot save and says why', async () => {
    freshWorld({ tree: treeWith([]) });
    await boot();
    await showHistory();
    await pick(H.login);
    await fireEvent.click(await present('history-save'));
    const sheet = await present('save-to-collection');
    const save = await present('stc-save', sheet);
    expect(disabled(save)).toBe(true);
    // The reason is told on the button (tooltip / description) or in a message of the sheet.
    const notes = [...sheet.querySelectorAll<HTMLElement>('[role="alert"], [role="status"], [role="note"], [aria-live]')].map(text);
    expect([explained(save), ...notes].join(' ').trim(), 'a reason why saving is off').not.toBe('');
    await fireEvent.click(save);
    await settle();
    expect(calls('history_save')).toHaveLength(0);
  });

  it('ac16_h the save command on an unsaved tab asks where and saves it as a request there', async () => {
    freshWorld();
    await boot();
    await openDraft(H.login);
    await executeCommand('save');
    const sheet = await present('save-to-collection');
    await chooseParent(sheet, 'Auth', AUTH);
    await fireEvent.click(await present('stc-save', sheet));
    await waitFor(() => expect(calls('request_save_as')).toHaveLength(1));
    expect(calls('request_save_as')[0]).toMatchObject({ id: DRAFT, parent: AUTH });
    expect(calls('request_save')).toHaveLength(0);
    await waitFor(() => expect(document.querySelector('[data-testid="tab"][data-unsaved="true"]')).toBeNull());
    expect(get(tabs).items.some((tab) => tab.requestId === DRAFT)).toBe(true);
  });

  it('ac16_j closing an edited unsaved tab asks to save or discard like any request', async () => {
    freshWorld();
    await boot();
    await openDraft(H.login);
    const field = await present('url-input');
    const url = (field.matches('input, textarea') ? field : field.querySelector('input, textarea')) as HTMLInputElement;
    url.focus();
    await fireEvent.input(url, { target: { value: 'https://api.x/auth/login2' } });
    await fireEvent.change(url, { target: { value: 'https://api.x/auth/login2' } });
    url.blur();
    await fireEvent.blur(url);
    await waitFor(() => expect(calls('request_edit').length).toBeGreaterThan(0));
    await waitFor(() => expect(get(tabs).items.find((tab) => tab.requestId === DRAFT)?.dirty).toBe(true));
    await executeCommand('close-tab');
    await present('confirm-save');
    await present('confirm-discard');
    expect(get(tabs).items.some((tab) => tab.requestId === DRAFT)).toBe(true);
  });
});

// ---------------------------------------------------------------- strings

describe('History view strings', () => {
  const files = (lang: string) =>
    Object.entries(sources)
      .filter(([path]) => path.includes(`/locales/${lang}/`))
      .map(([, body]) => body)
      .join('\n');
  const keys = (body: string) => new Set([...body.matchAll(/^([a-z][\w-]*)\s*=/gm)].map((m) => m[1]));

  it('ac20_b the toolbar subtitle string exists in en and vi without an em dash, and en and vi hold the same keys', () => {
    for (const lang of ['en', 'vi']) {
      const line = files(lang)
        .split('\n')
        .find((l) => /^history-subtitle\s*=/.test(l));
      expect(line, `${lang} history-subtitle`).toBeTruthy();
      expect(line).not.toContain('—');
    }
    const en = keys(files('en'));
    const vi = keys(files('vi'));
    expect([...en].filter((k) => !vi.has(k)), 'keys missing in vi').toEqual([]);
    expect([...vi].filter((k) => !en.has(k)), 'keys missing in en').toEqual([]);
  });

  it('ac20_b the History view components show no literal text', () => {
    // Components that render one of the view's testids (a `data-testid` attribute or a `testid` prop,
    // not a `[data-testid=…]` selector).
    const VIEW_IDS =
      /\s(?:data-)?testid=\{?["'`](history-view|history-mode|history-request|history-redacted-note|history-error|history-open|history-save|save-to-collection|stc-save)["'`]/;
    const own = Object.entries(components).filter(([, source]) => VIEW_IDS.test(source));
    expect(own.length, 'components rendering the History view testids').toBeGreaterThan(0);
    const TEXT_ATTRIBUTES = new Set(['title', 'placeholder', 'aria-label', 'alt', 'label']);
    const found: string[] = [];
    const literal = (node: Json): string | null => {
      if (node?.type === 'Text') return String(node.data);
      if (node?.type === 'ExpressionTag' && node.expression?.type === 'Literal' && typeof node.expression.value === 'string')
        return node.expression.value;
      return null;
    };
    const walk = (path: string, value: Json): void => {
      if (Array.isArray(value)) return value.forEach((v) => walk(path, v));
      if (!value || typeof value !== 'object') return;
      const own = literal(value);
      if (own !== null && /\p{L}/u.test(own)) found.push(`${path}: ${JSON.stringify(own.trim())}`);
      for (const [key, child] of Object.entries(value)) {
        if (key === 'attributes') {
          for (const attr of child as Json[]) {
            if (attr.type !== 'Attribute' || !TEXT_ATTRIBUTES.has(attr.name)) continue;
            for (const part of Array.isArray(attr.value) ? attr.value : [attr.value]) {
              const s = literal(part);
              if (s !== null && /\p{L}/u.test(s)) found.push(`${path}: ${attr.name}=${JSON.stringify(s.trim())}`);
            }
          }
        } else if (key !== 'expression' && key !== 'metadata') {
          walk(path, child);
        }
      }
    };
    for (const [path, source] of own) walk(path, parse(source, { modern: true }).fragment);
    expect(found).toEqual([]);
  });
});
