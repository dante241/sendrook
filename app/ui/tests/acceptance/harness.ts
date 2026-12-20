// Shared harness for the UI acceptance suite: a mocked IPC world (via
// `src/test/ipc-mock.ts`), JSON fixtures shaped like the generated bindings,
// browser stubs jsdom lacks, Fluent lookups straight from `locales/`, a recording
// context-menu backend, and DOM helpers driven only by `data-testid`.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { FluentBundle, FluentResource } from '@fluent/bundle';
import { mockWindows } from '@tauri-apps/api/mocks';
import { expect, vi } from 'vitest';
import { calls, emitEvent, listenerTargets, mockCommands, setWindowLabel } from '../../src/test/ipc-mock';
import { setMenuBackend, type MenuEntry } from '../../src/lib/native-menu';
import { tabs as tabStore } from '../../src/lib/stores/tabs';
import { settings as settingsStore } from '../../src/lib/stores/settings';
import { resetMcpServerStore } from '../../src/lib/stores/mcp-server';
import { samplePreview } from '../../src/test/app-backend';
import App from '../../src/App.svelte';
import type { RequestTab } from '../../src/lib/components/editor/request-tabs';

export { calls, emitEvent, listenerTargets };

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
    show_welcome: false,
    recent_workspaces: ['/w'],
    history: { max_days: 30, max_entries: 5000, max_body_bytes: 1048576, per_request: 10 },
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
    data_dir_warnings: [],
    history_error: null,
    platform: 'linux',
    appearance: null,
    ...patch,
  };
}

/** `theme_list` with only the built-in Sendrook Default installed and in use. */
export function themeCatalog(): Json {
  const info = { id: 'builtin:sendrook-default', name: 'Sendrook Default', author: null, source: { type: 'builtin' }, light: true, dark: true, swatch: { side: '#e6e6ea', main: '#ffffff' } };
  return { themes: [info], active: { info, def: { schema: 'sendrook.theme/1', name: info.name, light: { colors: {} }, dark: { colors: {} } }, forced: null }, warnings: [] };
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
      headers: [{ name: 'Host', value: 'api.x', origin: { kind: 'auto', id: null, name: null } }],
      body_size: 0,
    },
    encoding: null,
    body: { len: body.length, mime: 'application/json', is_text: true, wire_len: null },
    warnings: [],
    snapshot_id: '01HXACCEPTS0000000000000S1',
    previous_snapshot_id: null,
    source: { type: 'live' },
  };
  const { bodyText: _ignored, ...rest } = patch;
  return { ...view, ...rest };
}

/** M3 `Variable`; `patch` sets `enabled`, `prompt`, `description`. */
export function variable(key: string, value: string, patch: Json = {}): Json {
  return { key, value, enabled: true, prompt: false, ...patch };
}

export function environment(id: string, name: string, variables: Json[] = []): Json {
  return { id, name, variables };
}

/** M3 `EnvironmentSnapshot` (no environments, no globals, none active, revision 0 unless patched). */
export function envSnapshot(patch: Json = {}): Json {
  return { environments: [], globals: [], active: null, revision: 0, ...patch };
}

