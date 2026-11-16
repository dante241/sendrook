// Shared harness for the UI acceptance suite: a mocked IPC world (via
// `src/test/ipc-mock.ts`), JSON fixtures shaped like the generated bindings,
// browser stubs jsdom lacks, Fluent lookups straight from `locales/`, a recording
// context-menu backend, and DOM helpers driven only by `data-testid`.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { FluentBundle, FluentResource } from '@fluent/bundle';
import { mockWindows } from '@tauri-apps/api/mocks';
import { expect, vi } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../src/test/ipc-mock';
import { setMenuBackend, type MenuEntry } from '../../src/lib/native-menu';
import { tabs as tabStore } from '../../src/lib/stores/tabs';
import { settings as settingsStore } from '../../src/lib/stores/settings';
import App from '../../src/App.svelte';
import type { RequestTab } from '../../src/lib/components/editor/request-tabs';

export { calls, emitEvent };

// ---------------------------------------------------------------- ids

export const ID = {
  users: '01HXACCEPTC0000000000000C1',
  admin: '01HXACCEPTC0000000000000C2',
  auth: '01HXACCEPTF0000000000000F1',
  login: '01HXACCEPTR0000000000000R1',
  list: '01HXACCEPTR0000000000000R2',
  del: '01HXACCEPTR0000000000000R3',
  stats: '01HXACCEPTR0000000000000R4',
  logout: '01HXACCEPTR0000000000000R5',
  refresh: '01HXACCEPTR0000000000000R6',
} as const;

// ---------------------------------------------------------------- fixtures

export type Json = any;

export function kv(key: string, value: string, enabled = true, description?: string): Json {
  return description === undefined ? { key, value, enabled } : { key, value, enabled, description };
}

export function request(id: string, name: string, method: string, url: string, patch: Json = {}): Json {
  return {
    id,
    name,
    method,
    url,
    params: [],
    path_params: [],
    headers: [],
    disabled_auto_headers: [],
    body: { type: 'none' },
    auth: { type: 'inherit' },
    settings: {},
    ...patch,
  };
}

export function treeNode(id: string, kind: 'Collection' | 'Folder' | 'Request', name: string, children: Json[] = [], method: string | null = null, url: string | null = null): Json {
  return { id, kind, name, method, url, children };
}

/** Requests of the default workspace, keyed by id. */
export function defaultRequests(): Record<string, Json> {
  return {
    [ID.login]: request(ID.login, 'Đăng nhập', 'POST', 'https://api.x/login'),
    [ID.logout]: request(ID.logout, 'Logout', 'POST', 'https://api.x/logout'),
    [ID.refresh]: request(ID.refresh, 'Refresh', 'POST', 'https://api.x/refresh'),
    [ID.list]: request(ID.list, 'List users', 'GET', 'https://api.x/users'),
    [ID.del]: request(ID.del, 'Delete', 'DELETE', 'https://api.x/items'),
    [ID.stats]: request(ID.stats, 'Stats', 'GET', 'https://api.x/stats'),
  };
}

/**
 * Users → [Auth → [Đăng nhập, Logout, Refresh], List users, Delete]; Admin → [Stats].
 */
export function treeOf(requests: Record<string, Json>, readOnly = false): Json {
  const leaf = (id: string) => {
    const r = requests[id];
    return treeNode(id, 'Request', r.name, [], r.method, r.url);
  };
  const present = (ids: string[]) => ids.filter((id) => requests[id]).map(leaf);
  return {
    root: '/w',
    name: 'Demo WS',
    read_only: readOnly,
    nodes: [
      treeNode(ID.users, 'Collection', 'Users', [
        treeNode(ID.auth, 'Folder', 'Auth', present([ID.login, ID.logout, ID.refresh])),
        ...present([ID.list, ID.del]),
      ]),
      treeNode(ID.admin, 'Collection', 'Admin', present([ID.stats])),
    ],
  };
}

export function userSettings(patch: Json = {}): Json {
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
    ...patch,
  };
}

export function appInfo(patch: Json = {}): Json {
  return {
    version: '0.1.0',
    system_locale: 'en-US',
    settings_path: '/data/settings.json',
    data_dir: '/data',
    startup_ms: 12,
    settings_error: null,
    platform: 'linux',
    appearance: null,
    ...patch,
  };
}

