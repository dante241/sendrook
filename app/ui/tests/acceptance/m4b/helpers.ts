// Helpers of the request-history acceptance files: a fixed clock, `HistorySummary` /
// `HistoryEntry` fixtures shaped like the generated bindings, a mocked history store behind
// the history commands (`history_list` filters by text / request and pages with `before`),
// and boots of the main window (Shop world), the Settings window and the Workspaces window.
//
// Clause → test map lives at the top of each test file.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { expect } from 'vitest';
import { ID, boot, byTestId, diffRow, request, responseView, userSettings, type Json, type World } from '../harness';
import { bootShop, find, load, settle, text } from '../m4r/helpers';

export { ID };

// ---------------------------------------------------------------- clock

/** "Now" of every history fixture: 15 Jan 2026, 23:30 local time. */
export const NOW = new Date(2026, 0, 15, 23, 30).getTime();

export function at(day: number, hour: number, minute: number): number {
  return new Date(2026, 0, day, hour, minute).getTime();
}

// ---------------------------------------------------------------- fixtures

export const WS = '01HXACCEPTW0000000000000W2';
export const DEV = '01HXACCEPTV0000000000000E1';
export const DRAFT = '01HXACCEPTR0000000000000D1';
export const SAVED = '01HXACCEPTR0000000000000N1';

export const H = {
  /** Login, today 23:04, 200 OK, 182 ms, Development, redacted. */
  login: '01HXACCEPTH0000000000000H1',
  /** Login, today 22:10, 200 OK. */
  login2: '01HXACCEPTH0000000000000H2',
  /** Login, yesterday 09:00, 401. */
  login3: '01HXACCEPTH0000000000000H3',
  /** List users, yesterday 10:00, 404. */
  list: '01HXACCEPTH0000000000000H4',
  /** Delete user, 10 Jan, failed `http.connect`. */
  failed: '01HXACCEPTH0000000000000H5',
  /** Logout, 12 Jan, 200 OK, truncated body. */
  truncated: '01HXACCEPTH0000000000000H6',
} as const;

export function summary(id: string, patch: Json = {}): Json {
  return {
    id,
    workspace_id: WS,
    request_id: ID.login,
    request_name: 'Login',
    environment_id: DEV,
    environment_name: 'Development',
    started_unix_ms: at(15, 23, 4),
    elapsed_us: 182_000,
    method: 'POST',
    url: 'https://api.shop.example/auth/login',
    outcome: 'completed',
    status: 200,
    reason: 'OK',
    error_code: null,
    body_len: 64,
    truncated: false,
    redacted: false,
    preview: '/auth/login',
    ...patch,
  };
}

/** Newest first. */
export function entries(): Json[] {
  return [
    summary(H.login, { redacted: true }),
    summary(H.login2, { started_unix_ms: at(15, 22, 10), elapsed_us: 95_000 }),
    summary(H.list, {
      request_id: ID.list,
      request_name: 'List users',
      method: 'GET',
      url: 'https://api.shop.example/users',
      preview: '/users',
      started_unix_ms: at(14, 10, 0),
      status: 404,
      reason: 'Not Found',
    }),
    summary(H.login3, { started_unix_ms: at(14, 9, 0), status: 401, reason: 'Unauthorized' }),
    summary(H.truncated, {
      request_id: ID.logout,
      request_name: 'Logout',
      started_unix_ms: at(12, 8, 0),
      preview: '/auth/logout',
      truncated: true,
      body_len: 4_000_000,
    }),
    summary(H.failed, {
      request_id: ID.del,
      request_name: 'Delete user',
      method: 'DELETE',
      url: 'https://api.shop.example/users/1',
      preview: '/users/1',
      started_unix_ms: at(10, 16, 45),
      outcome: 'failed',
      status: null,
      reason: null,
      error_code: 'http.connect',
      elapsed_us: null,
    }),
  ];
}