/** M3 `VariableContext` the engine would derive from `snap` (globals, then the active environment). */
export function derivedVarsContext(requestId: string, snap: Json, requests: Record<string, Json>): Json {
  const info = (layer: string) => (v: Json) => ({ name: v.key, layer, value: v.prompt ? null : v.value, prompt: Boolean(v.prompt) });
  const active = (snap.environments as Json[]).find((e) => e.id === snap.active);
  const live = (vars: Json[]) => vars.filter((v) => v.enabled !== false);
  return {
    request_id: requestId,
    revision: snap.revision,
    variables: [...live(snap.globals).map(info('global')), ...live(active?.variables ?? []).map(info('environment'))],
    requests: Object.values(requests).map((r) => r.name),
    issues: [],
  };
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
  /** Settings revision served with the settings snapshot. */
  revision: number;
  /** Tauri label and stable `window_key` of the window under test. */
  label: string;
  windowKey: string;
  /** `window_bootstrap().workspace`: set for windows opened onto a workspace. */
  bootWorkspace: string | null;
  /** Tabs a window opened onto a request starts with (`window_open`): `window_bootstrap` serves them while
   *  the window has no saved tabs; `workspace_local_get` never does. */
  initialTabs: Json[];
  /** `ExampleSummary[]` per request id. */
  examples: Record<string, Json[]>;
  /** Typed descriptions of folders and collections by id. */
  descriptions: Record<string, string>;
  /** Console entries (`ConsoleEntry`), newest first; summaries are derived from them. */
  consoleEntries: Json[];
  consoleRevision: number;
  evicted: number;
  /** Text of every filter document and rows of every diff document. */
  filterText: string;
  diffRows: Json[];
  /** M3: environments, globals, active environment and the shared vars revision (`env_list`). */
  envSnapshot: Json;
  /** M3: `VariableContext` per request id; other ids get `derivedVarsContext`. */
  varsContexts: Record<string, Json>;
  /** M3: `InheritedHeader[]` per request id. */
  inheritedHeaders: Record<string, Json[]>;
  /** M3: stored `{variables, headers}` of collections and folders by id. */
  itemConfigs: Record<string, Json>;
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
    case 'Kind':
      next.kind = value;
      break;
    case 'Description':
      next.description = value;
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
    revision: 0,
    label: 'main',
    windowKey: 'main',
    bootWorkspace: null,
    initialTabs: [],
    examples: {},
    descriptions: {},
    consoleEntries: [],
    consoleRevision: 0,
    evicted: 0,
    filterText: '[\n  1,\n  2\n]',
    diffRows: [],
    envSnapshot: envSnapshot(),
    varsContexts: {},
    inheritedHeaders: {},
    itemConfigs: {},
    handlers: {},
  };
}