export function errorInfo(code: string, detail: Record<string, string> = {}, message = `${code} message`): Json {
  return { code, message, detail };
}

export function timing(patch: Json = {}): Json {
  return { dns: 1000, connect: 2000, tls: 3000, ttfb: 4000, download: 10000, total: 20000, ...patch };
}

export function responseView(patch: Json = {}): Json {
  const body = patch.bodyText ?? '{"id": 1, "name": "a"}';
  const view: Json = {
    status: 200,
    reason: 'OK',
    version: 'HTTP/1.1',
    url: 'https://api.x/users',
    headers: [['Content-Type', 'application/json']],
    cookies: [],
    size: { headers: 100, wire: body.length, body: body.length },
    timing: timing(),
    redirects: [],
    tls: null,
    sent: {
      method: 'GET',
      url: 'https://api.x/users',
      version: 'HTTP/1.1',
      headers: [['Host', 'api.x']],
      body_size: 0,
    },
    encoding: null,
    body: { len: body.length, mime: 'application/json', is_text: true, wire_len: null },
    warnings: [],
  };
  const { bodyText: _ignored, ...rest } = patch;
  return { ...view, ...rest };
}

// ---------------------------------------------------------------- world

export interface World {
  requests: Record<string, Json>;
  readOnly: boolean;
  settings: Json;
  info: Json;
  local: Json;
  dirty: string[];
  autoHeaders: Json[];
  explain: Json;
  /** Text served by `response_text` (whole body, split into lines). */
  responseBody: string;
  /** Extra / replacing command handlers. */
  handlers: Record<string, (args: Json) => unknown>;
}

function decode(s: string): string {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
}

/** Minimal edit semantics so the mocked draft follows what the UI sends. */
function applyEdit(r: Json, edit: Json): Json {
  const [kind, value] = Object.entries(edit)[0] as [string, Json];
  const next = { ...r };
  switch (kind) {
    case 'Url': {
      const [base, query] = String(value).split(/\?(.*)/s);
      next.url = base;
      if (query !== undefined) {
        next.params = query
          .split('&')
          .filter(Boolean)
          .map((pair) => {
            const [k, v = ''] = pair.split(/=(.*)/s);
            return kv(decode(k), decode(v));
          });
      }
      break;
    }
    case 'Params':
      next.params = value;
      break;
    case 'PathParams':
      next.path_params = value;
      break;
    case 'Headers':
      next.headers = value;
      break;
    case 'DisabledAutoHeaders':
      next.disabled_auto_headers = value;
      break;
    case 'Body':
      next.body = value;
      break;
    case 'Settings':
      next.settings = value;
      break;
    case 'Name':
      next.name = value;
      break;
    case 'Method':
      next.method = value;
      break;
  }
  return next;
}

export function arg(a: Json, snake: string): Json {
  const camel = snake.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
  return a?.[snake] ?? a?.[camel];
}

export function lastCall(cmd: string): Json {
  const all = calls(cmd as never) as Json[];
  return all[all.length - 1];
}

export function callCount(cmd: string): number {
  return (calls(cmd as never) as Json[]).length;
}

export function defaultWorld(): World {
  const requests = defaultRequests();
  return {
    requests,
    readOnly: false,
    settings: userSettings(),
    info: appInfo(),
    local: { open_tabs: [], active_tab: null, active_env: null },
    dirty: [],
    autoHeaders: [
      { name: 'Host', value: 'api.x', disabled: false, overridden: false },
      { name: 'User-Agent', value: 'sendrook/0.1.0', disabled: false, overridden: false },
      { name: 'Accept', value: '*/*', disabled: false, overridden: false },
      { name: 'Accept-Encoding', value: 'gzip, deflate, br', disabled: false, overridden: false },
    ],
    explain: {
      effective: {
        timeout_ms: 5000,
        follow_redirects: true,
        max_redirects: 10,
        verify_tls: false,
        proxy: null,
        client_cert: null,
        spill_bytes: 10485760,
      },
      sources: {
        timeout_ms: 'Workspace',
        follow_redirects: 'Default',
        max_redirects: 'Default',
        verify_tls: { Folder: ID.auth },
        proxy: 'Default',
        client_cert: 'Default',
        spill_bytes: 'Default',
      },
      levels: [],
    },
    responseBody: '{"id": 1, "name": "a"}',
    handlers: {},
  };
}

