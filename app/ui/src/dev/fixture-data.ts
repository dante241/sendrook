// Sample data every fixture screen shares (the `storefront-api` workspace, its environments, one
// sent response, cookies, console entries, an import preview and an engine error) and the IPC
// double that serves it. A screen changes what it needs through `ctx.mockIpc` and `ctx.data`.

import { emit } from '@tauri-apps/api/event';
import type {
  ConsoleEntry_Serialize,
  CookieSnapshot_Serialize,
  EnvironmentSnapshot_Serialize,
  ErrorInfo,
  ImportPreview_Serialize,
  Request_Serialize,
  ResponseView_Serialize,
  TreeNode_Serialize,
  UserSettings_Serialize,
  WorkspaceTree_Serialize,
} from '../lib/bindings';

export type FixtureTheme = 'light' | 'dark';
export type FixtureLang = 'en' | 'vi';

/** Command name (or `plugin:…` route) → handler; a thrown value becomes the command's error. */
export type FixtureHandlers = Record<string, (args: any) => unknown>;

export interface FixtureData {
  /** Folder of the sample workspace. */
  root: string;
  ids: typeof ID;
  requests: Record<string, Request_Serialize>;
  tree: WorkspaceTree_Serialize;
  /** Open tabs (tab id = request id), in order, and the active one. */
  tabs: { id: string; pinned: boolean }[];
  activeTab: string;
  /** Recent workspace folders, most recent first. */
  recent: string[];
  settings: UserSettings_Serialize;
  environments: EnvironmentSnapshot_Serialize;
  /** The response `request_send` answers with, and its body text. */
  response: ResponseView_Serialize;
  responseBody: string;
  cookies: CookieSnapshot_Serialize;
  /** Console entries, newest first. */
  console: ConsoleEntry_Serialize[];
  /** What importing the `Shop API` collection would create. */
  importPreview: { name: string; preview: ImportPreview_Serialize };
  /** An engine error to show (`workspace.path_outside`). */
  error: ErrorInfo;
}

const ROOT_DIR = '/Users/demo/Projects/storefront-api';
const BASE = 'https://api.storefront.dev/v2';

export const ID = {
  auth: '01J0FIXTUREC00000000000AUT',
  users: '01J0FIXTUREC00000000000USR',
  orders: '01J0FIXTUREC00000000000ORD',
  admin: '01J0FIXTUREF00000000000ADM',
  login: '01J0FIXTURER00000000000LGN',
  refresh: '01J0FIXTURER00000000000RFS',
  list: '01J0FIXTURER00000000000LST',
  create: '01J0FIXTURER00000000000CRT',
  user: '01J0FIXTURER00000000000GET',
  update: '01J0FIXTURER00000000000UPD',
  remove: '01J0FIXTURER00000000000DEL',
  orderList: '01J0FIXTURER00000000000OLS',
  refund: '01J0FIXTURER00000000000RFD',
  stats: '01J0FIXTURER00000000000STA',
  health: '01J0FIXTURER00000000000HLT',
  dev: '01J0FIXTUREV00000000000DEV',
  prod: '01J0FIXTUREV00000000000PRD',
  snapshot: '01J0FIXTURES00000000000SN1',
} as const;

const kv = (key: string, value: string, enabled = true) => ({ key, value, enabled });

function request(id: string, name: string, method: string, url: string, patch: Partial<Request_Serialize> = {}): Request_Serialize {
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
  } as Request_Serialize;
}

const CREATE_BODY = JSON.stringify(
  { name: 'Nguyễn Thị Lan', email: 'lan.nguyen@example.com', role: 'editor', active: true, quota: 250 },
  null,
  2,
);

