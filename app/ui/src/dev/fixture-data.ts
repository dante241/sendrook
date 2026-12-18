// Sample data every fixture screen shares, taken from the design mockups: the `CV` workspace
// (collections Demo, Users API, Protocols and Auth, `Post JSON` open), its environments, one sent
// response with its tests, cookies, console entries, an import preview, an engine error and the
// `payments-api` workspace whose scripts are not trusted, the GraphQL and Realtime artboards' schema,
// response and session log, the Grpc and McpClient artboards' services, entries and session events, the
// MQTT session log and the SOAP operations and response, the Assistant artboard's provider, preview and
// reply, and the IPC double that serves it. A screen changes what it needs through `ctx.mockIpc` and `ctx.data`.

import { emit } from '@tauri-apps/api/event';
import type {
  AiArtifact_Serialize,
  AiEvent_Serialize,
  AiPreview_Serialize,
  AiResult_Serialize,
  AiSettings_Serialize,
  ConsoleEntry_Serialize,
  CookieSnapshot_Serialize,
  DiffRow_Serialize,
  EnvironmentSnapshot_Serialize,
  ErrorInfo,
  GitBranch_Serialize,
  GitCommit,
  GitConflict_Serialize,
  GitDiff,
  GitFile_Serialize,
  GitStatus_Serialize,
  GraphqlSchemaInfo,
  GrpcServices,
  GrpcStatus_Serialize,
  HistoryEntry_Serialize,
  HistorySummary_Serialize,
  ImportBatch_Serialize,
  ImportItem_Serialize,
  ImportSource_Serialize,
  McpCallKind,
  McpCallResult,
  McpEntry_Serialize,
  McpServerInfo_Serialize,
  PluginCatalog_Serialize,
  PluginField_Serialize,
  PluginInfo_Serialize,
  PluginPermissions_Serialize,
  PluginProvides_Serialize,
  PluginStatus,
  Request_Serialize,
  ResponseView_Serialize,
  SessionMessage_Serialize,
  SoapServices,
  ActiveTheme_Serialize,
  ThemeCatalog_Serialize,
  McpActivity_Serialize,
  McpAsk_Serialize,
  McpServerStatus_Serialize,
  ThemeInfo_Serialize,
  ThemePreview_Serialize,
  TemplateContent_Serialize,
  TemplateList_Serialize,
  TreeNode_Serialize,
  UserSettings_Serialize,
  WorkspaceTree_Serialize,
  WorkspaceTrust,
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
  /** Requests with unsaved edits. */
  dirty: string[];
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
  /** The Import artboard's drop: the four paths dropped on the window and the batch their preview answers;
   *  `hovered` is the file the DragDrop artboard drags over the window. */
  importPreview: { dropped: string[]; hovered: string[]; preview: ImportBatch_Serialize };
  /** An engine error to show (`workspace.path_outside`). */
  error: ErrorInfo;
  /** The stored sends of the History mockup, newest first, and the body diff of its two Login sends. */
  history: { now: number; entries: HistoryEntry_Serialize[]; diff: DiffRow_Serialize[] };
  /** The cloned workspace whose scripts are not trusted (WorkspaceTrust artboard): its folder, name and scripts. */
  untrusted: { path: string; name: string; trust: WorkspaceTrust };
  /** What `git_status` answers: no repository unless the screen's artboard draws the Git bar (`mainGitStatus`). */
  git: GitStatus_Serialize;
  /** The GraphQL and Realtime artboards: the clock the session duration counts to, the `Countries` schema and
   *  sent response, and the `Chat stream` session's subprotocol and log, oldest first. */
  protocols: {
    now: number;
    schema: GraphqlSchemaInfo;
    graphqlResponse: ResponseView_Serialize;
    graphqlBody: string;
    subprotocol: string;
    log: SessionMessage_Serialize[];
    /** The Grpc artboard: the reflected services, the `SayHelloStream` replies (oldest first) and the final status. */
    grpc: { services: GrpcServices; log: SessionMessage_Serialize[]; status: GrpcStatus_Serialize };
    /** The McpClient artboard: the server, its entries by kind, the JSON-RPC log (oldest first) and the call's result. */
    mcp: { server: McpServerInfo_Serialize; entries: Record<McpCallKind, McpEntry_Serialize[]>; log: SessionMessage_Serialize[]; result: McpCallResult };
    /** `Notifications` connected on `/admin`: the session log, oldest first. */
    sio: { log: SessionMessage_Serialize[] };
    /** `Sensors` connected to its broker: the session log, oldest first. */
    mqtt: { log: SessionMessage_Serialize[] };
    /** `CurrencyConverter`: its WSDL's operations, the envelope an operation fills in, and the 200 answer and its body. */
    soap: { services: SoapServices; envelope: string; response: ResponseView_Serialize; body: string };
    /** `Countries` subscribed with `OnPrice`: the operation, the agreed subprotocol and its three `next` rows. */
    subscribe: { operation: string; subprotocol: string; log: SessionMessage_Serialize[] };
  };
}

const ROOT_DIR = '/Users/demo/Projects/cv/api';
/** Where the Import artboard's dropped files come from. */
const DOWNLOADS = '/Users/demo/Downloads';
const HOST = 'httpbin.org';
const BASE = `https://${HOST}`;

export const ID = {
  demo: '01J0FIXTUREC00000000000DMO',
  users: '01J0FIXTUREC00000000000USR',
  protocols: '01J0FIXTUREC00000000000PRT',
  auth: '01J0FIXTUREC00000000000AUT',
  getJson: '01J0FIXTURER00000000000GJS',
  postJson: '01J0FIXTURER00000000000PJS',
  pathParam: '01J0FIXTURER00000000000PTH',
  list: '01J0FIXTURER00000000000LST',
  create: '01J0FIXTURER00000000000CRT',
  update: '01J0FIXTURER00000000000UPD',
  rename: '01J0FIXTURER00000000000RNM',
  remove: '01J0FIXTURER00000000000DEL',
  countries: '01J0FIXTURER00000000000GQL',
  chat: '01J0FIXTURER00000000000WSS',
  greeter: '01J0FIXTURER00000000000RPC',
  tools: '01J0FIXTURER00000000000MCP',
  prices: '01J0FIXTURER00000000000SSE',
  sio: '01J0FIXTURER00000000000SIO',
  mqtt: '01J0FIXTURER00000000000MQT',
  soap: '01J0FIXTURER00000000000WSD',
  login: '01J0FIXTURER00000000000LGN',
  otp: '01J0FIXTURER00000000000OTP',
  dev: '01J0FIXTUREV00000000000DEV',
  staging: '01J0FIXTUREV00000000000STG',
  prod: '01J0FIXTUREV00000000000PRD',
  snapshot: '01J0FIXTURES00000000000SN1',
  refreshToken: '01J0FIXTURER00000000000RFT',
  me: '01J0FIXTURER00000000000ME0',
  revoke: '01J0FIXTURER00000000000RVK',
  loginToday: '01J0FIXTUREH00000000000H01',
  refreshToday: '01J0FIXTUREH00000000000H02',
  meToday: '01J0FIXTUREH00000000000H03',
  loginYesterday: '01J0FIXTUREH00000000000H04',
  revokeYesterday: '01J0FIXTUREH00000000000H05',
} as const;

const kv = (key: string, value: string, enabled = true, description?: string) => ({
  key,
  value,
  enabled,
  ...(description === undefined ? {} : { description }),
});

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

/** The JSON body of `Post JSON`: one defined and one undefined variable. */
const POST_BODY = [
  '{',
  '  "name": "Sendrook",',
  '  "email": "team@example.com",',
  '  "roles": ["admin", "editor"],',
  '  "ownerId": {{userId}},',
  '  "traceId": {{traceId}},',
  '  "active": true',
  '}',
].join('\n');

/** The post-response script of `Post JSON`, as the ScriptsTests artboard shows it. */
const POST_SCRIPT = [
  '// Postman-compatible: pm.* works',
  'const res = pm.response.json();',
  'pm.test("echoes name", () => pm.expect(res.json.name).to.eql("Sendrook"));',
  'pm.environment.set("lastUser", res.json.name);',
].join('\n');

/** A live-looking API key typed as plain text into a header. */
export const API_KEY = 'sk_live_51Hx4tQe8Lm2Wz7Rb9qT';

function requests(): Record<string, Request_Serialize> {
  const json = (text: string) => ({ body: { type: 'raw', lang: 'json', text } }) as Partial<Request_Serialize>;
  return {
    [ID.getJson]: request(ID.getJson, 'Get JSON', 'GET', '{{baseUrl}}/get', { params: [kv('page', '1')] }),
    [ID.postJson]: request(ID.postJson, 'Post JSON', 'POST', '{{baseUrl}}/post', {
      params: [kv('page', '1', true, 'Page number'), kv('limit', '50', false, 'Disabled')],
      headers: [
        kv('Content-Type', 'application/json'),
        kv('X-Api-Key', API_KEY),
        kv('X-Session', '{{response("Login").body.token}}'),
      ],
      ...json(POST_BODY),
      auth: {
        type: 'oauth2',
        grant: 'authorization_code',
        auth_url: '{{authHost}}/oauth/authorize',
        token_url: '{{authHost}}/oauth/token',
        client_id: 'sendrook-desktop',
        client_secret: '{{clientSecret}}',
        scope: 'openid profile orders:read',
        pkce: true,
        client_auth: 'basic',
        add_to: 'header',
        auto_refresh: true,
      },
      settings: { verify_tls: false },
      scripts: { post_response: POST_SCRIPT },
      // The ScriptsTests artboard's "Assertions (no code)" rows.
      assertions: [
        { target: { kind: 'status' }, op: 'eq', expected: '200' },
        { target: { kind: 'response_time' }, op: 'lt', expected: '1000' },
        { target: { kind: 'json_path', path: '$.json.roles' }, op: 'contains', expected: '"admin"' },
      ],
    } as Partial<Request_Serialize>),
    [ID.pathParam]: request(ID.pathParam, 'Path parameter', 'GET', '{{baseUrl}}/anything/:id', { path_params: [kv('id', '42')] }),
    [ID.list]: request(ID.list, 'List users', 'GET', '{{baseUrl}}/users', { headers: [kv('Accept', 'application/json')] }),
    [ID.create]: request(ID.create, 'Create user', 'POST', '{{baseUrl}}/users', json('{\n  "name": "An",\n  "email": "an@cv.vn"\n}')),
    [ID.update]: request(ID.update, 'Update user', 'PUT', '{{baseUrl}}/users/{{userId}}', json('{\n  "name": "An Nguyen"\n}')),
    [ID.rename]: request(ID.rename, 'Rename user', 'PATCH', '{{baseUrl}}/users/{{userId}}', json('{\n  "name": "An"\n}')),
    [ID.remove]: request(ID.remove, 'Delete user', 'DELETE', '{{baseUrl}}/users/{{userId}}'),
    [ID.countries]: request(ID.countries, 'Countries', 'POST', '{{countriesApi}}/graphql', {
      kind: 'graphql',
      body: { type: 'graphql', query: GRAPHQL_QUERY, variables: '{"continent": "AS"}', operation_name: 'Countries' },
    }),
    [ID.chat]: request(ID.chat, 'Chat stream', 'GET', 'wss://{{chatHost}}/ws/chat?room=ops', {
      kind: 'websocket',
      realtime: {
        messages: [
          { name: 'ping', format: 'json', text: '{"type":"ping"}' },
          { name: 'subscribe', format: 'json', text: '{"type":"subscribe","room":"ops"}' },
          { name: 'unsubscribe', format: 'json', text: '{"type":"unsubscribe","room":"ops"}' },
        ],
        ping_interval_s: 30,
        reconnect: true,
      },
    }),
    [ID.prices]: request(ID.prices, 'Live prices', 'GET', 'http://{{sseHost}}/sse/prices', { kind: 'sse' }),
    [ID.mqtt]: request(ID.mqtt, 'Sensors', 'GET', 'mqtts://{{brokerHost}}:8883', {
      kind: 'mqtt',
      mqtt: {
        version: 'v5',
        client_id: 'sendrook-1',
        clean_start: true,
        keep_alive_s: 60,
        will: { topic: 'devices/sendrook-1/status', payload: 'offline', qos: 1, retain: true },
        subscriptions: [{ filter: 'sensors/#', qos: 1 }],
        messages: [{ name: 'LED on', topic: 'sensors/led', payload: 'on', qos: 1, retain: true }],
        reconnect: true,
      },
    }),
    [ID.sio]: request(ID.sio, 'Notifications', 'GET', 'https://{{sioHost}}/admin', {
      kind: 'socketio',
      socketio: {
        auth: '{ "token": "{{apiKey}}" }',
        listeners: ['notify', 'presence'],
        messages: [{ name: 'Join ops', event: 'join', args: '["ops"]', ack: true }],
      },
    }),
    [ID.soap]: request(ID.soap, 'CurrencyConverter', 'POST', 'http://{{soapHost}}/currency.asmx', {
      kind: 'soap',
      soap: {
        wsdl: 'http://{{soapHost}}/currency.wsdl',
        service: 'CurrencyConverter',
        port: 'CurrencyConverterSoap',
        operation: 'ConvertCurrency',
        version: 'soap11',
        action: SOAP_ACTION,
      },
      body: { type: 'raw', lang: 'xml', text: SOAP_ENVELOPE },
    }),
    [ID.greeter]: request(ID.greeter, 'Greeter.SayHello', 'POST', 'grpcs://{{grpcHost}}:443', {
      kind: 'grpc',
      headers: [kv('x-trace', 't1'), kv('x-tenant', 'cv')],
      grpc: {
        source: { type: 'reflection' },
        method: 'helloworld.Greeter/SayHelloStream',
        message: '{\n  "name": "Sendrook",\n  "times": 3\n}',
      },
    }),
    [ID.tools]: request(ID.tools, 'Local tools', 'POST', '', {
      kind: 'mcp',
      mcp: {
        transport: { type: 'stdio', command: 'npx -y @acme/files-mcp --root ./fixtures' },
        call: { kind: 'tool', name: 'search_files', arguments: '{"pattern": "**/*.yaml", "contains": "baseUrl", "limit": 5}' },
      },
    }),
    [ID.login]: request(ID.login, 'Đăng nhập', 'POST', '{{baseUrl}}/auth/login', json('{\n  "email": "team@example.com",\n  "otp": "{{otp}}"\n}')),
    [ID.otp]: request(ID.otp, 'Đăng nhập bằng OTP', 'POST', '{{baseUrl}}/auth/otp'),
  };
}