function handlers(w: World): Record<string, (args: Json) => unknown> {
  const drafts: Record<string, Json> = {};
  const draft = (id: string) => ({
    request: drafts[id] ?? w.requests[id],
    dirty: Boolean(drafts[id]) || w.dirty.includes(id),
    conflict: null,
  });
  const tree = () => treeOf(w.requests, w.readOnly);
  const lines = () => w.responseBody.split('\n');
  return {
    app_info: () => w.info,
    app_reveal_data_dir: () => null,
    settings_get: () => w.settings,
    settings_set: (a) => {
      w.settings = a.settings;
      return null;
    },
    workspace_open: () => ({ tree: tree(), warnings: [] }),
    workspace_create: () => ({ tree: tree(), warnings: [] }),
    workspace_tree: () => tree(),
    workspace_recent: () => w.settings.recent_workspaces ?? [],
    workspace_local_get: () => w.local,
    workspace_local_set: () => null,
    workspace_dirty: () => [...new Set([...w.dirty, ...Object.keys(drafts)])],
    workspace_relative_path: (a) => String(a.path).replace(/^\/w\//, ''),
    workspace_file_size: () => 1229,
    item_create: () => [ID.list, tree()],
    item_rename: () => tree(),
    item_delete: () => ({ undo: 7, tree: tree() }),
    item_restore: () => tree(),
    item_duplicate: () => [ID.list, tree()],
    item_move: () => tree(),
    item_path: (a) => `/w/collections/${a.id}.req.yaml`,
    item_reveal: () => null,
    settings_explain: () => w.explain,
    settings_set_level: () => w.explain,
    request_get: (a) => draft(a.id),
    request_edit: (a) => {
      drafts[a.id] = applyEdit(drafts[a.id] ?? w.requests[a.id], a.edit);
      return draft(a.id);
    },
    request_save: (a) => {
      if (drafts[a.id]) w.requests[a.id] = drafts[a.id];
      delete drafts[a.id];
      return draft(a.id);
    },
    request_discard: (a) => {
      delete drafts[a.id];
      return draft(a.id);
    },
    request_resolve_conflict: (a) => draft(a.id),
    request_auto_headers: () => w.autoHeaders,
    request_bulk_to_text: (a) =>
      (a.rows as Json[]).map((r) => `${r.enabled ? '' : '// '}${r.key}: ${r.value}`).join('\n'),
    request_bulk_from_text: (a) =>
      String(a.text)
        .split('\n')
        .filter((l) => l.trim())
        .map((l) => {
          const off = l.trim().startsWith('//');
          const [k, v = ''] = l.replace(/^\s*\/\/\s*/, '').split(/:\s*(.*)/s);
          return kv(k.trim(), v, !off);
        }),
    request_format_body: (a) => JSON.stringify(JSON.parse(a.text), null, 2),
    request_import_curl: (a) => [draft(a.id), []],
    request_export_curl: (a) => `curl '${w.requests[a.id]?.url ?? ''}'`,
    request_send: () => null,
    request_cancel: () => true,
    response_text: (a) => {
      const all = lines();
      const start = Number(a.start ?? 0);
      const count = Number(a.count ?? 200);
      return { start, lines: all.slice(start, start + count), total_lines: all.length };
    },
    response_bytes: (a) => {
      const bytes = new TextEncoder().encode(w.responseBody);
      const offset = Number(a.offset ?? 0);
      const part = bytes.subarray(offset, offset + Number(a.len ?? bytes.length));
      return btoa(String.fromCharCode(...part));
    },
    response_search: (a) => {
      const q = a.q ?? a.query;
      const re = q.regex ? new RegExp(q.pattern, q.case_sensitive ? 'g' : 'gi') : null;
      const hits: Json[] = [];
      lines().forEach((line, i) => {
        if (re) {
          for (const m of line.matchAll(re)) hits.push({ line: i, start: m.index, end: (m.index ?? 0) + m[0].length });
        } else if (line.includes(q.pattern)) {
          const s = line.indexOf(q.pattern);
          hits.push({ line: i, start: s, end: s + q.pattern.length });
        }
      });
      return hits;
    },
    response_save: () => 42,
    response_close: () => null,
    'plugin:window|show': () => null,
    ...w.handlers,
  };
}

// ---------------------------------------------------------------- browser stubs

export const clipboard = { writeText: vi.fn(async (_text: string) => undefined) };

export function installBrowserStubs(opts: { darkScheme?: boolean } = {}) {
  clipboard.writeText.mockClear();
  Object.defineProperty(navigator, 'clipboard', { value: clipboard, configurable: true });
  window.matchMedia = ((query: string) => ({
    matches: query.includes('dark') ? Boolean(opts.darkScheme) : false,
    media: query,
    onchange: null,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {},
    dispatchEvent: () => false,
  })) as never;
  if (!('createObjectURL' in URL)) {
    (URL as Json).createObjectURL = () => 'blob:acceptance/1';
    (URL as Json).revokeObjectURL = () => {};
  } else {
    URL.createObjectURL = () => 'blob:acceptance/1';
  }
  if (typeof (window as Json).PointerEvent === 'undefined') {
    class PointerEventStub extends MouseEvent {
      pointerId: number;
      constructor(type: string, init: Json = {}) {
        super(type, init);
        this.pointerId = init.pointerId ?? 1;
      }
    }
    (window as Json).PointerEvent = PointerEventStub;
    (globalThis as Json).PointerEvent = PointerEventStub;
  }
  if (!Element.prototype.setPointerCapture) {
    Element.prototype.setPointerCapture = () => {};
    Element.prototype.releasePointerCapture = () => {};
  }
}

export function dataTransfer(): Json {
  const data: Record<string, string> = {};
  return {
    data,
    dropEffect: 'move',
    effectAllowed: 'all',
    files: [],
    items: [],
    get types() {
      return Object.keys(data);
    },
    setData(k: string, v: string) {
      data[k] = v;
    },
    getData(k: string) {
      return data[k] ?? '';
    },
    clearData() {
      for (const k of Object.keys(data)) delete data[k];
    },
    setDragImage() {},
  };
}

// ---------------------------------------------------------------- boot

/** Mocks every command for `patch`ed world and renders the whole app. */
export async function boot(patch: Partial<World> = {}, opts: { darkScheme?: boolean; app?: Json } = {}) {
  cleanup();
  resetRoot();
  installBrowserStubs(opts);
  const w = { ...defaultWorld(), ...patch };
  mockCommands(handlers(w) as never);
  mockWindows('main');
  recordMenus();
  // Tabs and settings stores are module state: start each boot with no tabs and no loaded settings so
  // a previous test's state cannot leak in.
  tabStore.restore([], null);
  settingsStore.reset();
  const result = render(opts.app ?? App);
  await waitFor(() => expect(callCount('app_info')).toBeGreaterThan(0));
  return { world: w, ...result };
}

/** Boots with the default workspace open and waits for the tree. */
export async function bootWorkspace(patch: Partial<World> = {}, opts: { darkScheme?: boolean; app?: Json } = {}) {
  const booted = await boot(patch, opts);
  await screen.findAllByTestId('tree-row', {}, { timeout: 3000 });
  return booted;
}

// ---------------------------------------------------------------- context menus

export interface RecordedMenu {
  items: MenuEntry[];
  at: { x: number; y: number };
}

/** Every menu the app asked the native backend to show since the last boot, oldest first. */
export const menus: RecordedMenu[] = [];

/** Routes context menus to `menus` instead of the native backend. */
export function recordMenus() {
  menus.length = 0;
  setMenuBackend(async (items, at) => {
    menus.push({ items, at });
  });
}

export type MenuItem = Extract<MenuEntry, { id: string }>;

export function menuItems(menu: RecordedMenu): MenuItem[] {
  return menu.items.filter((i): i is MenuItem => 'id' in i);
}

export function menuIds(menu: RecordedMenu): string[] {
  return menuItems(menu).map((i) => i.id);
}

export function menuItem(menu: RecordedMenu, id: string): MenuItem {
  const item = menuItems(menu).find((i) => i.id === id);
  if (!item) throw new Error(`menu has no item ${id} (has ${menuIds(menu).join(', ')})`);
  return item;
}

/** Right-clicks `el`; resolves with the menu the backend received and whether the event was default-prevented. */
export async function openMenu(el: HTMLElement): Promise<{ menu: RecordedMenu; prevented: boolean }> {
  const before = menus.length;
  const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 10, clientY: 20, button: 2 });
  el.dispatchEvent(event);
  const menu = await waitFor(() => {
    if (menus.length === before) throw new Error('no context menu reached the backend');
    return menus[menus.length - 1];
  });
  return { menu, prevented: event.defaultPrevented };
}