function handlers(w: World): Record<string, (args: Json) => unknown> {
  // Undo of each delete, indexed by its undo id.
  const deleted: Array<() => unknown> = [];
  const drafts: Record<string, Json> = {};
  const draft = (id: string) => ({
    request: drafts[id] ?? w.requests[id],
    dirty: Boolean(drafts[id]) || w.dirty.includes(id),
    conflict: null,
  });
  const tree = () => treeOf(w.requests, w.readOnly);
  /** Whether the engine holds a workspace for this window (like the real `workspace_tree`, which fails without). */
  let opened = w.bootWorkspace != null || (w.settings.recent_workspaces ?? []).length > 0;
  const lines = () => w.responseBody.split('\n');
  const snapshot = () => ({ settings: w.settings, revision: w.revision });
  const local = () => windowLocal(w.local);
  const summary = (id: string) => Object.values(w.examples).flat().find((e) => e.id === id);
  const entry = (id: string) => {
    const e = w.consoleEntries.find((c) => c.id === id);
    if (!e) throw errorInfo('engine.console_missing', { id });
    return e;
  };
  const varsCas = (a: Json) => {
    if (arg(a, 'expected_revision') !== w.envSnapshot.revision) throw errorInfo('vars.stale_revision');
  };
  const varsWrite = (patch: Json) => {
    w.envSnapshot = { ...w.envSnapshot, ...patch, revision: w.envSnapshot.revision + 1 };
    return w.envSnapshot;
  };
  const itemConfig = (id: string) => ({
    id,
    variables: w.itemConfigs[id]?.variables ?? [],
    headers: w.itemConfigs[id]?.headers ?? [],
    revision: w.envSnapshot.revision,
  });
  const all: Record<string, (args: Json) => unknown> = {
    app_info: () => w.info,
    app_data_dir_notice: () => null,
    app_reveal_data_dir: () => null,
    settings_get: () => snapshot(),
    settings_set: (a) => {
      const expected = arg(a, 'expected_revision');
      if (expected !== undefined && expected !== w.revision) throw errorInfo('settings.stale_revision');
      w.settings = a.settings;
      w.revision += 1;
      const next = snapshot();
      queueMicrotask(() => void emitEvent('settings://changed', next));
      return next;
    },
    workspace_open: () => {
      opened = true;
      return { tree: tree(), warnings: [] };
    },
    // The workspace is the folder `<name>` created inside `parent`.
    workspace_create: (a) => {
      opened = true;
      return { tree: { ...tree(), root: `${a.parent}/${a.name}` }, warnings: [] };
    },
    git_available: () => true,
    workspace_tree: () => {
      if (!opened) throw errorInfo('engine.no_workspace');
      return tree();
    },
    workspace_recent: () => w.settings.recent_workspaces ?? [],
    workspaces_list: () =>
      (w.settings.recent_workspaces ?? []).map((path: string) => ({ path, name: path.split('/').at(-1) ?? path, missing: false, open: false })),
    workspace_local_get: () => ({ ...local(), focused_pane: local().focused_pane ?? 'primary' }),
    workspace_local_set: (a) => {
      w.local = a.state;
      return null;
    },
    workspace_dirty: () => [...new Set([...w.dirty, ...Object.keys(drafts)])],
    template_list: () => ({ workspace: null, items: [], warnings: [] }),
    theme_list: () => themeCatalog(),
    plugin_list: () => ({ plugins: [], auth_types: [], functions: [], limits: { timeout_ms: 5000, memory_bytes: 67108864 }, warnings: [] }),
    // No assistant key; a test that prepares or sends overrides these.
    ai_key_state: () => false,
    ai_prepare: () => {
      throw errorInfo('engine.internal');
    },
    ai_send: () => {
      throw errorInfo('engine.internal');
    },
    ai_continue: () => samplePreview(),
    ai_conversation_end: () => true,
    // The MCP server off with no calls; a test of the server overrides these.
    mcp_server_status: () => ({ state: 'off', port: 7731, addr: null, client: null, error: null }),
    mcp_server_activity: () => [],
    mcp_server_answer: () => null,
    mcp_server_token: () => 'tok_fixture',
    mcp_server_token_reset: () => 'tok_fixture_reset',
    workspace_relative_path: (a) => String(a.path).replace(/^\/w\//, ''),
    workspace_file_size: () => 1229,
    item_create: () => [ID.list, tree()],
    item_rename: () => tree(),
    item_delete: () => ({ undo: 7, tree: tree(), warnings: [] }),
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
    request_export_snippet: (a) => ({ text: `curl '${w.requests[a.id]?.url ?? ''}'`, warnings: [] }),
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
    window_bootstrap: () => {
      const { focused_pane: _pane, ...saved } = local();
      const tabs = saved.tabs.length
        ? saved
        : { ...saved, tabs: w.initialTabs, active_tab: w.initialTabs[0]?.tab_id ?? null };
      return {
        label: w.label,
        window_key: w.windowKey,
        workspace: w.bootWorkspace,
        // As the backend: only the main window without a workspace, and only with Welcome off.
        startup_workspace:
          w.label === 'main' && w.bootWorkspace == null && w.settings.show_welcome === false
            ? (w.settings.recent_workspaces?.[0] ?? null)
            : null,
        ...tabs,
        settings: all.settings_get({}),
      };
    },
    window_open: () => ({ label: WINDOW_LABEL, transfer_id: null }),
    window_detach: () => ({ label: WINDOW_LABEL, transfer_id: TRANSFER_ID }),
    window_ready: () => null,
    window_close: () => null,
    response_filter: (a) => ({ id: arg(a, 'job'), total_lines: w.filterText.split('\n').length, bytes: w.filterText.length }),
    response_filter_text: (a) => {
      const text = w.filterText.split('\n');
      const start = Number(a.start ?? 0);
      return { start, lines: text.slice(start, start + Number(a.count ?? 1000)), total_lines: text.length };
    },
    response_diff: (a) => ({ id: arg(a, 'job'), total_lines: w.diffRows.length, bytes: 0 }),
    response_diff_page: (a) => {
      const start = Number(a.start ?? 0);
      return { start, rows: w.diffRows.slice(start, start + Number(a.count ?? 1000)), total_rows: w.diffRows.length };
    },
    response_document_close: () => null,
    response_transform_cancel: () => true,
    example_save: (a) => {
      const requestId = arg(a, 'request_id');
      const saved = exampleSummary(`01HXACCEPTE00000000000${String(Object.values(w.examples).flat().length + 1).padStart(4, '0')}`, requestId, a.name);
      w.examples[requestId] = [...(w.examples[requestId] ?? []), saved];
      return { summary: saved, stripped_headers: [] };
    },
    example_list: (a) => [...(w.examples[arg(a, 'request_id')] ?? [])].sort((x, y) => x.name.localeCompare(y.name)),
    example_rename: (a) => {
      const s = summary(a.id);
      if (!s) throw errorInfo('example.not_found', { id: a.id });
      s.name = a.name;
      return s;
    },
    example_delete: (a) => {
      for (const [k, list] of Object.entries(w.examples)) {
        const gone = list.find((e) => e.id === a.id);
        if (gone)
          deleted.push(() => {
            w.examples[k] = [...w.examples[k], gone];
            return gone;
          });
        w.examples[k] = list.filter((e) => e.id !== a.id);
      }
      return { undo: deleted.length - 1, warnings: [] };
    },
    example_restore: (a) => deleted[a.undo]?.() ?? null,
    example_open: (a) => {
      const s = summary(a.id);
      if (!s) throw errorInfo('example.not_found', { id: a.id });
      return responseView({ status: s.status, source: { type: 'example', example_id: s.id }, sent: null, timing: null });
    },
    item_description: (a) => ({ id: a.id, description: w.descriptions[a.id] ?? w.requests[a.id]?.description ?? '' }),
    item_set_description: (a) => {
      w.descriptions[a.id] = a.value;
      return { id: a.id, description: a.value };
    },
    collection_docs: (a) => ({ collection_id: a.id, entries: docsEntries(w, a.id), next: null }),
    console_list: (a) => {
      const f = a.filter ?? {};
      const q = String(f.query ?? '').toLowerCase();
      const entries = w.consoleEntries
        .map(consoleSummary)
        .filter((s) => !q || [s.request_name, s.method, s.url, s.error_code ?? ''].some((v) => v.toLowerCase().includes(q)))
        .filter((s) => !f.outcome || s.outcome === f.outcome)
        .filter((s) => !f.level || (f.level === 'error' ? s.outcome === 'failed' : f.level === 'warn' ? s.warning_count > 0 : true));
      return { revision: w.consoleRevision, entries, retained_bytes: 0, evicted_count: w.evicted };
    },
    console_get: (a) => entry(a.id),
    console_clear: () => {
      w.consoleEntries = [];
      w.consoleRevision += 1;
      return w.consoleRevision;
    },
    console_copy: (a) => JSON.stringify((a.ids as string[]).map(entry)),
    app_open_link: () => null,
    // M3 variable commands: every write is compare-and-swap on the shared vars revision.
    env_list: () => w.envSnapshot,
    env_select: (a) => {
      w.envSnapshot = { ...w.envSnapshot, active: a.id ?? null };
      return w.envSnapshot;
    },
    env_create: (a) => {
      varsCas(a);
      const id = `01HXACCEPTV00000000000${String(w.envSnapshot.environments.length + 1).padStart(4, '0')}`;
      return varsWrite({ environments: [...w.envSnapshot.environments, environment(id, a.name)] });
    },
    env_save: (a) => {
      varsCas(a);
      const next = a.environment;
      return varsWrite({ environments: w.envSnapshot.environments.map((e: Json) => (e.id === next.id ? next : e)) });
    },
    env_delete: (a) => {
      varsCas(a);
      const before = w.envSnapshot;
      deleted.push(() => varsWrite({ environments: before.environments, active: before.active }));
      const snapshot = varsWrite({
        environments: before.environments.filter((e: Json) => e.id !== a.id),
        active: before.active === a.id ? null : before.active,
      });
      return { snapshot, undo: deleted.length - 1, warnings: [] };
    },
    env_restore: (a) => deleted[a.undo]?.() ?? w.envSnapshot,
    globals_set: (a) => {
      varsCas(a);
      return varsWrite({ globals: a.variables });
    },
    item_config_get: (a) => itemConfig(a.id),
    item_config_set: (a) => {
      varsCas(a);
      w.itemConfigs[a.id] = { variables: a.variables, headers: a.headers };
      varsWrite({});
      return itemConfig(a.id);
    },
    vars_context: (a) => {
      const id = arg(a, 'request_id');
      return w.varsContexts[id] ?? derivedVarsContext(id, w.envSnapshot, w.requests);
    },
    request_inherited_headers: (a) => w.inheritedHeaders[a.id] ?? [],
    ...w.handlers,
  };
  // Overrides written against the M1 contract may still answer with bare settings.
  for (const cmd of ['settings_get', 'settings_set']) {
    const raw = all[cmd];
    all[cmd] = (a) => {
      const v = raw(a) as Json;
      return v && typeof v === 'object' && 'revision' in v && 'settings' in v ? v : snapshot();
    };
  }
  return all;
}

/** Label `window_open`/`window_detach` answer with, and the transfer id of a detach. */
export const WINDOW_LABEL = 'workspace-01HXACCEPTW0000000000000W1';
export const TRANSFER_ID = '01HXACCEPTT0000000000000T1';

/**
 * The window's local state as `workspace_local_get` serves it; an M1-shaped `{open_tabs, active_tab}`
 * is migrated the way the engine does (tab id = request id).
 */
export function windowLocal(local: Json): Json {
  if (local && Array.isArray(local.tabs)) {
    return { active_tab: null, secondary_tab: null, focused_pane: 'primary', ...local };
  }
  const open = (local?.open_tabs ?? []) as Json[];
  return {
    tabs: open.map((t) => ({ tab_id: t.id, request_id: t.id, pinned: Boolean(t.pinned) })),
    active_tab: local?.active_tab ?? null,
    secondary_tab: null,
    focused_pane: 'primary',
  };
}

export function exampleSummary(id: string, requestId: string, name: string, status = 200): Json {
  return { id, request_id: requestId, name, status, body: { len: 22, mime: 'application/json', is_text: true, wire_len: null } };
}

export function diffRow(kind: 'equal' | 'insert' | 'delete', oldLine: number | null, newLine: number | null, text: string): Json {
  return { kind, old_line: oldLine, new_line: newLine, text, newline: true };
}

/** A finished console entry; `patch` overrides any field. */
export function consoleEntry(id: string, patch: Json = {}): Json {
  return {
    id,
    workspace_id: null,
    workspace_name: 'Demo WS',
    request_id: ID.list,
    request_name: 'List users',
    tab_id: null,
    started_unix_ms: 1_700_000_000_000,
    elapsed_us: 1_234_000,
    method: 'GET',
    url: 'https://api.x/users',
    outcome: 'completed',
    sent: {
      method: 'GET',
      url: 'https://api.x/users',
      version: 'HTTP/1.1',
      headers: [{ name: 'Authorization', value: '***', origin: { kind: 'request', id: null, name: null } }],
      body_size: 0,
    },
    response: {
      status: 200,
      reason: 'OK',
      headers: [['Content-Type', 'application/json']],
      size: { headers: 100, wire: 22, body: 22 },
      timing: timing(),
      body: { text: '{"id": 1, "name": "a"}', original_bytes: 22, truncated: false, omitted: false, redacted: false },
    },
    error: null,
    warnings: [],
    script_logs: [],
    redacted: true,
    truncated: false,
    ...patch,
  };
}

export function consoleSummary(e: Json): Json {
  return {
    id: e.id,
    request_id: e.request_id,
    workspace_name: e.workspace_name,
    request_name: e.request_name,
    started_unix_ms: e.started_unix_ms,
    method: e.method,
    url: e.url,
    outcome: e.outcome,
    status: e.response?.status ?? null,
    elapsed_us: e.elapsed_us,
    error_code: e.error?.code ?? null,
    warning_count: e.warnings.length,
    truncated: e.truncated,
    script_logs: e.script_logs,
  };
}

/** `collection_docs` entries of collection `id` in tree order (collection first, then depth-first). */
function docsEntries(w: World, id: string): Json[] {
  const col = treeOf(w.requests).nodes.find((n: Json) => n.id === id);
  if (!col) throw errorInfo('engine.not_found', { id });
  const out: Json[] = [];
  const walk = (n: Json, parent: string | null) => {
    const r = w.requests[n.id];
    out.push({
      id: n.id,
      parent,
      kind: n.kind,
      name: n.name,
      description: w.descriptions[n.id] ?? r?.description ?? '',
      method: n.kind === 'Request' ? n.method : null,
      url: n.kind === 'Request' ? n.url : null,
      // `DocsExample`: the summary plus its status line, body start, file and save time.
      examples: n.kind === 'Request' ? (w.examples[n.id] ?? []).map(docsExample) : [],
    });
    for (const c of n.children) walk(c, n.id);
  };
  walk(col, null);
  return out;
}

function docsExample(e: Json): Json {
  return { id: e.id, request_id: e.request_id, name: e.name, status: e.status, reason: '', preview: '', file: `${e.name}.example.yaml`, saved_unix_ms: null };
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

/** Presses `from`, moves the pointer onto `to` (at `at`, client coordinates) and releases there. In-page
 *  drags follow the pointer; jsdom has no `elementFromPoint`, so the move's target is the element under it. */
export async function pointerDrag(from: Element, to: Element, at: { clientX?: number; clientY?: number } = {}) {
  const end = { pointerId: 1, clientX: at.clientX ?? 10, clientY: at.clientY ?? 0 };
  await fireEvent.pointerDown(from, { pointerId: 1, button: 0, clientX: end.clientX + 100, clientY: end.clientY });
  await fireEvent.pointerMove(to, { ...end, buttons: 1 });
  await fireEvent.pointerUp(to, { ...end, button: 0 });
}

// ---------------------------------------------------------------- boot

/** Mocks every command for `patch`ed world and renders the whole app. */
export async function boot(patch: Partial<World> = {}, opts: { darkScheme?: boolean; app?: Json } = {}) {
  cleanup();
  resetRoot();
  installBrowserStubs(opts);
  const w = { ...defaultWorld(), ...patch };
  mockCommands(handlers(w) as never);
  mockWindows(w.label);
  setWindowLabel(w.label);
  recordInvokes();
  recordMenus();
  // Tabs and settings stores are module state: start each boot with no tabs and no loaded settings so
  // a previous test's state cannot leak in.
  tabStore.restore([], null);
  settingsStore.reset();
  resetMcpServerStore();
  const result = render(opts.app ?? App);
  await waitFor(() => expect(callCount('app_info')).toBeGreaterThan(0));
  return { world: w, ...result };
}

/** Every app command invoked since the last boot, oldest first (event-plugin traffic excluded). */
export const ipcLog: string[] = [];

function recordInvokes() {
  ipcLog.length = 0;
  const internals = (window as Json).__TAURI_INTERNALS__;
  const invoke = internals.invoke;
  internals.invoke = (cmd: string, ...rest: unknown[]) => {
    if (!cmd.startsWith('plugin:')) ipcLog.push(cmd);
    return invoke(cmd, ...rest);
  };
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

/**
 * An entry with an id. Tests run actions by id; a submenu (`items`) has no `action` at runtime, so
 * callers reaching into one check `items` first.
 */
export type MenuItem = Extract<MenuEntry, { action: unknown }> & { items?: MenuEntry[] };

export function menuItems(menu: RecordedMenu): MenuItem[] {
  return menu.items.filter((i) => 'id' in i) as MenuItem[];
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
  return tabs().map(tabRequestId);
}

/** Request shown by tab element `el` (tab ids and request ids differ since M2). */
export function tabRequestId(el: HTMLElement): string {
  return el.dataset.requestId ?? el.dataset.id ?? '';
}

/** UI-generated tab id of the (first) tab showing `requestId`. */
export function tabIdOf(requestId: string): string {
  const el = tabs().find((t) => tabRequestId(t) === requestId);
  if (!el) throw new Error(`no tab shows ${requestId}`);
  return el.dataset.id ?? '';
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

/** The error card showing `code`. */
export async function toast(code: string): Promise<HTMLElement> {
  return waitFor(() => {
    const t = byTestId('error-card').find((el) => el.dataset.code === code);
    if (!t) throw new Error(`error card ${code} not shown`);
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