/** The collections and the requests in each, in tree order. */
const COLLECTIONS: [id: string, name: string, requests: string[]][] = [
  [ID.demo, 'Demo', [ID.getJson, ID.postJson, ID.pathParam]],
  [ID.users, 'Users API', [ID.list, ID.create, ID.update, ID.rename, ID.remove]],
  [ID.protocols, 'Protocols', [ID.countries, ID.chat, ID.prices, ID.mqtt, ID.sio, ID.soap, ID.greeter, ID.tools]],
  [ID.auth, 'Auth', [ID.login, ID.otp]],
];

/** Collection of request `id`. */
export function collectionOf(id: string): { id: string; name: string } | null {
  const found = COLLECTIONS.find(([, , ids]) => ids.includes(id));
  return found ? { id: found[0], name: found[1] } : null;
}

function tree(all: Record<string, Request_Serialize>): WorkspaceTree_Serialize {
  const leaf = (id: string): TreeNode_Serialize => ({ id, kind: 'Request', name: all[id].name, method: all[id].method, url: all[id].url, request_kind: all[id].kind ?? 'http', children: [] });
  return {
    root: ROOT_DIR,
    name: 'CV',
    read_only: false,
    nodes: COLLECTIONS.map(([id, name, ids]) => ({ id, kind: 'Collection', name, method: null, url: null, request_kind: null, children: ids.map(leaf) })),
  } as WorkspaceTree_Serialize;
}

/** What httpbin echoes for `Post JSON`. */
function responseBody(): string {
  return [
    '{',
    '  "args": {},',
    '  "headers": {',
    '    "Accept": "*/*",',
    '    "Content-Type": "application/json",',
    `    "Host": "${HOST}",`,
    '    "X-Tenant": "cv"',
    '  },',
    '  "json": {',
    '    "name": "Sendrook",',
    '    "email": "team@example.com",',
    '    "roles": ["admin", "editor"],',
    '    "ownerId": 42,',
    '    "active": true',
    '  },',
    '  "origin": "203.0.113.24",',
    `  "url": "${BASE}/post"`,
    '}',
  ].join('\n');
}

/** Local time on 11 or 10 December 2026; "now" in the History mockup is 11 December, 23:30. */
const historyAt = (day: number, hour: number, minute: number) => new Date(2026, 11, day, hour, minute).getTime();

/**
 * The History mockup's five sends found by `token`, newest first. The `Me` send keeps the mockup's
 * preview `Authorization: Bearer ***` (the engine masks the whole value) over a request whose header
 * template holds `{{token}}`, so the search finds it as the mockup shows.
 */
function historyEntries(): HistoryEntry_Serialize[] {
  const send = (
    id: string,
    requestId: string,
    name: string,
    method: string,
    path: string,
    startedUnixMs: number,
    status: number,
    reason: string,
    preview: string,
    headers: { key: string; value: string; enabled: boolean }[] = [],
  ): HistoryEntry_Serialize => {
    const summary: HistorySummary_Serialize = {
      id,
      workspace_id: '01J0FIXTUREW00000000000CV0',
      request_id: requestId,
      request_name: name,
      environment_id: ID.dev,
      environment_name: 'Development',
      started_unix_ms: startedUnixMs,
      elapsed_us: 182_000,
      method,
      url: `${BASE}${path}`,
      outcome: 'completed',
      status,
      reason,
      error_code: null,
      body_len: 96,
      truncated: false,
      redacted: true,
      preview,
    };
    return {
      summary,
      parent_id: ID.auth,
      request: request(requestId, name, method, `{{baseUrl}}${path}`, { headers }),
      sent: { method, url: summary.url, version: 'HTTP/1.1', headers: [], body_size: 0 },
      request_body: { type: 'none' },
      response: {
        status,
        reason,
        version: 'HTTP/1.1',
        headers: [['content-type', 'application/json']],
        size: { headers: 40, wire: 96, body: 96 },
        timing: null,
        mime: 'application/json',
      },
      warnings: [],
    } as unknown as HistoryEntry_Serialize;
  };
  const token = '"access_token": "***"';
  return [
    send(ID.loginToday, ID.login, 'Login', 'POST', '/auth/login', historyAt(11, 23, 4), 200, 'OK', token),
    send(ID.refreshToday, ID.refreshToken, 'Refresh token', 'POST', '/auth/refresh_token', historyAt(11, 22, 51), 401, 'Unauthorized', '/auth/refresh_token'),
    send(ID.meToday, ID.me, 'Me', 'GET', '/me', historyAt(11, 21, 30), 200, 'OK', 'Authorization: Bearer ***', [
      kv('Authorization', 'Bearer {{token}}'),
    ]),
    send(ID.loginYesterday, ID.login, 'Login', 'POST', '/auth/login', historyAt(10, 17, 12), 200, 'OK', token),
    send(ID.revokeYesterday, ID.revoke, 'Revoke token', 'DELETE', '/auth/tokens/current', historyAt(10, 16, 40), 204, 'No Content', '/auth/tokens/current'),
  ];
}

/** Today's Login response against yesterday's: two lines changed. */
function historyDiff(): DiffRow_Serialize[] {
  const row = (kind: DiffRow_Serialize['kind'], oldLine: number | null, newLine: number | null, text: string) => ({
    kind,
    old_line: oldLine,
    new_line: newLine,
    text,
    newline: true,
  });
  return [
    row('equal', 1, 1, '{'),
    row('equal', 2, 2, '  "access_token": "***",'),
    row('equal', 3, 3, '  "token_type": "Bearer",'),
    row('delete', 4, null, '  "expires_in": 900,'),
    row('insert', null, 4, '  "expires_in": 3600,'),
    row('equal', 5, 5, '  "user": {'),
    row('equal', 6, 6, '    "id": 42,'),
    row('delete', 7, null, '    "roles": ["editor"]'),
    row('insert', null, 7, '    "roles": ["admin", "editor"]'),
    row('equal', 8, 8, '  }'),
    row('equal', 9, 9, '}'),
  ];
}

const auto = { kind: 'auto' as const, id: null, name: null };

function response(body: string): ResponseView_Serialize {
  const len = new TextEncoder().encode(body).length;
  const sentBody = new TextEncoder().encode(POST_BODY.replace('{{userId}}', '42')).length;
  return {
    status: 200,
    reason: 'OK',
    version: 'HTTP/1.1',
    url: `${BASE}/post`,
    headers: [
      ['content-type', 'application/json'],
      ['content-length', String(len)],
      ['server', 'gunicorn/19.9.0'],
      ['set-cookie', 'session=***; Path=/; HttpOnly'],
      ['access-control-allow-origin', '*'],
    ],
    cookies: [
      { name: 'session', value: '***', domain: HOST, path: '/', expires: null, max_age: null, secure: true, http_only: true, same_site: null },
      { name: 'theme', value: 'light', domain: `.${HOST}`, path: '/', expires: null, max_age: 30 * 24 * 3600, secure: true, http_only: false, same_site: null },
    ],
    size: { headers: 212, wire: len, body: len },
    // Microseconds; 412 ms in total.
    timing: { dns: 18_000, connect: 49_000, tls: 72_000, ttfb: 248_000, download: 25_000, total: 412_000 },
    redirects: [{ url: `http://${HOST}/post`, status: 308 }],
    tls: {
      version: 'TLSv1.3',
      cipher: 'TLS_AES_128_GCM_SHA256',
      alpn: 'http/1.1',
      peer_certs: [
        {
          subject: `CN=${HOST}`,
          issuer: 'CN=R11',
          not_before: 1_767_225_600,
          not_after: 1_798_761_600,
          serial_hex: '0a1b2c3d4e5f',
          sans: [HOST, `*.${HOST}`],
          sha256_hex: '9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08',
        },
      ],
    },
    sent: {
      method: 'POST',
      url: `${BASE}/post`,
      version: 'HTTP/1.1',
      headers: [
        { name: 'Host', value: HOST, origin: auto },
        { name: 'X-Tenant', value: 'cv', origin: { kind: 'collection', id: ID.demo, name: 'Demo' } },
        { name: 'Content-Type', value: 'application/json', origin: { kind: 'request', id: null, name: null } },
        { name: 'Authorization', value: 'Bearer ***', origin: { kind: 'auth', id: null, name: 'OAuth 2.0' } },
        { name: 'Cookie', value: 'session=***', origin: { kind: 'cookie_jar', id: null, name: null } },
        { name: 'Content-Length', value: String(sentBody), origin: auto },
      ],
      body_size: sentBody,
    },
    encoding: null,
    body: { len, mime: 'application/json', is_text: true, wire_len: null },
    warnings: [],
    // The two no-code assertion rows are sample data (`source: assertion`): the app has no assertion editor yet.
    tests: [
      { name: 'Status == 200', passed: true, error: null, source: 'assertion', owner: 'Post JSON', elapsed_us: 100 },
      { name: 'Response time < 1000 ms', passed: true, error: null, source: 'assertion', owner: 'Post JSON', elapsed_us: 100 },
      { name: 'echoes name', passed: true, error: null, source: 'script', owner: 'Post JSON', elapsed_us: 400 },
    ],
    snapshot_id: ID.snapshot,
    previous_snapshot_id: null,
    history_id: null,
    source: { type: 'live' },
  } as ResponseView_Serialize;
}

/** The GraphQL artboard's document: the `Countries` query, its cursor after `cap`, and a subscription. */
const GRAPHQL_QUERY = [
  'query Countries($continent: ID!) {',
  '  continent(code: $continent) {',
  '    name',
  '    countries {',
  '      code',
  '      name',
  '      cap',
  '    }',
  '  }',
  '}',
  '',
  'subscription OnPrice { price(symbol: "BTC") { value at } }',
].join('\n');

