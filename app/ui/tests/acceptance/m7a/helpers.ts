// Helpers of the GraphQL / realtime acceptance files: the "Fixture GUI" as a mocked IPC world on top of
// the harness (sidebar `Demo` → Get JSON, Post JSON; `Protocols` → GQL Countries, WS Chat stream, SSE
// Live prices), the schema fixture (18 types) as `GraphqlSchemaInfo`, the 7 log rows of `Chat stream`
// with local-time stamps, `session://<tab>` events, and lookups by `data-testid`, role and Fluent text only.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { EditorView } from '@codemirror/view';
import { choose } from '../../../src/test/picker';
import { expect } from 'vitest';
import {
  arg,
  bootWorkspace,
  byTestId,
  callCount,
  emitEvent,
  envSnapshot,
  environment,
  kv,
  lastCall,
  one,
  openRequest,
  request,
  timing,
  tr,
  userSettings,
  variable,
  type Json,
  type World,
} from '../harness';

export { arg, byTestId, callCount, emitEvent, lastCall, one, openRequest, request, tr, type Json };

// ---------------------------------------------------------------- ids

export const P = {
  demo: '01HXACCEPTM7A00000000DEMO1',
  getJson: '01HXACCEPTM7A0000000GETJSN',
  postJson: '01HXACCEPTM7A000000POSTJSN',
  protocols: '01HXACCEPTM7A0000000PROTOS',
  countries: '01HXACCEPTM7A00000COUNTRYS',
  chat: '01HXACCEPTM7A0000000CHATST',
  prices: '01HXACCEPTM7A000000PRICESS',
  extra: '01HXACCEPTM7A00000000EXTRA',
  env: '01HXACCEPTM7A0000000DEVENV',
  created: '01HXACCEPTM7A0000000NEWREQ',
} as const;

// ---------------------------------------------------------------- fixture GUI

