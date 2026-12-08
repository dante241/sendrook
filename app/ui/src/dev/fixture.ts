// Dev-only fixture mode (`/?fixture=<screen>&theme=light|dark`): boots the real app on the IPC
// double with self-contained sample data, drives it to one named screen and marks `<html>` with
// `data-fixture-ready` once that screen is on display, for deterministic screenshots. Loaded only
// from the `import.meta.env.DEV` branch of `main.ts`, so none of it reaches a production build.

import { emit } from '@tauri-apps/api/event';
import { mockWindows } from '@tauri-apps/api/mocks';
import { get } from 'svelte/store';
import type { ResponseView_Serialize, TreeNode_Serialize, WorkspaceTree_Serialize } from '../lib/bindings';
import { t } from '../lib/i18n';
import { setMenuBackend } from '../lib/native-menu';
import { responses } from '../lib/stores/responses';
import { tabs } from '../lib/stores/tabs';
import { toasts } from '../lib/stores/toasts';
import { workspace } from '../lib/stores/workspace';
import { mockCommands } from '../test/ipc-mock';

export const FIXTURE_SCREENS = [
  'sidebar',
  'tabs',
  'url-bar',
  'kv-table',
  'body-editor',
  'viewer',
  'sent-timeline',
  'settings',
  'toast',
  'dialog-confirm',
  'dialog-conflict',
  'workspace-start',
] as const;

export type FixtureScreen = (typeof FIXTURE_SCREENS)[number];

/** Marks a page booted in fixture mode (window title); never present in a production bundle. */
const MARKER = 'SENDROOK_FIXTURE';

/** Root test id each screen is ready on. */
const ROOT: Record<FixtureScreen, string> = {
  sidebar: 'sidebar-tree',
  tabs: 'tabbar',
  'url-bar': 'url-bar',
  'kv-table': 'kv-table',
  'body-editor': 'body-editor',
  viewer: 'response-viewer',
  'sent-timeline': 'sent-panel',
  settings: 'settings-screen',
  toast: 'toast-stack',
  'dialog-confirm': 'confirm-dialog',
  'dialog-conflict': 'conflict-dialog',
  'workspace-start': 'workspace-menu',
};

// ---------------------------------------------------------------- sample workspace

const ROOT_DIR = '/Users/demo/Projects/storefront-api';

const ID = {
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
} as const;

const kv = (key: string, value: string, enabled = true) => ({ key, value, enabled });