/** Local time on 13 December 2026, the protocol artboards' day, so every machine shows the same clock. */
const protoAt = (hh: number, mm: number, ss = 0, ms = 0) => new Date(2026, 11, 13, hh, mm, ss, ms).getTime();

/**
 * `data.__schema` of the countries GraphQL endpoint (18 types), as introspection answers it. Fields are
 * written `name(arg: Type): Type` in SDL type syntax.
 */
function graphqlSchema(): GraphqlSchemaInfo {
  const scalars = ['ID', 'String', 'Boolean', 'Float'];
  const objects: Record<string, string[]> = {
    Query: [
      'continent(code: ID!): Continent',
      'continents(filter: ContinentFilterInput): [Continent!]!',
      'countries(filter: CountryFilterInput): [Country!]!',
      'country(code: ID!): Country',
      'language(code: ID!): Language',
      'languages(filter: LanguageFilterInput): [Language!]!',
    ],
    Mutation: ['addCountry(input: AddCountryInput!): Country'],
    Subscription: ['price(symbol: String!): Price'],
    Continent: ['code: ID!', 'countries: [Country!]!', 'name: String!'],
    // The five fields the GraphQL artboard lists.
    Country: ['code: ID!', 'name: String!', 'capital: String', 'currency: String', 'languages: [Language!]!'],
    Language: ['code: ID!', 'name: String!', 'native: String!', 'rtl: Boolean!'],
    State: ['code: String', 'name: String!', 'country: Country!'],
    Subdivision: ['code: ID!', 'name: String!', 'emoji: String'],
    Price: ['symbol: String!', 'value: Float!', 'at: String!'],
  };
  const inputs: Record<string, string[]> = {
    StringQueryOperatorInput: ['eq: String', 'ne: String', 'in: [String!]', 'nin: [String!]', 'regex: String', 'glob: String'],
    ContinentFilterInput: ['code: StringQueryOperatorInput'],
    CountryFilterInput: [
      'code: StringQueryOperatorInput',
      'continent: StringQueryOperatorInput',
      'currency: StringQueryOperatorInput',
      'name: StringQueryOperatorInput',
    ],
    LanguageFilterInput: ['code: StringQueryOperatorInput'],
    AddCountryInput: ['code: ID!', 'name: String!', 'continent: ID!'],
  };
  const kindOf = (name: string) => (scalars.includes(name) ? 'SCALAR' : name in objects ? 'OBJECT' : 'INPUT_OBJECT');
  const ref = (t: string): unknown =>
    t.endsWith('!')
      ? { kind: 'NON_NULL', name: null, ofType: ref(t.slice(0, -1)) }
      : t.startsWith('[')
        ? { kind: 'LIST', name: null, ofType: ref(t.slice(1, -1)) }
        : { kind: kindOf(t), name: t, ofType: null };
  const value = (spec: string) => {
    const [name, type] = spec.split(/:\s(?=[^:]*$)/) as [string, string];
    return { name, description: null, type: ref(type), defaultValue: null, isDeprecated: false, deprecationReason: null };
  };
  const field = (spec: string) => {
    const m = /^(\w+)(?:\((.*)\))?: (.+)$/.exec(spec)!;
    const args = m[2] ? m[2].split(', ').map(value) : [];
    return { name: m[1], description: null, args, type: ref(m[3]!), isDeprecated: false, deprecationReason: null };
  };
  const base = { description: null, fields: null, inputFields: null, interfaces: null, enumValues: null, possibleTypes: null };
  const types = [
    ...Object.entries(objects).map(([name, fields]) => ({ ...base, kind: 'OBJECT', name, fields: fields.map(field), interfaces: [] })),
    ...Object.entries(inputs).map(([name, fields]) => ({ ...base, kind: 'INPUT_OBJECT', name, inputFields: fields.map(value) })),
    ...scalars.map((name) => ({ ...base, kind: 'SCALAR', name })),
  ];
  const schema = { queryType: { name: 'Query' }, mutationType: { name: 'Mutation' }, subscriptionType: { name: 'Subscription' }, types, directives: [] };
  return { fetched_unix_ms: protoAt(23, 1), type_count: types.length, schema_json: JSON.stringify(schema) };
}

/** The 48 Asian countries the `Countries` query answers with, Vietnam and Japan first as the artboard shows. */
const ASIA = [
  ['VN', 'Vietnam'],
  ['JP', 'Japan'],
  ['AE', 'United Arab Emirates'],
  ['AF', 'Afghanistan'],
  ['AM', 'Armenia'],
  ['AZ', 'Azerbaijan'],
  ['BD', 'Bangladesh'],
  ['BH', 'Bahrain'],
  ['BN', 'Brunei'],
  ['BT', 'Bhutan'],
  ['CN', 'China'],
  ['CY', 'Cyprus'],
  ['GE', 'Georgia'],
  ['HK', 'Hong Kong'],
  ['ID', 'Indonesia'],
  ['IL', 'Israel'],
  ['IN', 'India'],
  ['IQ', 'Iraq'],
  ['IR', 'Iran'],
  ['JO', 'Jordan'],
  ['KG', 'Kyrgyzstan'],
  ['KH', 'Cambodia'],
  ['KP', 'North Korea'],
  ['KR', 'South Korea'],
  ['KW', 'Kuwait'],
  ['KZ', 'Kazakhstan'],
  ['LA', 'Laos'],
  ['LB', 'Lebanon'],
  ['LK', 'Sri Lanka'],
  ['MM', 'Myanmar [Burma]'],
  ['MN', 'Mongolia'],
  ['MV', 'Maldives'],
  ['MY', 'Malaysia'],
  ['NP', 'Nepal'],
  ['OM', 'Oman'],
  ['PH', 'Philippines'],
  ['PK', 'Pakistan'],
  ['QA', 'Qatar'],
  ['SA', 'Saudi Arabia'],
  ['SG', 'Singapore'],
  ['SY', 'Syria'],
  ['TH', 'Thailand'],
  ['TJ', 'Tajikistan'],
  ['TM', 'Turkmenistan'],
  ['TR', 'Turkey'],
  ['TW', 'Taiwan'],
  ['UZ', 'Uzbekistan'],
  ['YE', 'Yemen'],
] as const;

/** What the countries endpoint answers `Countries` with ({"continent": "AS"}): 200 in 96 ms. */
function graphqlResponse(base: ResponseView_Serialize): { view: ResponseView_Serialize; body: string } {
  const body = JSON.stringify({ data: { continent: { name: 'Asia', countries: ASIA.map(([code, name]) => ({ code, name })) } } }, null, 2);
  const len = new TextEncoder().encode(body).length;
  const host = 'countries.trevorblades.com';
  const view: ResponseView_Serialize = {
    ...base,
    url: `https://${host}/graphql`,
    headers: [
      ['content-type', 'application/graphql-response+json; charset=utf-8'],
      ['content-length', String(len)],
      ['date', 'Sun, 13 Dec 2026 16:11:02 GMT'],
      ['server', 'cloudflare'],
      ['access-control-allow-origin', '*'],
      ['cache-control', 'no-store'],
    ],
    cookies: [],
    size: { headers: 236, wire: len, body: len },
    timing: { dns: 4_000, connect: 11_000, tls: 19_000, ttfb: 52_000, download: 10_000, total: 96_000 },
    redirects: [],
    sent: { ...base.sent, url: `https://${host}/graphql` },
    body: { len, mime: 'application/graphql-response+json', is_text: true, wire_len: null },
    tests: [],
  } as ResponseView_Serialize;
  return { view, body };
}

/** The Realtime artboard's log of `Chat stream`, oldest first, with the sizes it shows (the `history` reply is 1.8 KB). */
function sessionLog(): SessionMessage_Serialize[] {
  const size = (text: string) => new TextEncoder().encode(text).length;
  const row = (
    seq: number,
    dir: SessionMessage_Serialize['dir'],
    at: number,
    kind: SessionMessage_Serialize['kind'],
    preview: string,
    bytes = size(preview),
  ) => ({
    seq,
    dir,
    at_unix_us: at * 1000,
    kind,
    preview,
    size: bytes,
    sse_event: null,
    sse_id: null,
  });
  return [
    // The engine's open row carries the agreed subprotocol.
    row(1, 'info', protoAt(23, 11, 2, 114), 'open', 'chat.v2', 0),
    row(2, 'sent', protoAt(23, 11, 2, 301), 'text', '{"type":"join","room":"ops"}'),
    row(3, 'received', protoAt(23, 11, 2, 355), 'text', '{"type":"history","count":20}', 1_843),
    row(4, 'received', protoAt(23, 13, 47, 20), 'text', '{"type":"msg","from":"an","text":"deploy xong chưa?"}', 58),
    row(5, 'received', protoAt(23, 14, 10, 881), 'text', '{"type":"msg","from":"bot","text":"build #412 passed"}', 61),
    row(6, 'sent', protoAt(23, 14, 30, 4), 'text', '{"type":"ping"}'),
    row(7, 'received', protoAt(23, 14, 30, 62), 'text', '{"type":"pong"}'),
  ];
}

const logRow = (
  seq: number,
  dir: SessionMessage_Serialize['dir'],
  at: number,
  kind: SessionMessage_Serialize['kind'],
  preview: string,
  rpc?: SessionMessage_Serialize['rpc'],
): SessionMessage_Serialize => ({
  seq,
  dir,
  at_unix_us: at * 1000,
  kind,
  preview,
  size: new TextEncoder().encode(preview).length,
  sse_event: null,
  sse_id: null,
  ...(rpc ? { rpc } : {}),
});

/** `Notifications` on `/admin` as sid `s-1`: `join` emitted with ack 1, its ack, then a `notify`. */
function sioLog(): SessionMessage_Serialize[] {
  return [
    { ...logRow(1, 'info', protoAt(23, 14, 2, 120), 'open', 's-1'), event: '/admin' },
    { ...logRow(2, 'sent', protoAt(23, 14, 3, 410), 'event', '["ops"]'), event: 'join', ack_id: 1 },
    { ...logRow(3, 'received', protoAt(23, 14, 3, 452), 'ack', '["ok","ops"]'), ack_id: 1 },
    { ...logRow(4, 'received', protoAt(23, 14, 9, 7), 'event', '[{"room":"ops","n":1}]'), event: 'notify' },
  ];
}

/**
 * `Sensors` on MQTT 5: CONNECT and its CONNACK, `sensors/#` subscribed at QoS 1 (packet 1) and granted, the
 * retained `sensors/temp` reading, then `on` published retained to `sensors/led` at QoS 1 (packet 2) and acked.
 */
function mqttLog(): SessionMessage_Serialize[] {
  return [
    { ...logRow(1, 'sent', protoAt(23, 14, 20, 105), 'event', '{"client_id":"sendrook-1","clean_start":true,"keep_alive":60}'), event: 'CONNECT' },
    { ...logRow(2, 'received', protoAt(23, 14, 20, 161), 'open', '{"version":"5","session_present":false}'), event: 'CONNACK' },
    { ...logRow(3, 'sent', protoAt(23, 14, 20, 170), 'event', '[{"filter":"sensors/#","qos":1}]'), event: 'SUBSCRIBE', packet_id: 1 },
    { ...logRow(4, 'received', protoAt(23, 14, 20, 214), 'ack', '[1]'), event: 'SUBACK', packet_id: 1 },
    { ...logRow(5, 'received', protoAt(23, 14, 20, 220), 'text', '21.5'), event: 'PUBLISH', topic: 'sensors/temp', qos: 1, retain: true },
    { ...logRow(6, 'sent', protoAt(23, 14, 41, 3), 'text', 'on'), event: 'PUBLISH', topic: 'sensors/led', qos: 1, retain: true, packet_id: 2 },
    { ...logRow(7, 'received', protoAt(23, 14, 41, 49), 'ack', ''), event: 'PUBACK', packet_id: 2 },
  ];
}

/** The SOAPAction of `ConvertCurrency`. */
const SOAP_ACTION = 'http://cv.local/currency/ConvertCurrency';