/** `HistoryEntry` of summary `s`: template masked, sent copy, request body, response. */
export function full(s: Json): Json {
  const sentHeaders = [
    { name: 'Authorization', value: '***', origin: { kind: 'request', id: null, name: null } },
    { name: 'Content-Type', value: 'application/json', origin: { kind: 'request', id: null, name: null } },
  ];
  return {
    summary: s,
    parent_id: ID.auth,
    request: request(s.request_id, s.request_name, s.method, '{{baseUrl}}' + s.preview, {
      headers: [{ key: 'Authorization', value: 'Bearer {{token}}', enabled: true }],
    }),
    sent: s.outcome === 'failed' ? null : { method: s.method, url: s.url, version: 'HTTP/1.1', headers: sentHeaders, body_size: 40 },
    request_body: { type: 'text', text: '{"email":"a@b.c","password":"***"}', truncated: false },
    response:
      s.outcome === 'failed'
        ? null
        : {
            status: s.status,
            reason: s.reason,
            version: 'HTTP/1.1',
            headers: [
              ['Content-Type', 'application/json'],
              ['X-Request-Id', '1'],
            ],
            size: { headers: 100, wire: 64, body: 64 },
            timing: null,
            mime: 'application/json',
          },
    warnings: [],
  };
}

export function storedView(s: Json): Json {
  return responseView({
    status: s.status,
    reason: s.reason,
    bodyText: '{"access_token": "***", "token_type": "Bearer"}',
    source: { type: 'history', history_id: s.id, truncated: s.truncated },
  });
}

export interface Store {
  entries: Json[];
  /** `history_list` answers with this error (an `ErrorInfo`) instead. */
  error: Json | null;
  /** `history_open` warnings. */
  openWarnings: Json[];
  /** `history_save` / `request_save_as` warnings. */
  saveWarnings: Json[];
  /** Page size the mock serves at most (the UI asks 50). */
  pageSize: number;
}

export function store(patch: Partial<Store> = {}): Store {
  return { entries: entries(), error: null, openWarnings: [], saveWarnings: [], pageSize: 50, ...patch };
}

function matches(e: Json, text: string): boolean {
  const t = text.toLowerCase();
  return [e.request_name, e.url, e.preview].some((v) =>
    String(v ?? '')
      .toLowerCase()
      .includes(t),
  );
}

/** History command handlers over `s` (state is read on each call, so tests can mutate it). */
export function historyHandlers(s: Store, diff: { changedHeaders?: number } = {}): Record<string, (a: Json) => unknown> {
  const byId = (id: string) => s.entries.find((e) => e.id === id);
  return {
    history_list: (a: Json) => {
      if (s.error) throw s.error;
      const q = a.query ?? {};
      let list = s.entries.filter((e) => (!q.text || matches(e, q.text)) && (!q.request_id || e.request_id === q.request_id));
      if (q.before) {
        const i = list.findIndex((e) => e.id === q.before.id);
        list = list.slice(i + 1);
      }
      const limit = Math.min(q.limit || 50, s.pageSize);
      const page = list.slice(0, limit);
      const last = page[page.length - 1];
      const next = list.length > limit && last ? { started_unix_ms: last.started_unix_ms, id: last.id } : null;
      return { entries: page, next, revision: 1 };
    },
    history_get: (a: Json) => {
      const e = byId(a.id);
      if (!e) throw { code: 'history.not_found', message: 'history.not_found message', detail: { id: a.id } };
      return full(e);
    },
    history_view: (a: Json) => {
      const e = byId(a.id);
      return e && e.outcome !== 'failed' ? storedView(e) : null;
    },
    history_open: (a: Json) => {
      const e = byId(a.id)!;
      return {
        draft: { request: request(DRAFT, e.request_name, e.method, '{{baseUrl}}' + e.preview), dirty: false, conflict: null },
        parent_id: ID.auth,
        view: e.outcome === 'failed' ? null : storedView(e),
        warnings: s.openWarnings,
      };
    },
    history_save: () => ({ request_id: SAVED, warnings: s.saveWarnings }),
    request_save_as: (a: Json) => ({ request_id: a.id, warnings: s.saveWarnings }),
    history_delete: (a: Json) => a.ids.length,
    history_clear: () => {
      const n = s.entries.length;
      s.entries = [];
      return n;
    },
    response_diff: (a: Json) => ({
      id: a.job,
      total_lines: 6,
      bytes: 120,
      changed_headers: a.part === 'headers' ? (diff.changedHeaders ?? 1) : null,
    }),
    app_data_dir_notice: () => null,
    window_has_main: () => true,
    window_run_command: () => null,
  };
}