/** `<html>` attributes the app sets (theme, platform class, inline tokens) are cleared between boots. */
function resetRoot() {
  const html = document.documentElement;
  for (const attr of ['class', 'style', 'data-theme', 'data-theme-ready', 'data-fixture-ready']) html.removeAttribute(attr);
}

// ---------------------------------------------------------------- DOM helpers

export const MAC = /Mac/i.test(navigator.platform) || /Macintosh/i.test(navigator.userAgent);

export function byTestId(id: string, root: ParentNode = document): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
}

export function one(id: string, root: ParentNode = document): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

export function rows(): HTMLElement[] {
  return byTestId('tree-row');
}

export function rowIds(): string[] {
  return rows().map((r) => r.dataset.id ?? '');
}

export async function row(id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const r = rows().find((el) => el.dataset.id === id);
    if (!r) throw new Error(`tree-row ${id} not rendered`);
    return r;
  });
}

export function tabs(): HTMLElement[] {
  return byTestId('tab');
}

export function tabIds(): string[] {
  return tabs().map((t) => t.dataset.id ?? '');
}

export function has(el: Element | null | undefined, attr: string): boolean {
  if (!el) return false;
  const v = el.getAttribute(attr);
  return v !== null && v !== 'false';
}

export function shown(el: HTMLElement | null): boolean {
  if (!el || !el.isConnected) return false;
  for (let e: HTMLElement | null = el; e; e = e.parentElement) {
    if (e.hidden || e.getAttribute('aria-hidden') === 'true' || e.style.display === 'none') return false;
  }
  return true;
}