function requests(): Record<string, Request_Serialize> {
  const json = (text: string) => ({ body: { type: 'raw', lang: 'json', text } }) as Partial<Request_Serialize>;
  return {
    [ID.login]: request(ID.login, 'Login', 'POST', '{{baseUrl}}/auth/login', json('{\n  "email": "lan.nguyen@example.com",\n  "password": "{{password}}"\n}')),
    [ID.refresh]: request(ID.refresh, 'Refresh token', 'POST', '{{baseUrl}}/auth/refresh'),
    [ID.list]: request(ID.list, 'List users', 'GET', '{{baseUrl}}/users', {
      params: [kv('page', '1'), kv('per_page', '25'), kv('sort', '-created_at'), kv('role', 'editor', false)],
      headers: [kv('Accept', 'application/json'), kv('Authorization', 'Bearer {{token}}')],
    }),
    [ID.create]: request(ID.create, 'Create user', 'POST', '{{baseUrl}}/users', {
      headers: [kv('Content-Type', 'application/json'), kv('X-Request-Id', '7f3c2a10-5d1e-4c2b-9a77-0c1d2e3f4a5b')],
      ...json(CREATE_BODY),
    }),
    [ID.user]: request(ID.user, 'Get user', 'GET', '{{baseUrl}}/users/{id}', { path_params: [kv('id', 'usr_8f2k1')] }),
    [ID.update]: request(ID.update, 'Update user', 'PATCH', '{{baseUrl}}/users/{id}', { path_params: [kv('id', 'usr_8f2k1')] }),
    [ID.remove]: request(ID.remove, 'Delete user', 'DELETE', '{{baseUrl}}/users/{id}', { path_params: [kv('id', 'usr_8f2k1')] }),
    [ID.orderList]: request(ID.orderList, 'List orders', 'GET', '{{baseUrl}}/orders', { params: [kv('status', 'paid')] }),
    [ID.refund]: request(ID.refund, 'Refund order', 'PUT', '{{baseUrl}}/orders/{id}/refund', { path_params: [kv('id', 'ord_20931')] }),
    [ID.stats]: request(ID.stats, 'Daily stats', 'GET', '{{baseUrl}}/admin/stats'),
    [ID.health]: request(ID.health, 'Health check', 'HEAD', '{{baseUrl}}/healthz'),
  };
}

function tree(all: Record<string, Request_Serialize>): WorkspaceTree_Serialize {
  const leaf = (id: string): TreeNode_Serialize => ({ id, kind: 'Request', name: all[id].name, method: all[id].method, url: all[id].url, children: [] });
  const group = (id: string, kind: 'Collection' | 'Folder', name: string, children: TreeNode_Serialize[]): TreeNode_Serialize => ({
    id,
    kind,
    name,
    method: null,
    url: null,
    children,
  });
  return {
    root: ROOT_DIR,
    name: 'storefront-api',
    read_only: false,
    nodes: [
      group(ID.auth, 'Collection', 'Auth', [leaf(ID.login), leaf(ID.refresh)]),
      group(ID.users, 'Collection', 'Users', [leaf(ID.list), leaf(ID.create), leaf(ID.user), leaf(ID.update), leaf(ID.remove)]),
      group(ID.orders, 'Collection', 'Orders', [leaf(ID.orderList), leaf(ID.refund), group(ID.admin, 'Folder', 'Admin', [leaf(ID.stats), leaf(ID.health)])]),
    ],
  } as WorkspaceTree_Serialize;
}

/** 200 JSON body of exactly `RESPONSE_BYTES` UTF-8 bytes. */
const RESPONSE_BYTES = 1234;

function responseBody(): string {
  const users = [
    { id: 'usr_8f2k1', name: 'Nguyễn Thị Lan', email: 'lan.nguyen@example.com', role: 'editor', active: true },
    { id: 'usr_3k9d2', name: 'Trần Minh Khoa', email: 'khoa.tran@example.com', role: 'admin', active: true },
    { id: 'usr_7q1x5', name: 'Lê Hoàng Anh', email: 'anh.le@example.com', role: 'viewer', active: false },
    { id: 'usr_2m8p4', name: 'Phạm Thu Hà', email: 'ha.pham@example.com', role: 'editor', active: true },
  ];
  const text = (cursor: string) => JSON.stringify({ page: 1, per_page: 25, total: 4, users, next_cursor: cursor }, null, 2);
  const size = (s: string) => new TextEncoder().encode(s).length;
  const missing = RESPONSE_BYTES - size(text(''));
  if (missing < 0) throw new Error('sample response body is larger than its fixed size');
  return text('c'.repeat(missing));
}