function request(id: string, name: string, method: string, url: string, patch: Record<string, unknown> = {}) {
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

const CREATE_BODY = JSON.stringify(
  {
    name: 'Nguyễn Thị Lan',
    email: 'lan.nguyen@example.com',
    role: 'editor',
    active: true,
    quota: 250,
    tags: ['beta', 'vn-south'],
    manager: null,
  },
  null,
  2,
);

const REQUESTS: Record<string, ReturnType<typeof request>> = {
  [ID.login]: request(ID.login, 'Đăng nhập', 'POST', 'https://api.storefront.dev/v2/auth/login', {
    body: { type: 'raw', lang: 'json', text: '{\n  "email": "lan.nguyen@example.com",\n  "password": "••••••••"\n}' },
  }),
  [ID.refresh]: request(ID.refresh, 'Refresh token', 'POST', 'https://api.storefront.dev/v2/auth/refresh'),
  [ID.list]: request(ID.list, 'List users', 'GET', 'https://api.storefront.dev/v2/users', {
    params: [kv('page', '1'), kv('per_page', '25'), kv('sort', '-created_at'), kv('role', 'editor', false)],
  }),
  [ID.create]: request(ID.create, 'Create user', 'POST', 'https://api.storefront.dev/v2/users', {
    params: [kv('notify', 'true'), kv('locale', 'vi-VN'), kv('dry_run', 'false', false)],
    headers: [
      kv('Authorization', 'Bearer eyJhbGciOiJIUzI1NiJ9.demo'),
      kv('Content-Type', 'application/json'),
      kv('X-Request-Id', '7f3c2a10-5d1e-4c2b-9a77-0c1d2e3f4a5b'),
      kv('X-Debug', '1', false),
    ],
    body: { type: 'raw', lang: 'json', text: CREATE_BODY },
  }),
  [ID.user]: request(ID.user, 'Get user', 'GET', 'https://api.storefront.dev/v2/users/{id}', {
    path_params: [kv('id', 'usr_8f2k1')],
  }),
  [ID.update]: request(ID.update, 'Update user', 'PATCH', 'https://api.storefront.dev/v2/users/{id}', {
    path_params: [kv('id', 'usr_8f2k1')],
  }),
  [ID.remove]: request(ID.remove, 'Delete user', 'DELETE', 'https://api.storefront.dev/v2/users/{id}', {
    path_params: [kv('id', 'usr_8f2k1')],
  }),
  [ID.orderList]: request(ID.orderList, 'List orders', 'GET', 'https://api.storefront.dev/v2/orders', {
    params: [kv('status', 'paid'), kv('from', '2026-10-01')],
  }),
  [ID.refund]: request(ID.refund, 'Refund order', 'PUT', 'https://api.storefront.dev/v2/orders/{id}/refund', {
    path_params: [kv('id', 'ord_20931')],
  }),
  [ID.stats]: request(ID.stats, 'Daily stats', 'GET', 'https://api.storefront.dev/v2/admin/stats'),
  [ID.health]: request(ID.health, 'Health check', 'HEAD', 'https://api.storefront.dev/healthz'),
};

function leaf(id: string): TreeNode_Serialize {
  const r = REQUESTS[id];
  return { id, kind: 'Request', name: r.name, method: r.method, url: r.url, children: [] };
}

function group(id: string, kind: 'Collection' | 'Folder', name: string, children: TreeNode_Serialize[]): TreeNode_Serialize {
  return { id, kind, name, method: null, url: null, children };
}

const TREE: WorkspaceTree_Serialize = {
  root: ROOT_DIR,
  name: 'Storefront API',
  read_only: false,
  nodes: [
    group(ID.auth, 'Collection', 'Auth', [leaf(ID.login), leaf(ID.refresh)]),
    group(ID.users, 'Collection', 'Users', [leaf(ID.list), leaf(ID.create), leaf(ID.user), leaf(ID.update), leaf(ID.remove)]),
    group(ID.orders, 'Collection', 'Orders', [
      leaf(ID.orderList),
      leaf(ID.refund),
      group(ID.admin, 'Folder', 'Admin', [leaf(ID.stats), leaf(ID.health)]),
    ]),
  ],
};

const OPEN_TABS = [
  { id: ID.login, pinned: true },
  { id: ID.list, pinned: false },
  { id: ID.create, pinned: false },
  { id: ID.orderList, pinned: false },
];

const RECENT = [ROOT_DIR, '/Users/demo/Projects/payments-gateway', '/Users/demo/Work/internal-tools', '/Users/demo/Sandbox/graphql-play'];

// ---------------------------------------------------------------- sample response

const RESPONSE_BODY = JSON.stringify(
  {
    id: 'usr_8f2k1',
    name: 'Nguyễn Thị Lan',
    email: 'lan.nguyen@example.com',
    role: 'editor',
    active: true,
    quota: 250,
    tags: ['beta', 'vn-south'],
    manager: null,
    created_at: '2026-11-16T08:42:17Z',
    links: { self: '/v2/users/usr_8f2k1', orders: '/v2/users/usr_8f2k1/orders' },
  },
  null,
  2,
);

const SENT_HEADERS: [string, string][] = [
  ['Host', 'api.storefront.dev'],
  ['User-Agent', 'sendrook/0.1.0'],
  ['Accept', '*/*'],
  ['Accept-Encoding', 'gzip, deflate, br'],
  ['Authorization', 'Bearer eyJhbGciOiJIUzI1NiJ9.demo'],
  ['Content-Type', 'application/json'],
  ['X-Request-Id', '7f3c2a10-5d1e-4c2b-9a77-0c1d2e3f4a5b'],
  ['Content-Length', String(CREATE_BODY.length)],
];

const RESPONSE: ResponseView_Serialize = {
  status: 201,
  reason: 'Created',
  version: 'HTTP/2',
  url: 'https://api.storefront.dev/v2/users?notify=true&locale=vi-VN',
  headers: [
    ['content-type', 'application/json; charset=utf-8'],
    ['content-length', String(RESPONSE_BODY.length)],
    ['location', '/v2/users/usr_8f2k1'],
    ['x-request-id', '7f3c2a10-5d1e-4c2b-9a77-0c1d2e3f4a5b'],
    ['x-ratelimit-remaining', '4987'],
    ['cache-control', 'no-store'],
    ['date', 'Mon, 16 Nov 2026 08:42:17 GMT'],
  ],
  cookies: [
    {
      name: 'session',
      value: 's%3A9f1c0e7b',
      domain: 'api.storefront.dev',
      path: '/',
      expires: null,
      max_age: 3600,
      secure: true,
      http_only: true,
      same_site: 'Lax',
    },
  ],
  size: { headers: 412, wire: RESPONSE_BODY.length, body: RESPONSE_BODY.length },
  timing: { dns: 4200, connect: 18300, tls: 31700, ttfb: 96400, download: 2100, total: 152700 },
  redirects: [],
  tls: { version: 'TLSv1.3', cipher: 'TLS_AES_128_GCM_SHA256', alpn: 'h2', peer_certs: [] },
  sent: {
    method: 'POST',
    url: 'https://api.storefront.dev/v2/users?notify=true&locale=vi-VN',
    version: 'HTTP/2',
    headers: SENT_HEADERS.map(([name, value]) => ({ name, value, origin: { kind: 'auto' as const, id: null, name: null } })),
    body_size: CREATE_BODY.length,
  },
  encoding: null,
  body: { len: RESPONSE_BODY.length, mime: 'application/json', is_text: true, wire_len: null },
  warnings: [],
  snapshot_id: '01JD4R7X0000000000000SNAP1',
  previous_snapshot_id: null,
  source: { type: 'live' },
};

// ---------------------------------------------------------------- IPC world

type Handler = (args: any) => unknown;

function world(screen: FixtureScreen, theme: 'light' | 'dark'): Record<string, Handler> {
  const start = screen === 'workspace-start';
  let settings = {
    language: 'en',
    theme: theme === 'dark' ? 'Dark' : 'Light',
    editor_font: null,
    editor_font_size: 13,
    ui_zoom_pct: 100,
    layout: { orientation: 'Vertical', sidebar_visible: true, sidebar_px: 260, split_ratio: 0.5 },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2097152,
    allow_outside_workspace: false,
    recent_workspaces: start ? [] : RECENT,
  };
  let revision = 0;
  const draft = (id: string) => ({ request: REQUESTS[id], dirty: false, conflict: null });
  const explain = {
    effective: {
      timeout_ms: 30000,
      follow_redirects: true,
      max_redirects: 10,
      verify_tls: true,
      proxy: null,
      client_cert: null,
      spill_bytes: 10485760,
    },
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
  const lines = RESPONSE_BODY.split('\n');
  const bytes = new TextEncoder().encode(RESPONSE_BODY);
  return {
    app_info: () => ({
      version: '0.1.0',
      system_locale: 'en-US',
      settings_path: '/Users/demo/Library/Application Support/Sendrook/settings.json',
      data_dir: '/Users/demo/Library/Application Support/Sendrook',
      startup_ms: 84,
      settings_error: null,
      // A browser has no window material behind a transparent macOS shell, so the solid look is shown.
      platform: 'linux',
      appearance: null,
    }),
    app_reveal_data_dir: () => null,
    settings_get: () => ({ settings, revision }),
    settings_set: (a) => {
      settings = a.settings;
      revision += 1;
      return { settings, revision };
    },
    // The fixture is the main window: it reopens the recent workspace and restores tabs from there.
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
    workspace_open: () => ({ tree: TREE, warnings: [] }),
    workspace_create: () => ({ tree: TREE, warnings: [] }),
    // Before a workspace is opened the engine has no tree to give.
    workspace_tree: () => {
      if (start && !get(workspace).tree) throw { code: 'engine.no_workspace', message: 'no workspace open', detail: {} };
      return TREE;
    },
    workspace_recent: () => RECENT,
    // Tab ids equal request ids here, so the screens below can address tabs by request.
    workspace_local_get: () => ({
      tabs: OPEN_TABS.map((t) => ({ tab_id: t.id, request_id: t.id, pinned: t.pinned })),
      active_tab: ID.create,
      secondary_tab: null,
      focused_pane: 'primary',
    }),
    workspace_local_set: () => null,
    workspace_dirty: () => [],
    workspace_relative_path: (a) => String(a.path).replace(`${ROOT_DIR}/`, ''),
    workspace_file_size: () => 1229,
    item_create: () => [ID.list, TREE],
    item_rename: () => TREE,
    item_delete: () => ({ undo: 1, tree: TREE }),
    item_restore: () => TREE,
    item_duplicate: () => [ID.list, TREE],
    item_move: () => TREE,
    item_path: (a) => `${ROOT_DIR}/collections/${a.id}.req.yaml`,
    item_reveal: () => null,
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
      { name: 'Accept', value: '*/*', disabled: false, overridden: false },
      { name: 'Accept-Encoding', value: 'gzip, deflate, br', disabled: false, overridden: false },
    ],
    request_bulk_to_text: () => '',
    request_bulk_from_text: () => [],
    request_format_body: (a) => a.text,
    request_import_curl: (a) => [draft(a.id), []],
    request_export_snippet: (a) => ({ text: `curl '${REQUESTS[a.id]?.url ?? ''}'`, warnings: [] }),
    request_send: (a) => {
      // The store listens before it sends, so the events go out after this call returns.
      const tab = a.tab_id ?? a.tabId;
      setTimeout(() => {
        void emit(`response://${tab}`, 'Started').then(() => emit(`response://${tab}`, { Completed: RESPONSE }));
      }, 0);
      return null;
    },
    request_cancel: () => true,
    response_text: (a) => {
      const from = Number(a.start ?? 0);
      return { start: from, lines: lines.slice(from, from + Number(a.count ?? 200)), total_lines: lines.length };
    },
    response_bytes: (a) => {
      const offset = Number(a.offset ?? 0);
      const part = bytes.subarray(offset, offset + Number(a.len ?? bytes.length));
      return btoa(String.fromCharCode(...part));
    },
    response_search: () => [],
    response_save: () => bytes.length,
    response_close: () => null,
    'plugin:window|show': () => null,
  };
}

// ---------------------------------------------------------------- driving the app

/** Bumped by every install, so a driver left over from an earlier install stops acting. */
let generation = 0;

const byTestId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);