/** The SOAP 1.1 envelope of `ConvertCurrency`: 10 USD to EUR. */
const SOAP_ENVELOPE = [
  '<?xml version="1.0" encoding="utf-8"?>',
  '<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/" xmlns:cur="http://cv.local/currency">',
  '  <soap:Body>',
  '    <cur:ConvertCurrency>',
  '      <cur:from>USD</cur:from>',
  '      <cur:to>EUR</cur:to>',
  '      <cur:amount>10</cur:amount>',
  '    </cur:ConvertCurrency>',
  '  </soap:Body>',
  '</soap:Envelope>',
].join('\n');

/** `CurrencyConverter`: service `CurrencyConverter` with a SOAP 1.1 and a SOAP 1.2 port, each converting
 *  and listing currencies; the endpoint answers `ConvertCurrency` with 9.2 in 138 ms. */
function soapSample(base: ResponseView_Serialize): FixtureData['protocols']['soap'] {
  const host = 'soap.cv.local';
  const address = `http://${host}/currency.asmx`;
  const op = (name: string) => ({ name, action: `http://cv.local/currency/${name}`, style: 'document' as const, input: `{http://cv.local/currency}${name}` });
  const port = (name: string, version: 'soap11' | 'soap12') => ({ name, version, address, operations: [op('ConvertCurrency'), op('ListCurrencies')] });
  const body = [
    '<?xml version="1.0" encoding="utf-8"?>',
    '<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">',
    '  <soap:Body>',
    '    <ConvertCurrencyResponse xmlns="http://cv.local/currency">',
    '      <ConvertCurrencyResult>9.2</ConvertCurrencyResult>',
    '    </ConvertCurrencyResponse>',
    '  </soap:Body>',
    '</soap:Envelope>',
  ].join('\n');
  const len = new TextEncoder().encode(body).length;
  const response = {
    ...base,
    url: address,
    headers: [
      ['content-type', 'text/xml; charset=utf-8'],
      ['content-length', String(len)],
      ['date', 'Sun, 13 Dec 2026 16:15:02 GMT'],
      ['server', 'Microsoft-IIS/10.0'],
      ['cache-control', 'private'],
    ],
    cookies: [],
    size: { headers: 168, wire: len, body: len },
    timing: { dns: 3_000, connect: 9_000, tls: 0, ttfb: 121_000, download: 5_000, total: 138_000 },
    redirects: [],
    tls: null,
    sent: { ...base.sent, url: address },
    body: { len, mime: 'text/xml', is_text: true, wire_len: null },
    tests: [],
  } as ResponseView_Serialize;
  return {
    services: {
      fetched_unix_ms: protoAt(23, 14, 50),
      services: [{ name: 'CurrencyConverter', ports: [port('CurrencyConverterSoap', 'soap11'), port('CurrencyConverterSoap12', 'soap12')] }],
    },
    envelope: SOAP_ENVELOPE,
    response,
    body,
  };
}

/** `OnPrice` over graphql-transport-ws: three `next` messages of operation `1`, a second apart. */
function subscribeLog(): SessionMessage_Serialize[] {
  return [101, 102, 103].map((value, i) => ({
    ...logRow(i + 1, 'received', protoAt(23, 16, 1 + i, 30), 'data', `{"data":{"price":{"value":${value},"at":"t${i + 1}"}}}`),
    event: 'next',
    op_id: '1',
  }));
}

/** The Grpc artboard: `helloworld.Greeter` (reflection) and `grpc.health.v1.Health`, three replies 402, 400 and 398 ms apart, `OK`. */
function grpcSample(): FixtureData['protocols']['grpc'] {
  const method = (service: string, name: string, kind: 'unary' | 'server' | 'client' | 'bidi', input: string, output: string) => ({
    name,
    path: `${service}/${name}`,
    kind,
    input,
    output,
  });
  const greeter = 'helloworld.Greeter';
  const health = 'grpc.health.v1.Health';
  const start = protoAt(23, 20, 4, 0);
  let at = start;
  const log = [402, 400, 398].map((ms, i) => {
    at += ms;
    return logRow(i + 1, 'received', at, 'data', `{"message":"Hello Sendrook (${i + 1})"}`);
  });
  return {
    services: {
      fetched_unix_ms: protoAt(23, 20, 1),
      // In the artboard's order (Greeter open above the folded Health), not the engine's by-name order.
      services: [
        {
          name: greeter,
          methods: [
            method(greeter, 'SayHello', 'unary', 'helloworld.HelloRequest', 'helloworld.HelloReply'),
            method(greeter, 'SayHelloStream', 'server', 'helloworld.HelloRequest', 'helloworld.HelloReply'),
            method(greeter, 'Chat', 'bidi', 'helloworld.HelloRequest', 'helloworld.HelloReply'),
          ],
        },
        {
          name: health,
          methods: [
            method(health, 'Check', 'unary', 'grpc.health.v1.HealthCheckRequest', 'grpc.health.v1.HealthCheckResponse'),
            method(health, 'Watch', 'server', 'grpc.health.v1.HealthCheckRequest', 'grpc.health.v1.HealthCheckResponse'),
          ],
        },
      ],
    },
    log,
    // 1.2 s after the call opened (`start`), as the artboard's status line reads.
    status: { code: 0, name: 'OK', message: '', trailers: [['grpc-status', '0']], details_json: null, at_unix_us: (start + 1200) * 1000 },
  };
}

/** The McpClient artboard: `files-mcp` over stdio, its tools, resources and prompts, five JSON-RPC lines and the `search_files` result. */
function mcpSample(): FixtureData['protocols']['mcp'] {
  const entry = (name: string, description: string, schema: object | null, more: Partial<McpEntry_Serialize> = {}): McpEntry_Serialize => ({
    name,
    title: null,
    description,
    schema_json: schema ? JSON.stringify(schema) : null,
    uri: null,
    mime_type: null,
    destructive: false,
    read_only: false,
    ...more,
  });
  const path = { type: 'object', properties: { path: { type: 'string' } }, required: ['path'] };
  const resource = (name: string, uri: string, mime: string) => entry(name, uri, null, { uri, mime_type: mime });
  const result = '{\n  "content": [\n    {\n      "type": "text",\n      "text": "environments/dev.env.yaml\\nenvironments/prod.env.yaml"\n    }\n  ],\n  "isError": false\n}';
  const start = protoAt(23, 22, 10, 0);
  const rpc = (method: string | null, id: string, elapsed: number | null) => ({ method, id, elapsed_ms: elapsed, error_code: null });
  return {
    server: {
      era: 'modern',
      protocol_version: '2025-06-18',
      name: 'files-mcp',
      version: '1.0.0',
      tools: true,
      resources: true,
      prompts: true,
      instructions: null,
    },
    entries: {
      tool: [
        entry('read_file', 'Read a file under root', path, { read_only: true }),
        entry('search_files', 'Find files by glob and text', {
          type: 'object',
          properties: { pattern: { type: 'string' }, contains: { type: 'string' }, limit: { type: 'integer', default: 20 } },
          required: ['pattern'],
        }),
        entry(
          'write_file',
          'Asks before writing',
          { type: 'object', properties: { path: { type: 'string' }, content: { type: 'string' } }, required: ['path', 'content'] },
          { destructive: true },
        ),
        entry('list_dir', 'List a directory', path),
      ],
      resource: [
        resource('README', 'file:///fixtures/README.md', 'text/markdown'),
        resource('dev.env.yaml', 'file:///fixtures/environments/dev.env.yaml', 'application/yaml'),
        resource('prod.env.yaml', 'file:///fixtures/environments/prod.env.yaml', 'application/yaml'),
      ],
      prompt: [
        entry('summarize_file', 'Summarize a file under root', path),
        entry('find_config', 'Find where a setting is defined', { type: 'object', properties: { key: { type: 'string' } }, required: ['key'] }),
      ],
    },
    log: [
      logRow(1, 'sent', start, 'rpc', '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}', rpc('initialize', '1', null)),
      logRow(2, 'received', start + 84, 'rpc', '{"jsonrpc":"2.0","id":1,"result":{"serverInfo":{"name":"files-mcp","version":"1.0.0"}}}', rpc(null, '1', 84)),
      logRow(3, 'sent', start + 90, 'rpc', '{"jsonrpc":"2.0","id":2,"method":"tools/list"}', rpc('tools/list', '2', null)),
      logRow(
        4,
        'sent',
        start + 2_400,
        'rpc',
        '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"search_files","arguments":{"pattern":"**/*.yaml","contains":"baseUrl","limit":5}}}',
        rpc('tools/call', '3', null),
      ),
      logRow(5, 'received', start + 2_431, 'rpc', `{"jsonrpc":"2.0","id":3,"result":${JSON.stringify(JSON.parse(result))}}`, rpc(null, '3', 31)),
    ],
    result: { result_json: result, is_error: false, input_required: false, elapsed_ms: 31 },
  };
}

/** The MCP server's workspace folder in the server screens. */
const MCP_WORKSPACE = '/Users/me/Projects/payments-api';
/** A fixed moment of the first sample row; each next row follows seven seconds later. */
const MCP_AT_MS = Date.UTC(2026, 11, 18, 7, 2, 5);

/** Recent tool calls of the MCP server: every outcome, a long request name, one call without a workspace. */
export function mcpActivityRows(): McpActivity_Serialize[] {
  const row = (seq: number, client: string, tool: string, rest: Partial<McpActivity_Serialize>): McpActivity_Serialize => ({
    seq,
    at_ms: MCP_AT_MS + seq * 7000,
    client,
    tool,
    workspace: MCP_WORKSPACE,
    request: null,
    outcome: 'ok',
    code: null,
    status: null,
    elapsed_ms: 3,
    in_app: false,
    ...rest,
  });
  return [
    row(1, 'Claude Desktop', 'list_workspaces', { workspace: null, elapsed_ms: 2 }),
    row(2, 'Claude Desktop', 'list_collections', { elapsed_ms: 11 }),
    row(3, 'Claude Desktop', 'send_request', { request: 'Post JSON', status: 200, elapsed_ms: 182 }),
    row(4, 'Cursor', 'send_request', { request: 'Create user', outcome: 'denied', code: 'mcp_server.permission_denied', elapsed_ms: 4210 }),
    row(5, 'Cursor', 'send_request', {
      request: 'Orders › Create order with every optional field, a nested shipping address and three line items',
      outcome: 'timeout',
      code: 'mcp_server.permission_timeout',
      elapsed_ms: 60000,
    }),
    row(6, 'Claude Desktop', 'get_request', { request: 'Delete user', outcome: 'error', code: 'mcp_server.not_found', elapsed_ms: 5 }),
    row(7, 'Claude Desktop', 'send_request', { request: 'Get user', status: 404, elapsed_ms: 96 }),
  ];
}

/** A client asking to send `Post JSON` with unsaved edits, its secret header and token masked in the curl. */
export function mcpAskSample(): McpAsk_Serialize {
  return {
    id: 'ask-fixture-1',
    client: 'Claude Desktop',
    workspace: 'payments-api',
    request_name: 'Post JSON',
    method: 'POST',
    kind: 'http',
    environment: 'Staging',
    snippet: [
      "curl -X POST 'https://staging.payments.example.com/v1/orders?expand=customer,items&api_key=***' \\",
      "  -H 'Content-Type: application/json' \\",
      "  -H 'Authorization: Bearer ***' \\",
      "  -H 'X-Api-Key: ***' \\",
      '  --data-raw \'{"name":"Sendrook","customer_id":"cus_9f2c41","items":[{"sku":"SR-001","qty":2}]}\'',
    ].join('\n'),
    unsaved: true,
    in_app: false,
  };
}

/**
 * Turns `data` into the protocol artboards' window: the sidebar holds `Demo` (Get JSON, Post JSON) and
 * `Protocols`, request `active` is the one open tab, with no unsaved edits, and `Development` defines the
 * protocol hosts (`countriesApi`, `chatHost`, `grpcHost`, `sioHost`, `brokerHost`, `soapHost`). Serve IPC
 * again (`mockIpc`) after it.
 */