function response(body: string): ResponseView_Serialize {
  const len = new TextEncoder().encode(body).length;
  return {
    status: 200,
    reason: 'OK',
    version: 'HTTP/2',
    url: `${BASE}/users?page=1&per_page=25&sort=-created_at`,
    headers: [
      ['content-type', 'application/json; charset=utf-8'],
      ['content-length', String(len)],
      ['x-request-id', '7f3c2a10-5d1e-4c2b-9a77-0c1d2e3f4a5b'],
      ['x-ratelimit-remaining', '4987'],
      ['set-cookie', 'session=s%3A9f1c0e7b; Path=/; HttpOnly; Secure; SameSite=Lax'],
      ['cache-control', 'no-store'],
    ],
    cookies: [
      { name: 'session', value: 's%3A9f1c0e7b', domain: 'api.storefront.dev', path: '/', expires: null, max_age: 3600, secure: true, http_only: true, same_site: 'Lax' },
    ],
    size: { headers: 412, wire: len, body: len },
    // Microseconds; 123 ms in total.
    timing: { dns: 4_000, connect: 18_000, tls: 31_000, ttfb: 96_000, download: 2_000, total: 123_000 },
    redirects: [],
    tls: { version: 'TLSv1.3', cipher: 'TLS_AES_128_GCM_SHA256', alpn: 'h2', peer_certs: [] },
    sent: {
      method: 'GET',
      url: `${BASE}/users?page=1&per_page=25&sort=-created_at`,
      version: 'HTTP/2',
      headers: [
        ['Host', 'api.storefront.dev'],
        ['User-Agent', 'sendrook/0.1.0'],
        ['Accept', 'application/json'],
        ['Authorization', 'Bearer eyJhbGciOiJIUzI1NiJ9.demo'],
      ].map(([name, value]) => ({ name, value, origin: { kind: 'auto' as const, id: null, name: null } })),
      body_size: 0,
    },
    encoding: null,
    body: { len, mime: 'application/json', is_text: true, wire_len: null },
    warnings: [],
    snapshot_id: ID.snapshot,
    previous_snapshot_id: null,
    source: { type: 'live' },
  } as ResponseView_Serialize;
}

function consoleEntries(res: ResponseView_Serialize): ConsoleEntry_Serialize[] {
  const base = {
    workspace_id: null,
    workspace_name: 'storefront-api',
    tab_id: null,
    warnings: [],
    script_logs: [],
    redacted: true,
    truncated: false,
  };
  const sent = (method: string, url: string) => ({ method, url, version: 'HTTP/2', headers: res.sent?.headers ?? [], body_size: 0 });
  return [
    {
      ...base,
      id: '01J0FIXTUREL00000000000003',
      request_id: ID.list,
      request_name: 'List users',
      started_unix_ms: 1_765_270_937_000,
      elapsed_us: 123_000,
      method: 'GET',
      url: res.url,
      outcome: 'completed',
      sent: sent('GET', res.url),
      response: {
        status: 200,
        reason: 'OK',
        headers: res.headers,
        size: res.size,
        timing: res.timing,
        body: { text: '{"page": 1, "per_page": 25, "total": 4}', original_bytes: RESPONSE_BYTES, truncated: true, omitted: false, redacted: false },
      },
      error: null,
      script_logs: [{ level: 'info', text: 'users: 4', elapsed_us: 1_200 }],
    },
    {
      ...base,
      id: '01J0FIXTUREL00000000000002',
      request_id: ID.create,
      request_name: 'Create user',
      started_unix_ms: 1_765_270_912_000,
      elapsed_us: 30_000_000,
      method: 'POST',
      url: `${BASE}/users`,
      outcome: 'failed',
      sent: sent('POST', `${BASE}/users`),
      response: null,
      error: { code: 'http.timeout', message: 'timed out after 30000 ms', detail: { ms: '30000' } },
    },
    {
      ...base,
      id: '01J0FIXTUREL00000000000001',
      request_id: ID.login,
      request_name: 'Login',
      started_unix_ms: 1_765_270_880_000,
      elapsed_us: 88_000,
      method: 'POST',
      url: `${BASE}/auth/login`,
      outcome: 'completed',
      sent: sent('POST', `${BASE}/auth/login`),
      response: {
        status: 401,
        reason: 'Unauthorized',
        headers: [['content-type', 'application/json']],
        size: { headers: 180, wire: 38, body: 38 },
        timing: { ...res.timing, total: 88_000 },
        body: { text: '{"error": "invalid_credentials"}', original_bytes: 38, truncated: false, omitted: false, redacted: false },
      },
      error: null,
      warnings: [{ code: 'template.unresolved', args: { name: 'password' }, message: 'unresolved variable password' }],
    },
  ] as ConsoleEntry_Serialize[];
}