/** The artboard document of `Countries` (12 lines; the cursor goes after `cap`). */
export const COUNTRIES_QUERY = [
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

/** A document with the three operations of the artboard's operation list. */
export const OPERATIONS_QUERY = [
  'query Countries($continent: ID!) { continent(code: $continent) { name } }',
  'query Country($code: ID!) { country(code: $code) { name } }',
  'mutation AddCountry { addCountry(code: "XX", name: "X") { code } }',
].join('\n');

export const VARIABLES = '{"continent": "AS"}';

export function graphqlBody(query = COUNTRIES_QUERY, variables = VARIABLES, operationName: string | null = 'Countries'): Json {
  return { type: 'graphql', query, variables, operation_name: operationName };
}

export const SAVED = [
  { name: 'ping', format: 'json', text: '{"type":"ping"}' },
  { name: 'subscribe', format: 'json', text: '{"type":"subscribe","room":"ops"}' },
  { name: 'unsubscribe', format: 'json', text: '{"type":"unsubscribe","room":"ops"}' },
];

export function protoRequests(): Record<string, Json> {
  return {
    [P.getJson]: request(P.getJson, 'Get JSON', 'GET', '{{countriesApi}}/graphql-html'),
    [P.postJson]: request(P.postJson, 'Post JSON', 'POST', '{{countriesApi}}/echo'),
    [P.countries]: request(P.countries, 'Countries', 'POST', '{{countriesApi}}/graphql', { kind: 'graphql', body: graphqlBody() }),
    [P.chat]: request(P.chat, 'Chat stream', 'GET', 'wss://{{chatHost}}/ws/chat?room=ops', {
      kind: 'websocket',
      headers: [kv('Sec-WebSocket-Protocol', 'chat.v2'), kv('X-Trace', 't1')],
      realtime: { messages: SAVED, ping_interval_s: 30, reconnect: true },
    }),
    [P.prices]: request(P.prices, 'Live prices', 'GET', 'http://{{sseHost}}/sse/prices', { kind: 'sse', realtime: { messages: [] } }),
  };
}

function node(r: Json): Json {
  return { id: r.id, kind: 'Request', name: r.name, method: r.method, url: r.url, request_kind: r.kind ?? 'http', children: [] };
}

const DEMO_IDS: string[] = [P.getJson, P.postJson];

/** `Demo` → HTTP requests; `Protocols` → every other request, in insertion order. */
export function protoTree(requests: Record<string, Json>): Json {
  const all = Object.values(requests);
  return {
    root: '/w/cv',
    name: 'CV',
    read_only: false,
    nodes: [
      { id: P.demo, kind: 'Collection', name: 'Demo', method: null, url: null, request_kind: null, children: all.filter((r) => DEMO_IDS.includes(r.id)).map(node) },
      { id: P.protocols, kind: 'Collection', name: 'Protocols', method: null, url: null, request_kind: null, children: all.filter((r) => !DEMO_IDS.includes(r.id)).map(node) },
    ],
  };
}

// ---------------------------------------------------------------- schema

const named = (name: string): Json => ({ kind: ['ID', 'String', 'Boolean', 'Int', 'Float'].includes(name) ? 'SCALAR' : 'OBJECT', name, ofType: null });
const nonNull = (t: Json): Json => ({ kind: 'NON_NULL', name: null, ofType: t });
const listOf = (t: Json): Json => ({ kind: 'LIST', name: null, ofType: t });
const argOf = (name: string, type: Json): Json => ({ name, description: null, type, defaultValue: null });
const field = (name: string, type: Json, args: Json[] = [], description: string | null = null): Json => ({
  name,
  description,
  args,
  type,
  isDeprecated: false,
  deprecationReason: null,
});
const object = (name: string, fields: Json[], description: string | null = null): Json => ({
  kind: 'OBJECT',
  name,
  description,
  fields,
  inputFields: null,
  interfaces: [],
  enumValues: null,
  possibleTypes: null,
});
const scalar = (name: string): Json => ({ kind: 'SCALAR', name, description: null, fields: null, inputFields: null, interfaces: null, enumValues: null, possibleTypes: null });
const enumeration = (name: string, values: string[]): Json => ({
  kind: 'ENUM',
  name,
  description: null,
  fields: null,
  inputFields: null,
  interfaces: null,
  enumValues: values.map((v) => ({ name: v, description: null, isDeprecated: false, deprecationReason: null })),
  possibleTypes: null,
});

/** `__schema` of the schema fixture (exactly 18 types); `languageDescription` describes type `Language`. */
export function schemaFixture(languageDescription: string | null = null): Json {
  const id = () => nonNull(named('ID'));
  const str = () => nonNull(named('String'));
  const countries = () => nonNull(listOf(nonNull(named('Country'))));
  const nameOnly = (n: string) => object(n, [field('name', named('String'))]);
  return {
    queryType: { name: 'Query' },
    mutationType: { name: 'Mutation' },
    subscriptionType: null,
    types: [
      object('Query', [
        field('continent', named('Continent'), [argOf('code', id())]),
        field('countries', countries()),
        field('country', named('Country'), [argOf('code', id())]),
      ]),
      object('Mutation', [field('addCountry', named('Country'), [argOf('code', id()), argOf('name', str())])]),
      object('Continent', [field('code', id()), field('name', str()), field('countries', countries())]),
      object('Country', [
        field('code', id()),
        field('name', str()),
        field('capital', named('String'), [], 'Capital city, **if any**'),
        field('currency', named('String')),
        field('languages', nonNull(listOf(nonNull(named('Language'))))),
      ]),
      object('Language', [field('code', id()), field('name', named('String'))], languageDescription),
      scalar('ID'),
      scalar('String'),
      scalar('Boolean'),
      scalar('Int'),
      scalar('Float'),
      nameOnly('__Schema'),
      nameOnly('__Type'),
      enumeration('__TypeKind', ['SCALAR', 'OBJECT', 'INTERFACE', 'UNION', 'ENUM', 'INPUT_OBJECT', 'LIST', 'NON_NULL']),
      nameOnly('__Field'),
      nameOnly('__InputValue'),
      nameOnly('__EnumValue'),
      nameOnly('__Directive'),
      enumeration('__DirectiveLocation', ['QUERY', 'MUTATION', 'FIELD']),
    ],
    directives: [],
  };
}

/** Schema loaded at 23:01 local time on 2026-12-13. */
export const FETCHED_MS = new Date(2026, 11, 13, 23, 1).getTime();

export function schemaInfo(languageDescription: string | null = null): Json {
  return { fetched_unix_ms: FETCHED_MS, type_count: 18, schema_json: JSON.stringify(schemaFixture(languageDescription)) };
}

// ---------------------------------------------------------------- session log

/** `at_unix_us` of `hh:mm:ss.ms` on 2026-12-13, local time. */
export const atUs = (hh: number, mm: number, ss: number, ms: number): number => new Date(2026, 11, 13, hh, mm, ss, ms).getTime() * 1000;

export function message(seq: number, dir: 'sent' | 'received' | 'info', kind: string, preview: string, size: number, at: number): Json {
  return { type: 'message', seq, dir, at_unix_us: at, kind, preview, size, sse_event: null, sse_id: null };
}

export const BOT = '{"type":"msg","from":"bot","text":"build #412 passed"}';
export const DEPLOY = '{"type":"msg","from":"an","text":"deploy xong chưa?"}';

/** The 7 rows of the artboard log, in order. */
export function logRows(): Json[] {
  return [
    message(1, 'info', 'open', '', 0, atUs(23, 11, 2, 114)),
    message(2, 'sent', 'text', '{"type":"join","room":"ops"}', 28, atUs(23, 11, 2, 301)),
    message(3, 'received', 'text', '{"type":"history","count":20}', 1800, atUs(23, 11, 2, 355)),
    message(4, 'received', 'text', DEPLOY, 58, atUs(23, 13, 47, 20)),
    message(5, 'received', 'text', BOT, 61, atUs(23, 14, 10, 881)),
    message(6, 'sent', 'text', '{"type":"ping"}', 15, atUs(23, 14, 30, 4)),
    message(7, 'received', 'text', '{"type":"pong"}', 15, atUs(23, 14, 30, 62)),
  ];
}

export const TIMES = ['23:11:02.114', '23:11:02.301', '23:11:02.355', '23:13:47.020', '23:14:10.881', '23:14:30.004', '23:14:30.062'];

export function handshake(subprotocol: string | null = 'chat.v2'): Json {
  return {
    sent: {
      method: 'GET',
      url: 'ws://127.0.0.1:7000/ws/chat?room=ops',
      version: 'HTTP/1.1',
      headers: [{ name: 'Sec-WebSocket-Protocol', value: 'chat.v2', origin: { kind: 'request', id: null, name: null } }],
      body_size: 0,
    },
    status: 101,
    reason: 'Switching Protocols',
    headers: [['Upgrade', 'websocket']],
    timing: timing(),
    tls: null,
    subprotocol,
    warnings: [],
  };
}

// ---------------------------------------------------------------- world

/** The Fixture GUI world: env `Development` active, schema and session commands answered. */
export function protoWorld(patch: Partial<World> = {}, requests: Record<string, Json> = protoRequests()): Partial<World> {
  const tree = () => protoTree(requests);
  const bodies: Record<number, Json> = {};
  for (const r of logRows()) bodies[r.seq] = { format: 'text', data: r.preview, size: r.size, truncated: false };
  return {
    requests,
    settings: userSettings({ onboarding_seen: true }),
    envSnapshot: envSnapshot({
      environments: [
        environment(P.env, 'Development', [
          variable('countriesApi', 'http://127.0.0.1:4000'),
          variable('chatHost', '127.0.0.1:7000'),
          variable('sseHost', '127.0.0.1:7100'),
          variable('continent', 'AS'),
        ]),
      ],
      active: P.env,
      revision: 1,
    }),
    ...patch,
    handlers: {
      workspace_open: () => ({ tree: tree(), warnings: [] }),
      workspace_tree: () => tree(),
      item_create: (a: Json) => {
        const kind = arg(a, 'request_kind') ?? 'http';
        requests[P.created] = request(P.created, a.name, kind === 'graphql' ? 'POST' : 'GET', '', { kind });
        return [P.created, tree()];
      },
      graphql_schema: () => schemaInfo(),
      request_inherited_auth: () => ({ auth: { type: 'none' }, owner: null }),
      session_open: () => null,
      session_send: () => null,
      session_close: () => null,
      session_clear: () => null,
      session_message: (a: Json) => bodies[Number(a.seq)] ?? { format: 'text', data: '', size: 0, truncated: false },
      ...(patch.handlers ?? {}),
    },
  };
}

export async function bootProto(patch: Partial<World> = {}, requests?: Record<string, Json>) {
  const booted = await bootWorkspace(protoWorld(patch, requests));
  recordOrder();
  return booted;
}

// ---------------------------------------------------------------- IPC order

/** Commands and `listen` registrations in call order since `recordOrder` (`listen:<event>` for the latter). */
export const order: string[] = [];

function recordOrder() {
  order.length = 0;
  const internals = (window as Json).__TAURI_INTERNALS__;
  const invoke = internals.invoke;
  internals.invoke = (cmd: string, args: Json, ...rest: unknown[]) => {
    if (cmd === 'plugin:event|listen') order.push(`listen:${args?.event}`);
    else if (!cmd.startsWith('plugin:')) order.push(cmd);
    return invoke(cmd, args, ...rest);
  };
}

// ---------------------------------------------------------------- waiting + DOM

export async function find(testid: string, root: ParentNode = document, timeout = 3000): Promise<HTMLElement> {
  return waitFor(
    () => {
      const el = one(testid, root);
      if (!el) throw new Error(`${testid} not rendered`);
      return el;
    },
    { timeout },
  );
}

export async function settle(ms = 30): Promise<void> {
  await new Promise((r) => setTimeout(r, ms));
}

export function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
}