export function protocolWindow(data: FixtureData, active: string): void {
  data.environments = {
    ...data.environments,
    environments: data.environments.environments.map((e) =>
      e.id === ID.dev
        ? {
            ...e,
            variables: [
              ...e.variables,
              { key: 'countriesApi', value: 'https://countries.trevorblades.com', enabled: true },
              { key: 'chatHost', value: 'chat.cv.local', enabled: true },
              { key: 'grpcHost', value: 'grpc.cv.local', enabled: true },
              { key: 'sioHost', value: 'sio.cv.local', enabled: true },
              { key: 'brokerHost', value: 'broker.cv.local', enabled: true },
              { key: 'soapHost', value: 'soap.cv.local', enabled: true },
            ],
          }
        : e,
    ),
  };
  const demo: string[] = [ID.getJson, ID.postJson];
  data.tree = {
    ...data.tree,
    nodes: data.tree.nodes
      .filter((n) => n.id === ID.demo || n.id === ID.protocols)
      .map((n) => (n.id === ID.demo ? { ...n, children: n.children.filter((c) => demo.includes(c.id)) } : n)),
  };
  data.tabs = [{ id: active, pinned: false }];
  data.activeTab = active;
  data.dirty = [];
  // The protocol artboards draw the Git bar but no status letter on `Post JSON`.
  data.git = { ...data.git, items: [] };
}

/** Screens whose artboard draws the main window's Git bar (`main ↑1 · 2 changed`) and its status letters. */
export const MAIN_GIT_SCREENS: readonly string[] = [
  'main',
  'main-dark',
  'auth-types',
  'editor-details',
  'sidebar-ops',
  'sidebar-filter',
  'workspace-switch',
  'new-workspace',
  'onboarding',
  'error-toast',
  'empty-state',
  'shortcut-sheet',
  'palette',
  'cookies',
  'file-conflict',
  'import',
  'drag-drop',
  'code-snippet',
  'prompt-vars',
  'scripts-tests',
  'workspace-trust',
  'graphql',
  'realtime',
  'grpc',
  'mcp',
];

const gitFile = (path: string, state: GitFile_Serialize['state'], staged: boolean, item: string | null = null): GitFile_Serialize => ({
  path,
  from: null,
  state,
  staged,
  unstaged: !staged,
  item,
});

const POST_JSON_FILE = 'demo/post-json.req.yaml';
const CREATE_USER_FILE = 'users-api/create-user.req.yaml';
/** The conflicted request of the Git artboard. */
export const GIT_CONFLICT_FILE = 'orders/create-order.req.yaml';

/** The `Main.dc.html` status: `main` one commit ahead, `Post JSON` modified and `Create user` new, both staged. */
export function mainGitStatus(): GitStatus_Serialize {
  return {
    available: true,
    repo: { branch: 'main', head: '9de62d2', upstream: 'origin/main', ahead: 1, behind: 0, merging: null },
    files: [gitFile(POST_JSON_FILE, 'modified', true, ID.postJson), gitFile(CREATE_USER_FILE, 'new', true, ID.create)],
    items: [
      { id: ID.postJson, mark: 'modified' },
      { id: ID.create, mark: 'new' },
    ],
  };
}

/** The Git artboard's status on `feature/orders-v2` (↑1 ↓2): with `merging`, the pull of two commits from origin
 *  stopped on the `create-order` conflict; without it, only the four changes. */
export function gitWindowStatus(merging: boolean): GitStatus_Serialize {
  const files = [
    gitFile(POST_JSON_FILE, 'modified', true),
    gitFile('environments/dev.env.yaml', 'modified', false),
    gitFile('legacy/old-login.req.yaml', 'deleted', false),
    ...(merging ? [gitFile(GIT_CONFLICT_FILE, 'conflicted', false)] : []),
    gitFile(CREATE_USER_FILE, 'new', true),
  ];
  return {
    available: true,
    repo: {
      branch: 'feature/orders-v2',
      head: '9de62d2',
      upstream: 'origin/main',
      ahead: 1,
      behind: 2,
      merging: merging ? { theirs: 'origin/main', remote: 'origin', commits: 2 } : null,
    },
    files,
    items: [],
  };
}

const HOUR_MS = 3_600_000;

/**
 * The Git window's commands for the Git artboard: its status, the branches `feature/orders-v2` (current),
 * `main` and `release/1.4`, the four fields of the `create-order` conflict, a two-hunk diff of `Post JSON`
 * and the three recent commits, aged 2 h, 5 h and 1 d whenever they are read.
 */
export function gitWindowHandlers(merging: boolean): FixtureHandlers {
  const conflict: GitConflict_Serialize = {
    path: GIT_CONFLICT_FILE,
    item: null,
    base: null,
    ours: null,
    theirs: null,
    fields: [
      { key: 'url', ours: '{{baseUrl}}/v2/orders', theirs: '{{baseUrl}}/orders' },
      { key: 'headers.Idempotency-Key', ours: '{{$uuid}}', theirs: null },
      { key: 'body.currency', ours: '"VND"', theirs: '"USD"' },
      { key: 'settings.timeout', ours: null, theirs: '5000' },
    ],
    ours_text: null,
    theirs_text: null,
  };
  const branches: GitBranch_Serialize[] = [
    { name: 'feature/orders-v2', current: true, upstream: 'origin/main', ahead: 1, behind: 2 },
    { name: 'main', current: false, upstream: 'origin/main', ahead: 0, behind: 0 },
    { name: 'release/1.4', current: false, upstream: null, ahead: 0, behind: 0 },
  ];
  const diff = (path: string, staged: boolean): GitDiff => ({
    path,
    staged,
    binary: false,
    text: [
      '@@ -1,5 +1,5 @@',
      ' name: Post JSON',
      ' method: POST',
      '-url: "{{baseUrl}}/anything"',
      '+url: "{{baseUrl}}/post"',
      ' headers:',
      '   - key: Content-Type',
      '@@ -12,6 +12,7 @@ body:',
      '   text: |',
      '     {',
      '       "name": "Sendrook",',
      '-      "kind": "demo"',
      '+      "kind": "demo",',
      '+      "token": "{{token}}"',
      '     }',
      ' settings:',
      '',
    ].join('\n'),
  });
  // Half an hour or half a day past the shown age, so the age stays put however late the list renders.
  const log = (now: number): GitCommit[] => [
    { id: '9de62d2'.padEnd(40, '0'), short: '9de62d2', summary: 'chore: rename staging host', author: 'an', mine: false, time_ms: now - 2.5 * HOUR_MS },
    { id: 'f690551'.padEnd(40, '0'), short: 'f690551', summary: 'feat: orders v2 requests', author: 'Ada', mine: true, time_ms: now - 5.5 * HOUR_MS },
    { id: '5c70b64'.padEnd(40, '0'), short: '5c70b64', summary: 'docs: Users API overview', author: 'minh', mine: false, time_ms: now - 36 * HOUR_MS },
  ];
  return {
    git_status: () => gitWindowStatus(merging),
    git_branches: () => branches,
    git_conflict: () => conflict,
    git_diff: ({ path, staged }: { path: string; staged: boolean }) => diff(path, staged),
    git_log: () => log(Date.now()),
  };
}

/** Unix ms of `hh:mm` on the sample day, in the local time zone so the console shows that time. */
const at = (hh: number, mm: number) => new Date(2026, 11, 9, hh, mm, 0).getTime();

function consoleEntries(res: ResponseView_Serialize): ConsoleEntry_Serialize[] {
  const base = {
    workspace_id: null,
    workspace_name: 'CV',
    tab_id: null,
    warnings: [],
    script_logs: [],
    redacted: true,
    truncated: false,
  };
  const sent = (method: string, url: string) => ({ method, url, version: 'HTTP/1.1', headers: res.sent?.headers ?? [], body_size: 0 });
  const getUrl = `${BASE}/get?page=1`;
  const usersUrl = 'https://api.cv.local/users';
  const loginUrl = `${BASE}/auth/login`;
  return [
    {
      ...base,
      id: '01J0FIXTUREL00000000000003',
      request_id: ID.postJson,
      request_name: 'Post JSON',
      started_unix_ms: at(23, 4),
      elapsed_us: 412_000,
      method: 'POST',
      url: res.url,
      outcome: 'completed',
      sent: res.sent,
      response: {
        status: 200,
        reason: 'OK',
        headers: res.headers,
        size: res.size,
        timing: res.timing,
        body: { text: '{"args": {}, "json": {"name": "Sendrook"}}', original_bytes: res.size.body, truncated: true, omitted: false, redacted: false },
      },
      error: null,
      script_logs: [{ level: 'info', text: 'lastUser = "Sendrook"', elapsed_us: 400 }],
    },
    {
      ...base,
      id: '01J0FIXTUREL00000000000002',
      request_id: ID.getJson,
      request_name: 'Get JSON',
      started_unix_ms: at(23, 3),
      elapsed_us: 188_000,
      method: 'GET',
      url: getUrl,
      outcome: 'completed',
      sent: sent('GET', getUrl),
      response: {
        status: 200,
        reason: 'OK',
        headers: [['content-type', 'application/json']],
        size: { headers: 180, wire: 312, body: 312 },
        timing: { ...res.timing!, ttfb: 120_000, total: 188_000 },
        body: { text: '{"args": {"page": "1"}}', original_bytes: 312, truncated: true, omitted: false, redacted: false },
      },
      error: null,
    },
    {
      ...base,
      id: '01J0FIXTUREL00000000000001',
      request_id: ID.list,
      request_name: 'List users',
      started_unix_ms: at(23, 1),
      elapsed_us: 3_000,
      method: 'GET',
      url: usersUrl,
      outcome: 'failed',
      sent: sent('GET', usersUrl),
      response: null,
      error: { code: 'http.connect', message: 'connection refused', detail: { addr: '127.0.0.1:8080', message: 'connection refused' } },
    },
    {
      ...base,
      id: '01J0FIXTUREL00000000000000',
      request_id: ID.login,
      request_name: 'Đăng nhập',
      started_unix_ms: at(22, 58),
      elapsed_us: 233_000,
      method: 'POST',
      url: loginUrl,
      outcome: 'completed',
      sent: sent('POST', loginUrl),
      response: {
        status: 200,
        reason: 'OK',
        headers: [['content-type', 'application/json']],
        size: { headers: 180, wire: 220, body: 220 },
        timing: { ...res.timing!, ttfb: 210_000, total: 233_000 },
        body: { text: '{"token": "eyJhbGciOiJIUzI1NiJ9", "expires_in": 3600}', original_bytes: 220, truncated: false, omitted: false, redacted: false },
      },
      error: null,
    },
  ] as ConsoleEntry_Serialize[];
}

/** The cloned workspace whose scripts are not trusted. */
const UNTRUSTED = '/Users/demo/Work/payments-api';
/** Recent workspace folders, most recent first; the last one is gone. */
const RECENT = [ROOT_DIR, UNTRUSTED, '/Users/demo/Work/billing', '/Volumes/Backup/legacy-api'];