/** Fresh sample data for `theme` and `lang`; a screen may change its copy freely. */
export function fixtureData(theme: FixtureTheme, lang: FixtureLang): FixtureData {
  const all = requests();
  const body = responseBody();
  const res = response(body);
  return {
    root: ROOT_DIR,
    ids: ID,
    requests: all,
    tree: tree(all),
    tabs: [
      { id: ID.login, pinned: true },
      { id: ID.list, pinned: false },
      { id: ID.create, pinned: false },
    ],
    activeTab: ID.list,
    recent: [ROOT_DIR, '/Users/demo/Projects/payments-gateway', '/Users/demo/Work/internal-tools', '/Users/demo/Sandbox/graphql-play'],
    settings: {
      language: lang,
      theme: theme === 'dark' ? 'Dark' : 'Light',
      editor_font: null,
      editor_font_size: 13,
      ui_zoom_pct: 100,
      layout: { orientation: 'Vertical', sidebar_visible: true, sidebar_px: 260, split_ratio: 0.5, request_split_ratio: null },
      defaults: {},
      ca_cert_path: null,
      display_limit_bytes: 2_097_152,
      allow_outside_workspace: false,
      recent_workspaces: [ROOT_DIR, '/Users/demo/Projects/payments-gateway', '/Users/demo/Work/internal-tools', '/Users/demo/Sandbox/graphql-play'],
      network: { proxy_mode: 'system', proxy_url: null, no_proxy: '', pac_url: null, ca_cert_paths: [], client_certs: [] },
      onboarding_seen: true,
    } as UserSettings_Serialize,
    environments: {
      environments: [
        { id: ID.dev, name: 'Dev', variables: [{ key: 'baseUrl', value: 'http://localhost:3000/v2', enabled: true }] },
        {
          id: ID.prod,
          name: 'Production',
          color: 'red',
          variables: [
            { key: 'baseUrl', value: BASE, enabled: true },
            { key: 'token', value: '', enabled: true, secret: true },
          ],
        },
      ],
      globals: [{ key: 'password', value: '', enabled: true, prompt: true }],
      active: ID.dev,
      revision: 1,
    } as EnvironmentSnapshot_Serialize,
    response: res,
    responseBody: body,
    cookies: {
      revision: 1,
      cookies: [
        { domain: 'api.storefront.dev', path: '/', name: 'session', value: 's%3A9f1c0e7b', expires: null, secure: true, http_only: true, same_site: 'Lax', host_only: true, persistent: false },
        { domain: 'api.storefront.dev', path: '/', name: 'csrftoken', value: 'k2J9xQ7vLm', expires: '2027-01-09T08:42:17Z', secure: true, http_only: false, same_site: 'Strict', host_only: true, persistent: true },
        { domain: '.storefront.dev', path: '/', name: 'locale', value: 'vi-VN', expires: '2027-12-09T00:00:00Z', secure: false, http_only: false, same_site: null, host_only: false, persistent: true },
      ],
    },
    console: consoleEntries(res),
    importPreview: {
      name: 'Shop API',
      preview: {
        id: '01J0FIXTUREI00000000000IMP',
        format: 'postman_collection',
        collections: 1,
        folders: 3,
        requests: 12,
        environments: 2,
        globals: 1,
        examples: 4,
        secrets: 1,
        warnings: [{ code: 'import.script_kept', args: { location: 'Shop API / Orders / Create order' }, message: 'scripts were kept but are not run' }],
      },
    },
    error: {
      code: 'workspace.path_outside',
      message: 'path is outside the workspace',
      detail: { path: '/Users/demo/Downloads/users.json' },
    },
  };
}

/**
 * IPC double serving `data`: the workspace opens on its tree and tabs, sends answer with its
 * response, and the environment, cookie and console commands read and write its copies.
 */