/** Controls (buttons, radios, tabs, options) under `root` whose own text is `label`. */
export function control(root: ParentNode, label: string): HTMLElement {
  const all = Array.from(root.querySelectorAll<HTMLElement>('button, [role="radio"], [role="tab"], [role="option"], [role="button"], a'));
  const el = all.find((e) => text(e) === label) ?? all.find((e) => text(e).startsWith(label));
  if (!el) throw new Error(`no control "${label}" in ${text(root as Element).slice(0, 200)}`);
  return el;
}

/** Whether a segmented / toggle control is the selected one. */
export function isOn(el: Element): boolean {
  return ['aria-checked', 'aria-pressed', 'aria-selected', 'aria-current'].some((a) => el.getAttribute(a) === 'true');
}

/** The `<select>` of a pop-up (`el` itself or the one inside). */
export function selectIn(el: HTMLElement): HTMLSelectElement {
  const s = el instanceof HTMLSelectElement ? el : el.querySelector('select');
  if (!s) throw new Error(`${el.dataset.testid} has no <select>`);
  return s;
}

export function optionTexts(el: HTMLElement): string[] {
  return Array.from(selectIn(el).options).map((o) => text(o));
}

/** Picks the option whose text is `label` on a native pop-up. */
export async function chooseLabel(el: HTMLElement, label: string): Promise<void> {
  const s = selectIn(el);
  const opt = Array.from(s.options).find((o) => text(o) === label);
  if (!opt) throw new Error(`no option "${label}" in ${optionTexts(el).join(', ')}`);
  s.value = opt.value;
  await fireEvent.change(s, { target: { value: opt.value } });
}