/** Keyboard shortcut; `mod` is Cmd on mac, Ctrl elsewhere. */
export function press(key: string, mods: { mod?: boolean; alt?: boolean; shift?: boolean; mac?: boolean; code?: string } = {}, target?: Element) {
  const mac = mods.mac ?? MAC;
  const el = target ?? document.activeElement ?? document.body;
  fireEvent.keyDown(el, {
    key,
    code: mods.code,
    ctrlKey: Boolean(mods.mod) && !mac,
    metaKey: Boolean(mods.mod) && mac,
    altKey: Boolean(mods.alt),
    shiftKey: Boolean(mods.shift),
    bubbles: true,
  });
}

export async function typeInto(el: HTMLElement, value: string) {
  const input = el as HTMLInputElement;
  input.focus();
  await fireEvent.input(input, { target: { value } });
  await fireEvent.change(input, { target: { value } });
}

export async function commit(el: HTMLElement, value: string) {
  await typeInto(el, value);
  await fireEvent.keyDown(el, { key: 'Enter' });
  await fireEvent.blur(el);
}

/** Opens `el`'s context menu through the recording backend and runs item `item`'s action. */
export async function contextMenu(el: HTMLElement, item: string) {
  const { menu } = await openMenu(el);
  const entry = menuItem(menu, item);
  if (entry.enabled === false) throw new Error(`menu item ${item} is disabled`);
  await entry.action();
  await waitFor(() => undefined);
}

/**
 * Waits for `testid`; if absent, clicks through ARIA tabs (sub-panels such as
 * Params/Headers/Body/Settings, Pretty/Raw/Headers/Cookies/Sent) until it shows,
 * and finally mounts `fallback` (a region entry component reading the shared stores).
 */