/** Fresh sample data for `theme` and `lang`; a screen may change its copy freely. */
export function fixtureData(theme: FixtureTheme, lang: FixtureLang): FixtureData {
  const all = requests();
  const body = responseBody();
  const res = response(body);
  const graphql = graphqlResponse(res);
  return {
    root: ROOT_DIR,
    ids: ID,
    requests: all,
    tree: tree(all),
    // The mockup's strip: a pinned Login tab, then Get JSON and Post JSON (Path parameter opens as the preview).
    tabs: [
      { id: ID.login, pinned: true },
      { id: ID.getJson, pinned: false },
      { id: ID.postJson, pinned: false },
    ],
    activeTab: ID.postJson,
    dirty: [ID.postJson],
    recent: [...RECENT],
    settings: {
      language: lang,
      theme: theme === 'dark' ? 'Dark' : 'Light',
      editor_font: null,
      // The mockups' code views are 12 px.
      editor_font_size: 12,
      ui_zoom_pct: 100,
      // The mockup window: the sidebar as the mockup lays it out (240 px plus its flex share) and the
      // request pane a little wider than the response.
      layout: { orientation: 'Vertical', sidebar_visible: true, sidebar_px: 240.547, split_ratio: 0.524819, request_split_ratio: null },
      defaults: { timeout_ms: 0, follow_redirects: true, max_redirects: 10, verify_tls: true },
      ca_cert_path: null,
      display_limit_bytes: 2_097_152,
      allow_outside_workspace: false,
      recent_workspaces: [...RECENT],
      network: { proxy_mode: 'system', proxy_url: null, no_proxy: '', pac_url: null, ca_cert_paths: [], client_certs: [] },
      history: { max_days: 30, max_entries: 5000, max_body_bytes: 1_048_576, per_request: 10 },
      onboarding_seen: true,
      show_welcome: false,
      http: { decompress: true },
      file_change: 'ask',
    } as UserSettings_Serialize,
    environments: {
      environments: [
        {
          id: ID.dev,
          name: 'Development',
          color: 'green',
          variables: [
            { key: 'baseUrl', value: BASE, enabled: true },
            { key: 'accessToken', value: '', enabled: true, secret: true },
            { key: 'userId', value: '42', enabled: true },
            { key: 'otp', value: '', enabled: true, prompt: true, description: 'One-time code from your authenticator' },
            { key: 'timeoutMs', value: '30000', enabled: false },
          ],
        },
        {
          id: ID.staging,
          name: 'Staging',
          color: 'amber',
          variables: [
            { key: 'baseUrl', value: 'https://staging.cv.local', enabled: true },
            { key: 'accessToken', value: '', enabled: true, secret: true },
            { key: 'userId', value: '7', enabled: true },
            { key: 'timeoutMs', value: '30000', enabled: true },
          ],
        },
        {
          id: ID.prod,
          name: 'Production',
          color: 'red',
          variables: [
            { key: 'baseUrl', value: 'https://api.cv.vn', enabled: true },
            { key: 'accessToken', value: '', enabled: true, secret: true },
            { key: 'userId', value: '1', enabled: true },
            { key: 'timeoutMs', value: '10000', enabled: true },
          ],
        },
      ],
      globals: [
        { key: 'authHost', value: 'https://auth.cv.local', enabled: true },
        { key: 'clientSecret', value: '', enabled: true, secret: true },
      ],
      active: ID.dev,
      revision: 1,
    } as EnvironmentSnapshot_Serialize,
    response: res,
    responseBody: body,
    cookies: {
      revision: 1,
      cookies: [
        { domain: HOST, path: '/', name: 'session', value: '***', expires: null, secure: false, http_only: true, same_site: null, host_only: true, persistent: false },
        { domain: `.${HOST}`, path: '/', name: 'theme', value: 'light', expires: '2027-01-07T09:00:00Z', secure: true, http_only: false, same_site: null, host_only: false, persistent: true },
        { domain: 'api.cv.local', path: '/', name: 'csrftoken', value: '***', expires: '2026-12-15T09:00:00Z', secure: true, http_only: false, same_site: 'Lax', host_only: true, persistent: true },
        { domain: 'api.cv.local', path: '/', name: 'locale', value: 'vi-VN', expires: '2027-12-08T09:00:00Z', secure: false, http_only: false, same_site: null, host_only: true, persistent: true },
      ],
    },
    console: consoleEntries(res),
    importPreview: {
      dropped: [`${DOWNLOADS}/team`, `${DOWNLOADS}/auth`, `${DOWNLOADS}/swagger.json`, `${DOWNLOADS}/checkout.har`],
      hovered: ['/Users/ann/Downloads/team.postman_collection.json'],
      preview: importBatch(),
    },
    error: {
      code: 'workspace.path_outside',
      message: 'path is outside the workspace',
      detail: { path: '../secrets/client.p12' },
    },
    history: { now: historyAt(11, 23, 30), entries: historyEntries(), diff: historyDiff() },
    untrusted: {
      path: UNTRUSTED,
      name: 'payments-api',
      trust: { state: 'unknown', origin: 'git', census: { total: 14, collection: true, folders: 1, requests: 11, commands: 0 } },
    },
    git: { available: true, repo: null, files: [], items: [] },
    protocols: {
      now: protoAt(23, 15, 2),
      schema: graphqlSchema(),
      graphqlResponse: graphql.view,
      graphqlBody: graphql.body,
      subprotocol: 'chat.v2',
      log: sessionLog(),
      grpc: grpcSample(),
      mcp: mcpSample(),
      sio: { log: sioLog() },
      mqtt: { log: mqttLog() },
      soap: soapSample(res),
      subscribe: { operation: 'OnPrice', subprotocol: 'graphql-transport-ws', log: subscribeLog() },
    },
  };
}

/** The built-in Sendrook Default in use: both variants empty (the app's own tokens). */
const DEFAULT_THEME: ActiveTheme_Serialize = {
  info: {
    id: 'builtin:sendrook-default',
    name: 'Sendrook Default',
    author: null,
    source: { type: 'builtin' },
    light: true,
    dark: true,
    swatch: { side: '#e6e6ea', main: '#ffffff' },
  },
  def: { schema: 'sendrook.theme/1', name: 'Sendrook Default', light: { colors: {} }, dark: { colors: {} } },
  forced: null,
};

const NORD_THEME: ThemeInfo_Serialize = {
  id: 'builtin:nord',
  name: 'Nord',
  author: null,
  source: { type: 'builtin' },
  light: false,
  dark: true,
  swatch: { side: '#3b4252', main: '#2e3440' },
};

const NO_GRANTS = { network: false, variables: false, secrets: false };

/** An installed plugin `<id>.wasm` from `~/Downloads`, with `status`, its own grants and what it asks for. */
function installedPlugin(
  manifest: { id: string; name: string; version: string; description: string; provides: PluginProvides_Serialize; permissions: PluginPermissions_Serialize },
  status: PluginStatus,
  grants: PluginInfo_Serialize['requested'],
  requested: PluginInfo_Serialize['requested'],
): PluginInfo_Serialize {
  const file = `${manifest.id}.wasm`;
  return {
    installed: {
      id: manifest.id,
      version: manifest.version,
      sha256: '0'.repeat(64),
      status,
      grants,
      source: `/Users/demo/Downloads/${file}`,
      installed_unix_ms: Date.UTC(2026, 10, 2, 9, 30),
    },
    manifest: { schema: 'sendrook.plugin/1', abi: 1, ...manifest },
    file,
    source_display: `~/Downloads/${file}`,
    requested,
    theme_ids: [],
  };
}

const COGNITO_FIELDS: PluginField_Serialize[] = [
  { key: 'client_id', label: 'Client ID', secret: false },
  { key: 'client_secret', label: 'Client secret', secret: true },
  { key: 'user_pool', label: 'User pool', secret: false, placeholder: 'eu-west-1_AbC123' },
];

/** Cognito Auth as the Extensions artboard shows it; `status` `new` there, `enabled` where its auth type is offered. */
function cognitoPlugin(status: PluginStatus): PluginInfo_Serialize {
  const all = { network: true, variables: true, secrets: true };
  return installedPlugin(
    {
      id: 'cognito-auth',
      name: 'Cognito Auth',
      version: '1.2.0',
      description: 'Adds an auth type that signs in to Amazon Cognito user pools and refreshes the ID token before each request.',
      provides: { auth: [{ type: 'cognito', label: 'Amazon Cognito', fields: COGNITO_FIELDS }] },
      permissions: {
        network: { hosts: ['*.amazoncognito.com', 'cognito-idp.*.amazonaws.com'] },
        variables: { prefix: 'cognito' },
        secrets: { reason: 'Not needed for sign-in with client credentials' },
      },
    },
    status,
    status === 'new' ? NO_GRANTS : { ...all, secrets: false },
    all,
  );
}

/** The plugin catalog: `plugins` in order, the auth types and functions of the enabled ones, the engine limits. */
export function pluginCatalog(plugins: PluginInfo_Serialize[]): PluginCatalog_Serialize {
  const enabled = plugins.filter((p) => p.installed.status === 'enabled');
  return {
    plugins,
    auth_types: enabled.flatMap((p) =>
      (p.manifest.provides.auth ?? []).map((a) => ({
        plugin: p.installed.id,
        plugin_name: p.manifest.name,
        auth_type: a.type,
        label: a.label,
        fields: a.fields,
      })),
    ),
    functions: enabled.flatMap((p) => p.manifest.provides.functions ?? []).sort(),
    limits: { timeout_ms: 5000, memory_bytes: 67108864 },
    warnings: [],
  };
}

/** The Extensions artboard's plugins: Cognito Auth (new), Faker Functions (enabled), Thunder Importer (disabled). */
export function extensionsPlugins(): PluginCatalog_Serialize {
  return pluginCatalog([
    cognitoPlugin('new'),
    installedPlugin(
      {
        id: 'faker',
        name: 'Faker Functions',
        version: '0.4.1',
        description: 'Template functions that make up names and email addresses.',
        provides: { functions: ['faker.name', 'faker.email'] },
        permissions: {},
      },
      'enabled',
      NO_GRANTS,
      NO_GRANTS,
    ),
    installedPlugin(
      {
        id: 'thunder',
        name: 'Thunder Importer',
        version: '1.0.3',
        description: 'Imports Thunder Client collections.',
        provides: { importers: [{ label: 'Thunder Client', extensions: ['.json'] }] },
        permissions: {},
      },
      'disabled',
      NO_GRANTS,
      NO_GRANTS,
    ),
  ]);
}

/** The catalog with Cognito Auth enabled, so the auth editor offers its Amazon Cognito type. */
export function cognitoEnabledPlugins(): PluginCatalog_Serialize {
  return pluginCatalog([cognitoPlugin('enabled')]);
}

/**
 * The Extensions window's data for the Extensions artboard: the plugins Cognito Auth, Faker Functions
 * and Thunder Importer, and the workspace `Shop` with the request template `Paginated GET` and the snippet
 * `Tenant headers` (two headers), with the content each one reads. The themes are the shared Sendrook
 * Default (in use) and Nord of `fixtureIpc`.
 */
export function extensionsHandlers(): FixtureHandlers {
  const list: TemplateList_Serialize = {
    workspace: 'Shop',
    items: [
      {
        path: 'templates/paginated-get.req.yaml',
        name: 'Paginated GET',
        kind: 'request',
        method: 'GET',
        url: '{{baseUrl}}/items?page={{page}}&per_page=50',
        request_kind: 'http',
        headers: 0,
        has_body: false,
        description: null,
      },
      {
        path: 'templates/tenant-headers.snippet.yaml',
        name: 'Tenant headers',
        kind: 'snippet',
        method: null,
        url: null,
        request_kind: null,
        headers: 2,
        has_body: false,
        description: null,
      },
    ],
    warnings: [],
  };
  const content: Record<string, TemplateContent_Serialize> = {
    'templates/paginated-get.req.yaml': {
      kind: 'request',
      request: { id: 'tpl-paginated-get', name: 'Paginated GET', method: 'GET', url: '{{baseUrl}}/items?page={{page}}&per_page=50' },
    },
    'templates/tenant-headers.snippet.yaml': {
      kind: 'snippet',
      snippet: {
        name: 'Tenant headers',
        headers: [
          { key: 'X-Tenant-Id', value: '{{tenant}}' },
          { key: 'X-Request-Source', value: 'sendrook' },
        ],
      },
    },
  };
  return {
    plugin_list: extensionsPlugins,
    template_list: () => list,
    template_read: ({ path }: { path: string }) => {
      const c = content[path];
      if (!c) throw { code: 'request_template.not_found', message: 'no such template', detail: { path } };
      return c;
    },
  };
}

/** Frost, a theme installed earlier from a file. */
const FROST_THEME: ThemeInfo_Serialize = {
  id: 'file:frost',
  name: 'Frost',
  author: 'Ada',
  source: { type: 'file', file: 'frost.sendrook-theme.json' },
  light: true,
  dark: true,
  swatch: { side: '#e2e8f0', main: '#f8fafc' },
};

/** The newer Frost file chosen with Install from File…. */
export const PREVIEW_THEME_FILE = '/Users/demo/Downloads/frost.sendrook-theme.json';

/**
 * The Extensions window with Frost installed after the built-ins; `theme_preview` reads a newer Frost file
 * that would replace it, with a low contrast warning in the light version and an unknown colour in the dark one.
 */