async function until(ok: () => unknown, current: number, ms = 8000): Promise<boolean> {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (current !== generation) return false;
    if (ok()) return true;
    await new Promise((r) => setTimeout(r, 20));
  }
  return false;
}

/** The button among `selector` whose text or label is `label`. */
function button(selector: string, label: string): HTMLButtonElement | undefined {
  return Array.from(document.querySelectorAll<HTMLButtonElement>(selector)).find(
    (b) => b.getAttribute('aria-label') === label || b.textContent?.trim().startsWith(label),
  );
}

async function drive(screen: FixtureScreen, current: number) {
  const booted = () => byTestId('app-chrome') && byTestId('workspace-menu');
  const opened = () => get(workspace).tree && get(tabs).items.length > 0;
  if (!(await until(screen === 'workspace-start' ? booted : () => booted() && opened(), current))) return;

  switch (screen) {
    case 'workspace-start': {
      byTestId('ws-create')?.click();
      await until(() => byTestId('ws-template-demo'), current);
      byTestId('workspace-menu')?.querySelector('details')?.setAttribute('open', '');
      break;
    }
    case 'sidebar':
      // A request picked in the tree: its row is selected and its tab is active.
      document.querySelector<HTMLElement>(`[data-testid="tree-row"][data-id="${ID.list}"]`)?.click();
      await until(() => get(tabs).active === ID.list, current);
      break;
    case 'tabs':
      // Every tab state at once: pinned (restored), dirty, and a preview tab opened from the tree.
      tabs.markDirty(ID.create);
      tabs.openPreview(ID.stats);
      await until(() => document.querySelector('[data-testid="tab"][data-preview]'), current);
      break;
    case 'url-bar':
      await until(() => byTestId('url-input'), current);
      byTestId('url-input')?.focus();
      break;
    case 'kv-table': {
      await until(() => byTestId('req-tab-headers'), current);
      byTestId('req-tab-headers')?.click();
      await until(() => byTestId('auto-headers-toggle'), current);
      const toggle = byTestId('auto-headers-toggle');
      if (toggle?.getAttribute('aria-expanded') !== 'true') toggle?.click();
      break;
    }
    case 'body-editor':
      // The pinned login request: a short JSON body on the Body sub-tab.
      tabs.activate(ID.login);
      await until(() => (byTestId('url-input') as HTMLInputElement | null)?.value.includes('/auth/login') && byTestId('req-tab-body'), current);
      if (byTestId('req-tab-body')?.getAttribute('aria-selected') !== 'true') byTestId('req-tab-body')?.click();
      await until(() => document.querySelector('[data-testid="body-editor"] .cm-content')?.textContent?.includes('{'), current);
      break;
    case 'viewer':
    case 'sent-timeline': {
      const tab = get(tabs).active;
      if (!tab) return;
      await responses.send(tab, tab);
      await until(() => byTestId('status-badge'), current);
      if (screen === 'sent-timeline') button('[data-testid="response-viewer"] [role="tab"]', t('viewer-section-sent'))?.click();
      break;
    }
    case 'settings':
      button('[data-testid="status-bar"] button', t('status-settings'))?.click();
      break;
    case 'toast':
      toasts.error({ code: 'http.timeout', message: 'timed out', detail: { ms: '30000' } });
      toasts.info('sidebar-copied');
      break;
    case 'dialog-confirm': {
      const tab = get(tabs).active;
      if (!tab) return;
      tabs.markDirty(tab);
      tabs.requestClose(tab);
      break;
    }
    case 'dialog-conflict': {
      const tab = get(tabs).active;
      if (!tab) return;
      tabs.markDirty(tab);
      await emit('workspace://changed', { tree: TREE, changed: [tab], removed: [], conflicts: [[tab, 'ChangedOnDisk']] });
      break;
    }
    default:
      break;
  }

  if (!(await until(() => byTestId(ROOT[screen]), current))) return;
  // Two frames so layout and fonts settle before a screenshot is taken.
  await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  if (current === generation) document.documentElement.setAttribute('data-fixture-ready', '');
}

/**
 * Routes IPC to the sample world for `screen` in `theme`, then (once the app is mounted) drives it to
 * that screen and sets `data-fixture-ready`. An unknown screen fails with the list of valid ones.
 */
export async function installFixture(screen: string, theme: 'light' | 'dark'): Promise<void> {
  if (!(FIXTURE_SCREENS as readonly string[]).includes(screen)) {
    throw new Error(`Unknown fixture screen "${screen}". Valid screens: ${FIXTURE_SCREENS.join(', ')}`);
  }
  const current = ++generation;
  document.documentElement.removeAttribute('data-fixture-ready');
  document.title = `${MARKER} ${screen} (${theme})`;
  // Every screen starts from a fresh page's state, whatever an earlier install left open.
  workspace.reset();
  mockCommands(world(screen as FixtureScreen, theme) as never);
  mockWindows('main');
  setMenuBackend(async () => {});
  void drive(screen as FixtureScreen, current);
}