export async function reveal(testid: string, fallback?: Json): Promise<HTMLElement> {
  const found = () => one(testid);
  try {
    return await waitFor(() => {
      const el = found();
      if (!el) throw new Error('absent');
      return el;
    }, { timeout: 500 });
  } catch {
    // fall through
  }
  const tried = new Set<Element>();
  for (let round = 0; round < 3; round++) {
    const candidates = Array.from(document.querySelectorAll<HTMLElement>('[role="tab"]')).filter((t) => !tried.has(t));
    for (const tab of candidates) {
      tried.add(tab);
      await fireEvent.click(tab);
      const el = found();
      if (el) return el;
    }
  }
  if (fallback) render(fallback);
  return waitFor(() => {
    const el = found();
    if (!el) throw new Error(`${testid} not rendered`);
    return el;
  }, { timeout: 2000 });
}

/** Clicks request sub-tab `key` (`req-tab-<key>`) and waits for its panel. */
export async function requestTab(key: RequestTab): Promise<void> {
  const tab = await waitFor(() => {
    const el = one(`req-tab-${key}`);
    if (!el) throw new Error(`req-tab-${key} not rendered`);
    return el;
  }, { timeout: 3000 });
  await fireEvent.click(tab);
  await waitFor(() => {
    if (document.querySelector(`[data-testid="req-panel"][data-tab="${key}"]`) === null) throw new Error(`req-panel ${key} not shown`);
  });
}

/** Opens the Headers sub-tab and expands its automatic headers. */
export async function showAutoHeaders(): Promise<void> {
  await requestTab('headers');
  const toggle = await waitFor(() => {
    const el = one('auto-headers-toggle');
    if (!el) throw new Error('auto-headers-toggle not rendered');
    return el;
  });
  if (toggle.getAttribute('aria-expanded') !== 'true') await fireEvent.click(toggle);
}

/** Opens `id` in a (preview) tab by clicking its tree row; waits for the draft load. */
export async function openRequest(id: string, pinned = false) {
  const r = await row(id);
  await fireEvent.click(r);
  if (pinned) await fireEvent.dblClick(r);
  await waitFor(() => expect(tabIds()).toContain(id));
}

/** Sends the active tab with the shortcut and returns its tab id. */
export async function sendActive(): Promise<string> {
  press('Enter', { mod: true });
  await waitFor(() => expect(callCount('request_send')).toBeGreaterThan(0));
  return arg(lastCall('request_send'), 'tab_id');
}

/** Opens `id`, sends it and completes with `view`. */
export async function showResponse(id: string, view: Json): Promise<string> {
  await openRequest(id, true);
  const tab = await sendActive();
  emitEvent(`response://${tab}`, 'Started');
  emitEvent(`response://${tab}`, { Completed: view });
  await screen.findByTestId('status-badge', {}, { timeout: 3000 });
  return tab;
}

export async function toast(code: string): Promise<HTMLElement> {
  return waitFor(() => {
    const t = byTestId('toast').find((el) => el.dataset.code === code);
    if (!t) throw new Error(`toast ${code} not shown`);
    return t;
  });
}

// ---------------------------------------------------------------- Fluent

const sources = import.meta.glob('../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const bundles = new Map<string, FluentBundle>();

function bundle(lang: string): FluentBundle {
  let b = bundles.get(lang);
  if (!b) {
    b = new FluentBundle(lang, { useIsolating: false });
    for (const [path, text] of Object.entries(sources)) {
      if (path.includes(`/locales/${lang}/`)) b.addResource(new FluentResource(text));
    }
    bundles.set(lang, b);
  }
  return b;
}

/** The translated message as the app should render it (`lang` → `en` → id). */
export function tr(lang: string, id: string, args: Record<string, string | number> = {}): string {
  for (const l of [lang, 'en']) {
    const msg = bundle(l).getMessage(id);
    if (msg?.value) return bundle(l).formatPattern(msg.value, args);
  }
  return id;
}

/** Variable names used by a message (`{ $name }`), across both languages. */
export function placeables(id: string): string[] {
  const names = new Set<string>();
  for (const [path, text] of Object.entries(sources)) {
    if (!/\/locales\/(en|vi)\//.test(path)) continue;
    const line = text.split('\n').find((l) => l.split('=')[0].trim() === id);
    for (const m of line?.matchAll(/\{\s*\$([A-Za-z0-9_-]+)/g) ?? []) names.add(m[1]);
  }
  return [...names];
}

export function localeSources(): Record<string, string> {
  return sources;
}