export function fixtureIpc(data: FixtureData): FixtureHandlers {
  let settings = data.settings;
  let revision = 0;
  let env = data.environments;
  let cookies = data.cookies;
  let consoleRevision = 1;
  const draft = (id: string) => ({ request: data.requests[id], dirty: false, conflict: null });
  const lines = () => data.responseBody.split('\n');
  const bytes = () => new TextEncoder().encode(data.responseBody);
  const explain = {
    effective: { timeout_ms: 30_000, follow_redirects: true, max_redirects: 10, verify_tls: true, proxy: null, client_cert: null, spill_bytes: 10_485_760 },
    sources: {
      timeout_ms: 'Workspace',
      follow_redirects: 'Default',
      max_redirects: 'Default',
      verify_tls: 'Default',
      proxy: 'Default',
      client_cert: 'Default',
      spill_bytes: 'Default',
    },
    levels: [],
  };
  const vars = (expected: unknown, patch: Partial<EnvironmentSnapshot_Serialize>) => {
    if (expected !== undefined && expected !== env.revision) throw { code: 'vars.stale_revision', message: 'stale', detail: {} };
    env = { ...env, ...patch, revision: env.revision + 1 };
    return env;
  };
  const summary = (e: ConsoleEntry_Serialize) => ({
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
  });
  const entry = (id: string) => {
    const e = data.console.find((c) => c.id === id);
    if (!e) throw { code: 'engine.console_missing', message: 'no such entry', detail: { id } };
    return e;
  };
  return {
    app_info: () => ({
      version: '0.1.0',
      system_locale: data.settings.language === 'vi' ? 'vi-VN' : 'en-US',
      settings_path: '/Users/demo/Library/Application Support/Sendrook/settings.json',
      data_dir: '/Users/demo/Library/Application Support/Sendrook',
      startup_ms: 84,
      settings_error: null,
      // A browser has no window material behind a transparent macOS shell, so the solid look is shown.
      platform: 'linux',
      appearance: null,
    }),
    app_reveal_data_dir: () => null,
    app_open_link: () => null,
    settings_get: () => ({ settings, revision }),
    settings_set: (a) => {
      settings = a.settings;
      revision += 1;
      const next = { settings, revision };
      queueMicrotask(() => void emit('settings://changed', next));
      return next;
    },
    window_bootstrap: () => ({
      label: 'main',
      window_key: 'main',
      workspace: null,
      tabs: [],
      active_tab: null,
      secondary_tab: null,
      settings: { settings, revision },
      transfer_id: null,
    }),
    window_open: () => ({ label: 'workspace-fixture', transfer_id: null }),
    window_detach: () => ({ label: 'workspace-fixture', transfer_id: null }),
    window_ready: () => null,
    window_close: () => null,
    'plugin:window|show': () => null,
    workspace_open: () => ({ tree: data.tree, warnings: [] }),
    workspace_create: () => ({ tree: data.tree, warnings: [] }),
    workspace_tree: () => {
      if (settings.recent_workspaces.length === 0) throw { code: 'engine.no_workspace', message: 'no workspace open', detail: {} };
      return data.tree;
    },
    workspace_recent: () => settings.recent_workspaces,
    workspace_local_get: () => ({
      tabs: data.tabs.map((t) => ({ tab_id: t.id, request_id: t.id, pinned: t.pinned })),
      active_tab: data.activeTab,
      secondary_tab: null,
      focused_pane: 'primary',
    }),
    workspace_local_set: () => null,
    workspace_dirty: () => [],
    workspace_relative_path: (a) => String(a.path).replace(`${data.root}/`, ''),
    workspace_file_size: () => 1229,
    item_create: () => [data.activeTab, data.tree],
    item_rename: () => data.tree,
    item_delete: () => ({ undo: 1, tree: data.tree, warnings: [] }),
    item_restore: () => data.tree,
    item_duplicate: () => [data.activeTab, data.tree],
    item_move: () => data.tree,
    item_path: (a) => `${data.root}/collections/${a.id}.req.yaml`,
    item_reveal: () => null,
    item_description: (a) => ({ id: a.id, description: data.requests[a.id]?.description ?? '' }),
    item_set_description: (a) => ({ id: a.id, description: a.value }),
    item_config_get: (a) => ({ id: a.id, variables: [], headers: [], auth: { type: 'inherit' }, revision: env.revision }),
    item_config_set: (a) => ({ id: a.id, variables: a.variables, headers: a.headers, auth: a.auth, revision: env.revision }),
    settings_explain: () => explain,
    settings_set_level: () => explain,
    request_get: (a) => draft(a.id),
    request_edit: (a) => draft(a.id),
    request_save: (a) => draft(a.id),
    request_discard: (a) => draft(a.id),
    request_resolve_conflict: (a) => draft(a.id),
    request_auto_headers: () => [
      { name: 'Host', value: 'api.storefront.dev', disabled: false, overridden: false },
      { name: 'User-Agent', value: 'sendrook/0.1.0', disabled: false, overridden: false },
      { name: 'Accept', value: '*/*', disabled: false, overridden: true },
      { name: 'Accept-Encoding', value: 'gzip, deflate, br', disabled: false, overridden: false },
    ],
    request_inherited_headers: () => [],
    request_inherited_auth: () => ({ auth: { type: 'none' }, owner: null }),
    request_bulk_to_text: () => '',
    request_bulk_from_text: () => [],
    request_format_body: (a) => a.text,
    request_import_curl: (a) => [draft(a.id), []],
    request_export_snippet: (a) => ({ text: `curl '${data.requests[a.id]?.url ?? ''}'`, warnings: [] }),
    request_send: (a) => {
      // The store listens before it sends, so the events go out after this call returns.
      const tab = a.tab_id ?? a.tabId;
      setTimeout(() => {
        void emit(`response://${tab}`, 'Started').then(() => emit(`response://${tab}`, { Completed: data.response }));
      }, 0);
      return null;
    },
    request_cancel: () => true,
    response_text: (a) => {
      const all = lines();
      const from = Number(a.start ?? 0);
      return { start: from, lines: all.slice(from, from + Number(a.count ?? 200)), total_lines: all.length };
    },
    response_bytes: (a) => {
      const offset = Number(a.offset ?? 0);
      const part = bytes().subarray(offset, offset + Number(a.len ?? data.responseBody.length));
      return btoa(String.fromCharCode(...part));
    },
    response_search: () => [],
    response_save: () => bytes().length,
    response_close: () => null,
    response_document_close: () => null,
    response_transform_cancel: () => true,
    example_list: () => [],
    vars_context: (a) => ({
      request_id: a.request_id ?? a.requestId,
      revision: env.revision,
      variables: [...env.globals, ...(env.environments.find((e) => e.id === env.active)?.variables ?? [])].map((v) => ({
        name: v.key,
        layer: env.globals.includes(v) ? 'global' : 'environment',
        value: v.prompt || v.secret ? null : v.value,
        prompt: Boolean(v.prompt),
      })),
      requests: Object.values(data.requests).map((r) => r.name),
      issues: [],
    }),
    env_list: () => env,
    env_select: (a) => {
      env = { ...env, active: a.id ?? null };
      return env;
    },
    env_create: (a) =>
      vars(a.expected_revision ?? a.expectedRevision, {
        environments: [...env.environments, { id: `01J0FIXTUREV0000000000${String(env.environments.length).padStart(4, '0')}`, name: a.name, variables: [] }],
      }),
    env_save: (a) =>
      vars(a.expected_revision ?? a.expectedRevision, { environments: env.environments.map((e) => (e.id === a.environment.id ? a.environment : e)) }),
    env_delete: (a) => ({
      snapshot: vars(a.expected_revision ?? a.expectedRevision, {
        environments: env.environments.filter((e) => e.id !== a.id),
        active: env.active === a.id ? null : env.active,
      }),
      undo: 1,
      warnings: [],
    }),
    globals_set: (a) => vars(a.expected_revision ?? a.expectedRevision, { globals: a.variables }),
    cookie_list: () => cookies,
    cookie_set: (a) => {
      cookies = { revision: cookies.revision + 1, cookies: [...cookies.cookies, a.row] };
      return cookies;
    },
    cookie_delete: (a) => {
      cookies = { revision: cookies.revision + 1, cookies: cookies.cookies.filter((c) => !(c.domain === a.domain && c.path === a.path && c.name === a.name)) };
      return cookies;
    },
    cookie_clear: (a) => {
      cookies = { revision: cookies.revision + 1, cookies: a.domain ? cookies.cookies.filter((c) => c.domain !== a.domain) : [] };
      return cookies;
    },
    console_list: () => ({ revision: consoleRevision, entries: data.console.map(summary), retained_bytes: 0, evicted_count: 0 }),
    console_get: (a) => entry(a.id),
    console_clear: () => {
      data.console = [];
      consoleRevision += 1;
      return consoleRevision;
    },
    console_copy: (a) => JSON.stringify((a.ids as string[]).map(entry)),
    import_preview_file: () => data.importPreview.preview,
    import_preview_text: () => data.importPreview.preview,
  };
}