export function extensionsPreviewHandlers(): FixtureHandlers {
  const preview: ThemePreview_Serialize = {
    info: FROST_THEME,
    def: {
      schema: 'sendrook.theme/1',
      name: 'Frost',
      author: 'Ada',
      light: { colors: { accent: '#0369a1', bg: '#f8fafc', 'bg-sidebar': '#e2e8f0', fg: '#0f172a', 'fg-3': '#94a3b8' } },
      dark: { colors: { accent: '#38bdf8', bg: '#0f172a', fg: '#e2e8f0' } },
    },
    warnings: [
      {
        code: 'color_theme.low_contrast',
        args: { variant: 'light', pair: 'fg-3/bg', ratio: '2.5' },
        message: 'Theme light: fg-3/bg contrast is only 2.5:1.',
      },
      {
        code: 'color_theme.unknown_key',
        args: { variant: 'dark', key: 'row-tree' },
        message: 'Theme dark: unknown colour row-tree was ignored.',
      },
    ],
    replaces: FROST_THEME.id,
  };
  return {
    ...extensionsHandlers(),
    theme_list: (): ThemeCatalog_Serialize => ({ themes: [DEFAULT_THEME.info, NORD_THEME, FROST_THEME], active: DEFAULT_THEME, warnings: [] }),
    theme_preview: () => preview,
  };
}

/** The Assistant artboard's provider: Claude with the user's key and one model. */
export function assistantSettings(): AiSettings_Serialize {
  return { provider: 'anthropic', anthropic: { models: ['claude-sonnet-4-5'] } };
}

/** Settings › Assistant on a gateway: bearer key saved, a tenant header, two models, the default idle timeout. */
export function gatewaySettings(): AiSettings_Serialize {
  return {
    provider: 'gateway',
    gateway: {
      base_url: 'https://ai-gateway.example.com',
      auth_scheme: 'bearer',
      custom_headers: { 'X-Tenant': 'team-a' },
      models: ['claude-sonnet-4-5', 'claude-haiku-4-5'],
    },
    stream_idle_timeout_sec: 60,
  };
}

/** The question the Assistant artboard shows asked. */
export const ASSISTANT_QUESTION = 'Write assertions for this response';

/** What the Assistant artboard shows was sent: the request line, its masked credentials, the body and the outcome. */
const ASSISTANT_CONTEXT = [
  'POST https://httpbin.org/post',
  'Authorization: Bearer ***',
  'X-Api-Key: ***',
  '{"name":"Sendrook","email":"team@example.com",…}',
  '→ 200 OK, 1.2 KB body',
].join('\n');

/** The engine's preview of the artboard's question to Claude: two secrets masked in the context. */
export function assistantPreview(): AiPreview_Serialize {
  const body_text = JSON.stringify({
    model: 'claude-sonnet-4-5',
    max_tokens: 4096,
    system: 'You are the Sendrook API assistant.',
    messages: [{ role: 'user', content: `${ASSISTANT_CONTEXT}\n\nQuestion: ${ASSISTANT_QUESTION}` }],
    stream: true,
  });
  return {
    preview_id: 'pv-assistant',
    provider: 'anthropic',
    model: 'claude-sonnet-4-5',
    endpoint: 'https://api.anthropic.com/v1/messages',
    headers: [
      ['x-api-key', '***'],
      ['anthropic-version', '2023-06-01'],
      ['content-type', 'application/json'],
      ['accept', 'text/event-stream'],
    ],
    context_text: ASSISTANT_CONTEXT,
    body_text,
    masked_count: 2,
    bytes: new TextEncoder().encode(body_text).length,
    conversation_id: null,
    round: 0,
    appended_text: '',
  };
}

/** The reply's opening line, as the artboard shows it above the assertions. */
const ASSISTANT_INTRO = 'Here are three checks based on the body you received:';

/** The artboard's three suggested assertions, each passing its dry run on the `Post JSON` response. */
export function assistantResult(): AiResult_Serialize {
  const assertions: AiArtifact_Serialize['assertions'] = [
    { target: { kind: 'status' }, op: 'eq', expected: '200' },
    { target: { kind: 'json_path', path: '$.json.email' }, op: 'matches', expected: '.+@.+' },
    { target: { kind: 'json_path', path: '$.json.roles' }, op: 'contains', expected: '"admin"' },
  ];
  const raw = JSON.stringify(assertions);
  const names = ['Status == 200', '$.json.email matches .+@.+', '$.json.roles contains "admin"'];
  const artifact: AiArtifact_Serialize = {
    kind: 'assertions',
    raw,
    copy_text: raw,
    request: null,
    assertions,
    results: names.map((name) => ({ name, passed: true, error: null, source: 'assertion', owner: 'Post JSON', elapsed_us: 100 })),
    script: null,
    problems: [],
  };
  return {
    text: `${ASSISTANT_INTRO}\n\n\`\`\`sendrook-assertions\n${raw}\n\`\`\``,
    segments: [
      { type: 'text', text: ASSISTANT_INTRO },
      { type: 'artifact', ...artifact },
    ],
    warnings: [],
  };
}

/**
 * The artboard's reply with every verdict the card draws: the status check passes, the email check fails and
 * a response time check the dry run does not evaluate; the reply was cut at the size limit.
 */
export function assistantChecksResult(): AiResult_Serialize {
  const result = assistantResult();
  const [intro, artifact] = result.segments as [AiResult_Serialize['segments'][number], AiArtifact_Serialize & { type: 'artifact' }];
  const fail = { ...artifact.results[1]!, passed: false, error: 'expected $.json.email to match .+@.+' };
  const checks: AiArtifact_Serialize = {
    ...artifact,
    assertions: [artifact.assertions[0]!, artifact.assertions[1]!, { target: { kind: 'response_time' }, op: 'lt', expected: '500' }],
    results: [artifact.results[0]!, fail, null],
  };
  return {
    ...result,
    segments: [intro, { ...checks, type: 'artifact' }],
    warnings: [{ code: 'ai.reply_truncated', message: 'reply truncated at the size limit' }],
  };
}

/**
 * The assistant's commands with a saved key: `ai_prepare` answers the artboard's preview and `ai_send`
 * plays its reply on `ai://<stream>` (the opening line, then the finished `result`) before it returns.
 */
export function assistantHandlers(result: AiResult_Serialize = assistantResult()): FixtureHandlers {
  return {
    ai_key_state: () => true,
    ai_prepare: () => assistantPreview(),
    ai_send: async (a: { streamId: string }) => {
      const events: AiEvent_Serialize[] = [
        { type: 'delta', text: ASSISTANT_INTRO },
        { type: 'done', result },
      ];
      for (const event of events) await emit(`ai://${a.streamId}`, event);
      return null;
    },
  };
}

/** The question of the Agent demo. */
export const AGENT_QUESTION = 'find the login request and try it';

/** The reply that ends the Agent demo. */
const AGENT_REPLY = 'Login returned 200.';

/** The workspace tools the assistant offers the model. */
const AGENT_TOOLS = ['list_workspaces', 'list_collections', 'get_request', 'send_request'].map((name) => ({
  name,
  input_schema: { type: 'object' },
}));

/** What each tool call of the Agent demo returns, as sent back to the model. */
const AGENT_RESULTS = {
  list_collections: JSON.stringify({
    nodes: [
      { id: ID.postJson, name: 'Post JSON', method: 'POST' },
      { id: ID.login, name: 'Login', method: 'POST' },
    ],
  }),
  get_request: JSON.stringify({ name: 'Login', method: 'POST', url: 'https://httpbin.org/auth/login' }),
  send_request: JSON.stringify({ status: 200, body: '{"token":"***"}' }),
} as const;

type AgentTool = keyof typeof AGENT_RESULTS;

/** The tool each round of the Agent demo calls; the round after the last one answers. */
export const AGENT_ROUNDS: readonly AgentTool[] = ['list_collections', 'get_request', 'send_request'];

/** The preview of round `round` (1-based) of the Agent demo: the question, then one tool result per round. */
export function agentPreview(round: number): AiPreview_Serialize {
  const appended = [`\n\nQuestion: ${AGENT_QUESTION}`, ...AGENT_ROUNDS.map((tool) => `${tool}: ${AGENT_RESULTS[tool]}`)];
  const body_text = JSON.stringify({
    model: 'claude-sonnet-4-5',
    max_tokens: 4096,
    system: 'You are the Sendrook API assistant.',
    messages: appended.slice(0, round).map((content) => ({ role: 'user', content: content.trim() })),
    tools: AGENT_TOOLS,
    stream: true,
  });
  return {
    ...assistantPreview(),
    preview_id: `pv-agent-${round}`,
    context_text: '',
    body_text,
    masked_count: 0,
    bytes: new TextEncoder().encode(body_text).length,
    conversation_id: '0123456789abcdef0123456789abcdef',
    round,
    appended_text: appended[round - 1]!,
  };
}

/**
 * The assistant's commands for the Agent demo in workspace `root`: `ai_prepare` answers round 1, and each
 * `ai_send` plays its round on `ai://<stream>`: one tool call and its result, then the next round waiting for
 * Continue; the round after the last tool answers.
 */