/** Body diff of the compare fixture: 2 deleted + 2 inserted lines ("+2 −2"). */
export function compareRows(): Json[] {
  return [
    diffRow('equal', 1, 1, '{'),
    diffRow('delete', 2, null, '  "expires_in": 900,'),
    diffRow('delete', 3, null, '  "scope": "read",'),
    diffRow('insert', null, 2, '  "expires_in": 3600,'),
    diffRow('insert', null, 3, '  "scope": "read write",'),
    diffRow('equal', 4, 4, '}'),
  ];
}

// ---------------------------------------------------------------- boots

/**
 * Main window (Shop world, workspace open) with history store `s`; the clock is fixed at NOW.
 * The view and history stores are module state: each boot starts them as a fresh window does.
 */
export async function bootHistory(s: Store = store(), patch: Partial<World> = {}, diff: { changedHeaders?: number } = {}) {
  const { view } = await load<Json>('lib/stores/view.ts');
  const { historyText } = await load<Json>('lib/stores/history.ts');
  const { historySelected, historyMode } = await load<Json>('lib/stores/history-view.ts');
  view.set('requests');
  historyText.set('');
  historySelected.set(null);
  historyMode.set('response');
  const booted = await bootShop({
    diffRows: compareRows(),
    ...patch,
    handlers: { ...historyHandlers(s, diff), ...(patch.handlers ?? {}) },
  });
  const { historyNow } = await load<Json>('lib/stores/history-view.ts');
  historyNow.set(NOW);
  return booted;
}

/** Switches the sidebar to History and waits for the list. */
export async function openHistory(): Promise<HTMLElement> {
  await fireEvent.click(await find('sidebar-view-history'));
  return find('history-list');
}

export function historyRows(): HTMLElement[] {
  return byTestId('history-row');
}

export async function rowOf(id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const r = historyRows().find((el) => el.dataset.historyId === id);
    if (!r) throw new Error(`history-row ${id} not shown`);
    return r;
  });
}

/** Selects entry `id` in the sidebar and waits for the history view. */
export async function select(id: string): Promise<HTMLElement> {
  await openHistory();
  await fireEvent.click(await rowOf(id));
  return find('history-view');
}

/** The Settings window (`?view=settings`) with `patch` over its world. */
export async function bootSettings(patch: Partial<World> = {}) {
  const { default: SettingsWindow } = await load<{ default: Json }>('SettingsWindow.svelte');
  window.history.replaceState(null, '', '/?view=settings');
  const booted = await boot(
    {
      label: 'settings',
      windowKey: 'settings',
      settings: userSettings({ onboarding_seen: true }),
      ...patch,
      handlers: { ...historyHandlers(store()), ...(patch.handlers ?? {}) },
    },
    { app: SettingsWindow },
  );
  await find('settings-window');
  return booted;
}

/** Opens the Data section of the Settings window. */
export async function dataSection(): Promise<HTMLElement> {
  const section = await find('settings-section-data');
  await fireEvent.click(section);
  await settle();
  return section;
}

/** The input inside a settings row (or the row itself). */
export function inputOf(el: HTMLElement): HTMLInputElement {
  return (el instanceof HTMLInputElement ? el : el.querySelector('input')) as HTMLInputElement;
}

/** Confirms the open alert dialog: its `*-confirm` button, else its last button. */
export async function confirmAlert(): Promise<void> {
  const alert = await waitFor(() => {
    const a = document.querySelector<HTMLElement>('[role="alertdialog"]');
    if (!a) throw new Error('no alert dialog');
    return a;
  });
  const buttons = Array.from(alert.querySelectorAll<HTMLButtonElement>('button'));
  const confirm = buttons.find((b) => b.dataset.testid?.endsWith('-confirm')) ?? buttons[buttons.length - 1];
  await fireEvent.click(confirm);
}

/** Number shown by the "N warning(s)" button of the status message (opens it). */
export async function openWarnings(): Promise<string> {
  const msg = await find('status-message');
  const button = Array.from(msg.querySelectorAll<HTMLElement>('button')).find((b) => /warning/i.test(text(b)));
  expect(button, 'status message has a warnings button').toBeTruthy();
  expect(text(button!)).toMatch(/\b1 warning\b/);
  await fireEvent.click(button!);
  await settle();
  return text(document.body);
}