/** Picks `label` on a pop-up (native, or an app list such as the kind picker) or a segmented control. */
export async function pick(el: HTMLElement, label: string): Promise<void> {
  if (el.getAttribute('aria-haspopup') === 'listbox') await choose(el, label);
  else if (el instanceof HTMLSelectElement || el.querySelector('select')) await chooseLabel(el, label);
  else await fireEvent.click(control(el, label));
}

/** The CodeMirror view inside `root`. */
export async function editorIn(root: HTMLElement): Promise<EditorView> {
  const dom = await waitFor(() => {
    const el = root.matches('.cm-editor') ? root : root.querySelector<HTMLElement>('.cm-editor');
    if (!el) throw new Error('no CodeMirror editor');
    return el;
  });
  const view = EditorView.findFromDOM(dom);
  expect(view, 'an EditorView').not.toBeNull();
  return view!;
}

/** Sets the text of an input, textarea or CodeMirror editor under `el`. */
export async function setText(el: HTMLElement, value: string): Promise<void> {
  const field = el.matches('input, textarea') ? (el as HTMLInputElement) : el.querySelector<HTMLInputElement>('input, textarea');
  if (field && !field.closest('.cm-editor')) {
    field.focus();
    await fireEvent.input(field, { target: { value } });
    await fireEvent.change(field, { target: { value } });
    return;
  }
  const view = await editorIn(el);
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: value }, userEvent: 'input.type' });
}

/** Current text of an input, textarea or CodeMirror editor under `el`. */
export function valueOf(el: HTMLElement): string {
  const field = el.matches('input, textarea') ? (el as HTMLInputElement) : el.querySelector<HTMLInputElement>('input, textarea');
  if (field && !field.closest('.cm-editor')) return field.value;
  const dom = el.matches('.cm-editor') ? el : el.querySelector<HTMLElement>('.cm-editor');
  return dom ? (EditorView.findFromDOM(dom)?.state.doc.toString() ?? '') : '';
}

// ---------------------------------------------------------------- realtime flows

export function logRowEls(): HTMLElement[] {
  return byTestId('message-log-row');
}

export async function emitAll(tab: string, events: Json[]): Promise<void> {
  for (const e of events) await emitEvent(`session://${tab}`, e);
  await settle();
}

/** Opens `id` and connects it with `realtime-connect`; returns the tab id `session_open` got. */
export async function connect(id: string, rows: Json[] = [], subprotocol: string | null = 'chat.v2'): Promise<string> {
  await openRequest(id, true);
  const before = callCount('session_open');
  await fireEvent.click(await find('realtime-connect'));
  await waitFor(() => expect(callCount('session_open')).toBe(before + 1));
  const tab = arg(lastCall('session_open'), 'tab_id') as string;
  await emitAll(tab, [{ type: 'open', handshake: handshake(subprotocol) }, ...rows]);
  return tab;
}

/** `Chat stream` connected, with the 7 artboard rows logged. */
export async function chatWithLog(patch: Partial<World> = {}): Promise<string> {
  await bootProto(patch);
  const tab = await connect(P.chat, logRows());
  await waitFor(() => expect(logRowEls()).toHaveLength(7));
  return tab;
}

export function closedEvent(code: number | null, reason: string | null, by: Json = { kind: 'server' }): Json {
  return { type: 'closed', code, reason, by };
}