export function agentHandlers(root: string): FixtureHandlers {
  return {
    ai_key_state: () => true,
    ai_prepare: () => agentPreview(1),
    ai_send: async (a: { previewId: string; streamId: string }) => {
      const round = Number(a.previewId.replace('pv-agent-', ''));
      const tool = AGENT_ROUNDS[round - 1];
      const callId = `c${round}`;
      const args = tool === 'list_collections' ? { workspace: root } : { workspace: root, request_id: ID.login };
      const events: AiEvent_Serialize[] = tool
        ? [
            { type: 'tool_call', call_id: callId, tool, args: JSON.stringify(args) },
            {
              type: 'tool_result',
              call_id: callId,
              tool,
              outcome: 'ok',
              code: null,
              status: tool === 'send_request' ? 200 : null,
              detail: AGENT_RESULTS[tool],
            },
            { type: 'awaiting_continue', next: agentPreview(round + 1) },
          ]
        : [
            { type: 'delta', text: AGENT_REPLY },
            { type: 'done', result: { text: AGENT_REPLY, segments: [{ type: 'text', text: AGENT_REPLY }], warnings: [] } },
          ];
      for (const event of events) await emit(`ai://${a.streamId}`, event);
      return null;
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
  const draft = (id: string) => ({ request: data.requests[id], dirty: data.dirty.includes(id), conflict: null });
  const openTrust = (state: WorkspaceTrust['state']): WorkspaceTrust => ({
    state,
    origin: 'folder',
    census: { total: 1, collection: false, folders: 0, requests: 1, commands: 0 },
  });
  const lines = () => data.responseBody.split('\n');
  const bytes = () => new TextEncoder().encode(data.responseBody);
  // Timeout from the workspace (no limit), redirects from the Demo collection, TLS checks turned off
  // on the request itself.
  const explain = {
    effective: { timeout_ms: 0, follow_redirects: true, max_redirects: 10, verify_tls: false, proxy: null, client_cert: null, spill_bytes: 10_485_760 },
    sources: {
      timeout_ms: 'Workspace',
      follow_redirects: { Collection: ID.demo },
      max_redirects: { Collection: ID.demo },
      verify_tls: { Request: ID.postJson },
      proxy: 'User',
      client_cert: 'Default',
      spill_bytes: 'Default',
    },
    levels: [
      ['Workspace', 'CV', { timeout_ms: 0 }],
      [{ Collection: ID.demo }, 'Demo', { follow_redirects: true, max_redirects: 10 }],
      [{ Request: ID.postJson }, 'Post JSON', { verify_tls: false }],
    ],
  };
  /** Variables and headers set on each collection. */
  const config: Record<string, { variables: { key: string; value: string; enabled: boolean }[]; headers: { key: string; value: string; enabled: boolean }[] }> = {
    [ID.demo]: { variables: [{ key: 'tenant', value: 'cv', enabled: true }], headers: [{ key: 'X-Tenant', value: 'cv', enabled: true }] },
    [ID.users]: {
      variables: [
        { key: 'usersPath', value: '/users', enabled: true },
        { key: 'pageSize', value: '50', enabled: true },
        { key: 'role', value: 'editor', enabled: true },
      ],
      headers: [],
    },
  };
  /** `collections/<collection>/<request>.req.yaml`, both named in kebab case. */
  const slug = (name: string) => name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
  const itemPath = (id: string) => {
    const parent = collectionOf(id);
    const name = data.requests[id]?.name;
    if (!parent || !name) return `${data.root}/collections/${id}`;
    return `${data.root}/collections/${slug(parent.name)}/${slug(name)}.req.yaml`;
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
    script_logs: e.script_logs,
  });
  const entry = (id: string) => {
    const e = data.console.find((c) => c.id === id);
    if (!e) throw { code: 'engine.console_missing', message: 'no such entry', detail: { id } };
    return e;
  };
  return {
    app_data_dir_notice: () => null,
    app_info: () => ({
      version: '0.1.0',
      system_locale: data.settings.language === 'vi' ? 'vi-VN' : 'en-US',
      settings_path: '/Users/demo/Library/Application Support/Sendrook/settings.json',
      data_dir: '/Users/demo/Library/Application Support/Sendrook',
      startup_ms: 84,
      settings_error: null,
      data_dir_warnings: [],
      history_error: null,
      // The mockups are macOS windows; installFixture paints the window that has no native material here.
      platform: 'macos',
      appearance: null,
      color_theme: DEFAULT_THEME,
    }),
    theme_list: (): ThemeCatalog_Serialize => ({ themes: [DEFAULT_THEME.info, NORD_THEME], active: DEFAULT_THEME, warnings: [] }),
    template_list: (): TemplateList_Serialize => ({ workspace: null, items: [], warnings: [] }),
    plugin_list: (): PluginCatalog_Serialize => ({
      plugins: [],
      auth_types: [],
      functions: [],
      limits: { timeout_ms: 5000, memory_bytes: 67108864 },
      warnings: [],
    }),
    // No assistant key; a screen that prepares or sends overrides these (`assistantHandlers`).
    ai_key_state: () => false,
    ai_prepare: () => {
      throw { code: 'engine.internal', message: 'no assistant in this fixture', detail: {} };
    },
    ai_send: () => {
      throw { code: 'engine.internal', message: 'no assistant in this fixture', detail: {} };
    },
    ai_continue: () => assistantPreview(),
    ai_conversation_end: () => true,
    // The MCP server off with no calls; a screen of the server overrides these.
    mcp_server_status: (): McpServerStatus_Serialize => ({ state: 'off', port: 7731, addr: null, client: null, error: null }),
    mcp_server_activity: (): McpActivity_Serialize[] => [],
    mcp_server_answer: () => null,
    mcp_server_token: () => 'tok_fixture',
    mcp_server_token_reset: () => 'tok_fixture_reset',
    app_reveal_data_dir: () => null,
    // A main window is open behind the settings window, so Cookies › Manage… can reach it.
    window_has_main: () => true,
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
      startup_workspace: settings.show_welcome ? null : (settings.recent_workspaces[0] ?? null),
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
    git_available: () => true,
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
    workspace_dirty: () => data.dirty,
    workspace_relative_path: (a) => String(a.path).replace(`${data.root}/`, ''),
    workspace_file_size: () => 1229,
    item_create: () => [data.activeTab, data.tree],
    item_rename: () => data.tree,
    item_delete: () => ({ undo: 1, tree: data.tree, warnings: [] }),
    item_restore: () => data.tree,
    item_duplicate: () => [data.activeTab, data.tree],
    item_move: () => data.tree,
    item_path: (a) => itemPath(a.id),
    item_reveal: () => null,
    item_description: (a) => ({ id: a.id, description: data.requests[a.id]?.description ?? '' }),
    item_set_description: (a) => ({ id: a.id, description: a.value }),
    item_config_get: (a) => ({ id: a.id, variables: config[a.id]?.variables ?? [], headers: config[a.id]?.headers ?? [], auth: { type: 'inherit' }, revision: env.revision }),
    item_config_set: (a) => ({ id: a.id, variables: a.variables, headers: a.headers, auth: a.auth, revision: env.revision }),
    settings_explain: () => explain,
    settings_set_level: () => explain,
    request_get: (a) => draft(a.id),
    // Kind and method edits apply (a kind switch keeps the other fields, as the engine does), so the
    // pickers show what was picked.
    request_edit: (a) => {
      const edit = a.edit as { Kind?: string; Method?: string } | undefined;
      const patch = { ...(edit?.Kind ? { kind: edit.Kind } : {}), ...(edit?.Method ? { method: edit.Method } : {}) };
      if (data.requests[a.id] && Object.keys(patch).length) data.requests[a.id] = { ...data.requests[a.id], ...patch } as (typeof data.requests)[string];
      return draft(a.id);
    },
    request_save: (a) => draft(a.id),
    request_discard: (a) => draft(a.id),
    request_resolve_conflict: (a) => draft(a.id),
    request_auto_headers: () => [
      { name: 'Host', value: HOST, disabled: false, overridden: false },
      { name: 'User-Agent', value: 'Sendrook/0.1.0', disabled: false, overridden: false },
      { name: 'Content-Length', value: String(data.response.sent?.body_size ?? 0), disabled: false, overridden: false },
    ],
    // The Demo collection sends `X-Tenant: cv` and owns the auth its requests inherit.
    request_inherited_headers: (a) =>
      collectionOf(a.id)?.id === ID.demo
        ? [{ name: 'X-Tenant', value: 'cv', origin: { kind: 'collection', id: ID.demo, name: 'Demo' }, state: 'active' }]
        : [],
    // Protocols signs its requests with a Bearer token; the others have none.
    request_inherited_auth: (a) => {
      const parent = collectionOf(a.id);
      const auth = parent?.id === ID.protocols ? { type: 'bearer', token: '{{accessToken}}' } : { type: 'none' };
      return { auth, owner: parent ? { kind: 'collection', id: parent.id, name: parent.name } : null };
    },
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
    // GraphQL and Realtime: the schema answers from its fetch at 23:01; a screen plays the session's events.
    graphql_schema: () => data.protocols.schema,
    // gRPC and MCP: reflection answers the artboard's services, the server its entries; a screen plays the session's events.
    grpc_services: () => data.protocols.grpc.services,
    grpc_skeleton: () => '{\n  "name": "",\n  "times": 0,\n  "meta": {\n    "trace": "",\n    "tags": [],\n    "level": "LEVEL_UNSPECIFIED"\n  }\n}',
    mcp_list: (a) => data.protocols.mcp.entries[a.kind as McpCallKind] ?? [],
    mcp_call: () => data.protocols.mcp.result,
    // SOAP: the WSDL answers the converter's operations, an operation the envelope it shows.
    soap_operations: () => data.protocols.soap.services,
    soap_envelope: () => data.protocols.soap.envelope,
    session_open: () => null,
    session_end: () => null,
    session_send: () => null,
    session_close: () => null,
    session_clear: () => null,
    session_message: (a) => {
      const own = {
        [ID.sio]: data.protocols.sio.log,
        [ID.mqtt]: data.protocols.mqtt.log,
        [ID.countries]: data.protocols.subscribe.log,
      } as Record<string, SessionMessage_Serialize[]>;
      const row = (own[a.tabId] ?? data.protocols.log).find((m) => m.seq === a.seq);
      if (!row) throw { code: 'session.message_not_found', message: 'no such message', detail: {} };
      return { format: /^[{[]/.test(row.preview) ? 'json' : 'text', data: row.preview, size: row.size, truncated: false };
    },
    // History: a search matches the text anywhere in the stored send (name, URL, headers, preview).
    history_list: (a) => {
      const text = a.query?.text?.toLowerCase() ?? null;
      const entries = data.history.entries
        .filter((e) => (a.query?.request_id ? e.summary.request_id === a.query.request_id : true))
        .filter((e) => !text || JSON.stringify(e).toLowerCase().includes(text))
        .slice(0, a.query?.limit ?? 50)
        .map((e) => e.summary);
      return { entries, next: null, revision: 1 };
    },
    history_get: (a) => data.history.entries.find((e) => e.summary.id === a.id) ?? null,
    history_view: (a) => ({ ...data.response, history_id: a.id, source: { type: 'history', history_id: a.id, truncated: false } }),
    response_diff: (a) => ({ id: a.job, total_lines: data.history.diff.length, bytes: 96, changed_headers: 1 }),
    response_diff_page: (a) => ({
      start: a.start,
      rows: data.history.diff.slice(a.start, a.start + a.count),
      total_rows: data.history.diff.length,
    }),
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
        secret: Boolean(v.secret),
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
    // Every workspace is trusted but the cloned `payments-api`.
    workspace_trust_roots: (a) => (a.roots as string[]).map((root) => root !== data.untrusted.path),
    // The open `CV` workspace is trusted; its one script is the post-response script of `Post JSON`.
    workspace_trust_get: () => openTrust('trusted'),
    workspace_trust_set: (a) => openTrust(a.decision === 'trust' ? 'trusted' : a.decision === 'deny' ? 'denied' : 'unknown'),
    import_preview_paths: () => data.importPreview.preview,
    import_preview_text: () => data.importPreview.preview,
    // No mock servers saved or running; the API Design screens bring their own.
    mock_server_list: () => [],
    mock_list: () => [],
    mock_traffic: () => [],
    // No Git repository unless the screen's artboard draws the Git bar; the Git window screens bring their own status.
    git_status: () => data.git,
    git_branches: () => [],
    git_log: () => [],
  };
}

/** The Import artboard's batch: six sources (Postman collection, environment and globals, a Bruno folder, a Swagger
 *  file, a HAR capture left out by default), 67 requests selected, four secrets, the three source warnings it lists. */
function importBatch(): ImportBatch_Serialize {
  const item = (key: string, kind: ImportItem_Serialize['kind'], name: string, patch: Partial<ImportItem_Serialize> = {}): ImportItem_Serialize => ({
    key, kind, name, rename: null, folders: 0, requests: 0, variables: 0, included_default: true, ...patch,
  });
  const source = (path: string, format: ImportSource_Serialize['format'], items: ImportItem_Serialize[], patch: Partial<ImportSource_Serialize> = {}): ImportSource_Serialize => ({
    path, name: path.split('/').pop() ?? path, files: 1, format, error: null, items, examples: 0, scripts: 0, secrets: 0, warnings: [], ...patch,
  });
  return {
    id: '01J0FIXTUREI00000000000IMP',
    inputs: 4,
    sources: [
      source(`${DOWNLOADS}/team/team.postman_collection.json`, 'postman_collection', [item('k-team', 'collection', 'Team API', { folders: 3, requests: 36 })], {
        scripts: 10,
        examples: 6,
        secrets: 4,
        warnings: [{ code: 'import.auth_unsupported', args: { location: 'Team API / Auth / Refresh token', kind: 'Hawk' }, message: 'Hawk authentication is not supported' }],
      }),
      source(`${DOWNLOADS}/team/dev.postman_environment.json`, 'postman_environment', [item('k-dev', 'environment', 'dev', { rename: 'Development (2)', variables: 2 })], {
        warnings: [{ code: 'import.env_renamed', args: { from: 'dev', to: 'Development (2)' }, message: 'environment dev already exists' }],
      }),
      source(`${DOWNLOADS}/team/globals.postman_globals.json`, 'postman_globals', [item('k-globals', 'globals', 'Globals', { variables: 5 })]),
      source(`${DOWNLOADS}/auth`, 'bruno', [item('k-auth', 'collection', 'Auth', { folders: 2, requests: 12 })], { files: 12, scripts: 4 }),
      source(`${DOWNLOADS}/swagger.json`, 'swagger2', [item('k-pet', 'collection', 'Petstore', { requests: 19 })], {
        warnings: [{ code: 'import.swagger_form_file', args: { location: 'paths./pet/{petId}/uploadImage' }, message: 'formData file field mapped to multipart' }],
      }),
      source(`${DOWNLOADS}/checkout.har`, 'har', [item('k-har', 'collection', 'Browser session', { requests: 143, included_default: false })]),
    ],
    secret_names: ['accessToken', 'clientSecret', 'apiKey', 'dbPassword'],
    warnings: [],
  };
}
