// The request pane of a GraphQL request: section tabs, the query editor fed by the loaded schema, the
// operation and kind pop-ups, Run, the subscription hint and the Variables editor.
//
// Clause → test:
//   AC-21.b lazy GraphQL support   ac21_b_* (must stay the first test: it counts module loads)
//   AC-21.a section tabs           ac21_a_*
//   AC-21.c schema completion      ac21_c_* (+ the `loadSchema` / `schemas` store)
//   AC-21.d lint never blocks Run  ac21_d_*
//   AC-21.e operation pop-up       ac21_e_*
//   AC-21.f subscription hint      ac21_f_*
//   AC-21.g Variables editor       ac21_g_*
//   AC-20.g GQL kind pop-up        ac20_g_*
//   AC-25.d Vietnamese             ac25_d_*

import { currentCompletions, startCompletion } from '@codemirror/autocomplete';
import { language } from '@codemirror/language';
import { forceLinting } from '@codemirror/lint';
import { EditorView } from '@codemirror/view';
import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  arg,
  bootWorkspace,
  callCount,
  calls,
  environment,
  envSnapshot,
  errorInfo,
  lastCall,
  openRequest,
  request,
  requestTab,
  tr,
  variable,
  type Json,
} from '../../../../tests/acceptance/harness';
import { choose, faceLabel, listRows, pickerFace } from '../../../test/picker';
import type { GraphqlSchemaInfo } from '../../bindings';
import { executeCommand } from '../../commands';
import { setLang, t } from '../../i18n';
import { loadSchema, schemas } from '../../stores/graphql-schema';

/** How many times each GraphQL module was loaded (its mock factory runs once per load). */
const loads = vi.hoisted(() => ({ graphql: 0, cm6: 0 }));
vi.mock('graphql', async (importOriginal) => {
  loads.graphql += 1;
  return await importOriginal();
});
vi.mock('cm6-graphql', async (importOriginal) => {
  loads.cm6 += 1;
  return await importOriginal();
});

const id = (s: string) => `01HXGQLED${s}`.padEnd(26, '0');
const ENV = id('E1');
const PROTOCOLS = id('C1');
const COUNTRIES = id('R1');
const LOOKUP = id('R2');
const BROKEN = id('R3');
const PLAIN = id('R4');
const JSON_REQ = id('R5');

/** The artboard document of `Countries` (ends with a subscription). */
const ARTBOARD = [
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
const AFTER_CAP = ARTBOARD.indexOf('      cap\n') + '      cap'.length;
const VARIABLES = '{"continent": "{{continent}}"}';

const OPS = [
  'query Countries { countries { code } }',
  'query Country($code: ID!) { country(code: $code) { name } }',
  'mutation AddCountry { addCountry(code: "XX", name: "X") { code } }',
].join('\n');
const OPS_VARIABLES = '{"code": "VN"}';

const BROKEN_QUERY = '{ continent( }';
const PLAIN_QUERY = 'query Countries { countries { code } }';

const SDL = `
type Query { continent(code: ID!): Continent  countries: [Country!]!  country(code: ID!): Country }
type Mutation { addCountry(code: ID!, name: String!): Country }
type Continent { code: ID!  name: String!  countries: [Country!]! }
type Country { code: ID!  name: String!  "Capital city, **if any**" capital: String  currency: String  languages: [Language!]! }
type Language { code: ID!  name: String }
`;

/** The schema fixture as `graphql_schema` serves it; built from the real module so no load is counted. */
async function schemaInfo(): Promise<GraphqlSchemaInfo> {
  const { buildSchema, introspectionFromSchema } = await vi.importActual<typeof import('graphql')>('graphql');
  return {
    fetched_unix_ms: new Date(2026, 11, 13, 23, 1).getTime(),
    type_count: 18,
    schema_json: JSON.stringify(introspectionFromSchema(buildSchema(SDL)).__schema),
  };
}

const gql = (rid: string, name: string, query: string, variables: string, operation_name: string | null): Json =>
  request(rid, name, 'POST', '{{countriesApi}}/graphql', {
    kind: 'graphql',
    body: { type: 'graphql', query, variables, operation_name },
  });

function requests(): Record<string, Json> {
  return {
    [COUNTRIES]: gql(COUNTRIES, 'Countries', ARTBOARD, VARIABLES, 'Countries'),
    [LOOKUP]: gql(LOOKUP, 'Lookup', OPS, OPS_VARIABLES, 'Countries'),
    [BROKEN]: gql(BROKEN, 'Broken', BROKEN_QUERY, '', null),
    [PLAIN]: gql(PLAIN, 'Plain', PLAIN_QUERY, '', 'Countries'),
    [JSON_REQ]: request(JSON_REQ, 'Get JSON', 'POST', '{{countriesApi}}/graphql-html', {
      body: { type: 'raw', lang: 'json', text: VARIABLES },
    }),
  };
}

function leaf(r: Json): Json {
  return { id: r.id, kind: 'Request', name: r.name, method: r.method, url: r.url, request_kind: r.kind ?? 'http', children: [] };
}

function treeOf(reqs: Record<string, Json>): Json {
  return {
    root: '/w',
    name: 'proto-api',
    read_only: false,
    nodes: [
      {
        id: PROTOCOLS,
        kind: 'Collection',
        name: 'Protocols',
        method: null,
        url: null,
        request_kind: null,
        children: [COUNTRIES, LOOKUP, BROKEN, PLAIN, JSON_REQ].map((k) => leaf(reqs[k])),
      },
    ],
  };
}

const TREE = treeOf(requests());

/** No schema is served unless a test passes its own `graphql_schema`. */
async function boot(handlers: Record<string, (a: Json) => unknown> = {}, reqs: Record<string, Json> = requests()) {
  await bootWorkspace({
    requests: reqs,
    envSnapshot: envSnapshot({ environments: [environment(ENV, 'Local', [variable('continent', 'AS')])], active: ENV }),
    handlers: {
      workspace_open: () => ({ tree: TREE, warnings: [] }),
      workspace_tree: () => TREE,
      graphql_schema: () => {
        throw errorInfo('graphql.introspection_failed', { status: '500', message: 'oops' });
      },
      ...handlers,
    },
  });
  await executeCommand('expand-all');
  await waitFor(() => expect(document.querySelector(`[data-testid="tree-row"][data-id="${COUNTRIES}"]`)).not.toBeNull());
}

const one = (testid: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const settle = (ms = 150) => new Promise((r) => setTimeout(r, ms));

/** Opens `rid` pinned and returns its GraphQL editor once shown. */
async function editorOf(rid: string): Promise<HTMLElement> {
  await openRequest(rid, true);
  return waitFor(() => one('graphql-editor') ?? Promise.reject(new Error('no graphql-editor')));
}

const tabsOf = (root: ParentNode) => Array.from(root.querySelectorAll<HTMLElement>('[role="tab"]'));
const textOf = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

/** The code editors under `root`. */
function viewsIn(root: ParentNode): EditorView[] {
  return Array.from(root.querySelectorAll<HTMLElement>('[contenteditable]'))
    .map((el) => EditorView.findFromDOM(el))
    .filter((v): v is EditorView => v !== null);
}

/** The code editor under `root` holding exactly `doc`. */
function viewWith(root: ParentNode, doc: string): Promise<EditorView> {
  return waitFor(() => {
    const view = viewsIn(root).find((v) => v.state.doc.toString() === doc);
    if (!view) throw new Error(`no editor holding ${doc}`);
    return view;
  });
}

/** The class of the outermost mark covering exactly `text` in `view`. */
function markOf(view: EditorView, text: string): string {
  const el = Array.from(view.contentDOM.querySelectorAll<HTMLElement>('span')).find(
    (s) => s.textContent === text && s.parentElement?.textContent !== text,
  );
  return el?.className ?? '';
}

function selectOf(testid: string): HTMLSelectElement {
  const el = one(testid);
  if (!el) throw new Error(`no ${testid}`);
  const select = el instanceof HTMLSelectElement ? el : el.querySelector('select');
  if (!select) throw new Error(`${testid} has no <select>`);
  return select;
}

const optionLabels = (select: HTMLSelectElement) => Array.from(select.options).map((o) => o.textContent?.trim() ?? '');

async function chooseLabel(select: HTMLSelectElement, label: string) {
  const option = Array.from(select.options).find((o) => o.textContent?.trim() === label);
  if (!option) throw new Error(`no option ${label}`);
  select.value = option.value;
  await fireEvent.change(select, { target: { value: option.value } });
}

function editsOf(kind: string): Json[] {
  return (calls('request_edit') as Json[]).filter((a) => a.edit && kind in a.edit);
}

async function openCompletion(view: EditorView) {
  startCompletion(view);
  await waitFor(() => expect(currentCompletions(view.state).length).toBeGreaterThan(0));
}

beforeEach(() => {
  setLang('en');
});

afterEach(() => {
  cleanup();
  setLang('en');
});

describe('lazy GraphQL support', () => {
  it('ac21_b_graphql_modules_load_once_on_the_first_graphql_editor_not_before', async () => {
    await boot();
    await openRequest(JSON_REQ, true);
    await settle();
    expect(loads).toEqual({ graphql: 0, cm6: 0 });

    await editorOf(COUNTRIES);
    await waitFor(() => expect(loads).toEqual({ graphql: 1, cm6: 1 }));
    await openRequest(PLAIN, true);
    await viewWith(one('graphql-editor')!, PLAIN_QUERY);
    await settle();
    expect(loads).toEqual({ graphql: 1, cm6: 1 });
  });
});

describe('section tabs', () => {
  const NAMES = ['Query', 'Variables', 'Headers', 'Auth', 'Scripts', 'Settings', 'Docs'];

  it('ac21_a_countries_shows_the_seven_tabs_and_variables_counts_1', async () => {
    await boot();
    const el = await editorOf(COUNTRIES);
    const tabs = await waitFor(() => {
      const found = tabsOf(el);
      if (found.length !== NAMES.length) throw new Error(`${found.length} tabs`);
      return found;
    });
    tabs.forEach((tab, i) => expect(textOf(tab).startsWith(NAMES[i]), textOf(tab)).toBe(true));
    expect(textOf(tabs[1]).slice('Variables'.length)).toContain('1');
  });

  it('ac21_a_empty_variables_show_no_count', async () => {
    await boot();
    const el = await editorOf(PLAIN);
    const variables = await waitFor(() => tabsOf(el).find((tab) => textOf(tab).startsWith('Variables')) ?? Promise.reject(new Error('no Variables tab')));
    expect(textOf(variables)).not.toMatch(/\d/);
  });
});

describe('schema store and completion', () => {
  it('ac21_c_load_schema_calls_graphql_schema_and_keeps_the_info_by_request_id', async () => {
    const info = await schemaInfo();
    await boot({ graphql_schema: () => info });
    await expect(loadSchema(COUNTRIES, true)).resolves.toEqual(info);
    expect(lastCall('graphql_schema')).toEqual(expect.objectContaining({ id: COUNTRIES, refresh: true }));
    expect(get(schemas)[COUNTRIES]).toEqual({ info });
  });

  it('ac21_c_a_failed_load_keeps_the_error_by_request_id', async () => {
    await boot();
    await expect(loadSchema(LOOKUP, false)).rejects.toEqual(expect.objectContaining({ code: 'graphql.introspection_failed' }));
    expect(lastCall('graphql_schema')).toEqual(expect.objectContaining({ id: LOOKUP, refresh: false }));
    expect(get(schemas)[LOOKUP]).toEqual({ error: expect.objectContaining({ code: 'graphql.introspection_failed' }) });
  });

  it('ac21_c_a_loaded_schema_gives_capital_string_first_in_the_query_editor', async () => {
    const info = await schemaInfo();
    await boot({ graphql_schema: () => info });
    const el = await editorOf(COUNTRIES);
    const view = await viewWith(el, ARTBOARD);
    await loadSchema(COUNTRIES, false);
    await settle();
    view.dispatch({ selection: { anchor: AFTER_CAP } });
    startCompletion(view);
    await waitFor(() => {
      const [first] = currentCompletions(view.state);
      expect(first?.label).toBe('capital');
      expect(first?.detail).toBe('String');
    });
  });

  it('ac21_d_without_a_schema_completion_has_no_schema_field', async () => {
    await boot();
    const el = await editorOf(COUNTRIES);
    const view = await viewWith(el, ARTBOARD);
    view.dispatch({ selection: { anchor: AFTER_CAP } });
    startCompletion(view);
    await settle();
    expect(currentCompletions(view.state).map((c) => c.label)).not.toContain('capital');
  });
});

describe('lint and Run', () => {
  it('ac21_d_a_syntax_error_is_marked_and_run_still_sends', async () => {
    const info = await schemaInfo();
    await boot({ graphql_schema: () => info });
    const el = await editorOf(BROKEN);
    const view = await viewWith(el, BROKEN_QUERY);
    await loadSchema(BROKEN, false);
    await waitFor(() => {
      forceLinting(view);
      expect(el.querySelector('.cm-lintRange-error')).not.toBeNull();
    });
    await fireEvent.click(one('graphql-run', el)!);
    await waitFor(() => expect(callCount('request_send')).toBe(1));
    expect(arg(lastCall('request_send'), 'id')).toBe(BROKEN);
  });

  it('ac21_d_run_sends_the_request_once', async () => {
    await boot();
    const el = await editorOf(COUNTRIES);
    await fireEvent.click(await waitFor(() => one('graphql-run', el) ?? Promise.reject(new Error('no graphql-run'))));
    await waitFor(() => expect(callCount('request_send')).toBe(1));
    await settle();
    expect(callCount('request_send')).toBe(1);
    expect(arg(lastCall('request_send'), 'id')).toBe(COUNTRIES);
  });
});

describe('operation pop-up', () => {
  it('ac21_e_lists_the_operations_of_the_document', async () => {
    await boot();
    await editorOf(LOOKUP);
    await waitFor(() => expect(optionLabels(selectOf('graphql-operation'))).toEqual(['query Countries', 'query Country', 'mutation AddCountry']));
  });

  it('ac21_e_follows_the_document_being_typed', async () => {
    await boot();
    const el = await editorOf(LOOKUP);
    const view = await viewWith(el, OPS);
    view.dispatch({ changes: { from: OPS.length, insert: '\nquery Extra { countries { code } }' } });
    await waitFor(() => expect(optionLabels(selectOf('graphql-operation'))).toContain('query Extra'));
  });

  it('ac21_e_choosing_query_country_edits_the_body_operation_name', async () => {
    await boot();
    await editorOf(LOOKUP);
    await waitFor(() => expect(optionLabels(selectOf('graphql-operation'))).toContain('query Country'));
    await chooseLabel(selectOf('graphql-operation'), 'query Country');
    await waitFor(() =>
      expect(calls('request_edit')).toContainEqual(
        expect.objectContaining({
          id: LOOKUP,
          edit: { Body: { type: 'graphql', query: OPS, variables: OPS_VARIABLES, operation_name: 'Country' } },
        }),
      ),
    );
  });
});

describe('subscription hint', () => {
  it('ac21_f_a_document_with_a_subscription_shows_the_hint', async () => {
    await boot();
    const el = await editorOf(COUNTRIES);
    const hint = await waitFor(() => one('graphql-subscription-hint', el) ?? Promise.reject(new Error('no hint')));
    expect(textOf(hint)).toContain(t('graphql-subscription-hint'));
  });

  it('ac21_f_no_subscription_no_hint_until_one_is_typed', async () => {
    await boot();
    const el = await editorOf(PLAIN);
    const view = await viewWith(el, PLAIN_QUERY);
    await settle();
    expect(one('graphql-subscription-hint', el)).toBeNull();
    view.dispatch({ changes: { from: PLAIN_QUERY.length, insert: '\nsubscription OnPrice { price { value } }' } });
    await waitFor(() => expect(one('graphql-subscription-hint', el)).not.toBeNull());
  });
});

describe('query foot', () => {
  it('shows_the_variables_on_one_line_left_of_the_subscription_hint', async () => {
    await boot();
    const el = await editorOf(COUNTRIES);
    const vars = await waitFor(() => one('graphql-foot-variables', el) ?? Promise.reject(new Error('no variables')));
    expect(textOf(vars)).toBe(t('graphql-foot-variables', { json: VARIABLES }));
    const hint = one('graphql-subscription-hint', el)!;
    expect(vars.parentElement).toBe(hint.parentElement);
    expect(vars.compareDocumentPosition(hint) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it('collapses_multi_line_variables_and_titles_them_whole', async () => {
    const reqs = requests();
    const long = `{\n  "continent": "AS",\n  "note": "${'x'.repeat(300)}"\n}`;
    reqs[PLAIN] = gql(PLAIN, 'Plain', PLAIN_QUERY, long, 'Countries');
    await boot({}, reqs);
    const el = await editorOf(PLAIN);
    const vars = await waitFor(() => one('graphql-foot-variables', el) ?? Promise.reject(new Error('no variables')));
    const line = t('graphql-foot-variables', { json: long.replace(/\s+/g, ' ') });
    expect(textOf(vars)).toBe(line);
    expect(vars.getAttribute('title')).toBe(line);
    expect(one('graphql-subscription-hint', el)).toBeNull();
  });

  it('shows_no_foot_without_variables_or_subscription', async () => {
    await boot();
    const el = await editorOf(BROKEN);
    await settle();
    expect(one('graphql-foot-variables', el)).toBeNull();
    expect(one('graphql-subscription-hint', el)).toBeNull();
  });
});

describe('variables editor', () => {
  it('ac21_g_variables_is_a_json_editor_highlighting_variables_like_the_body_editor', async () => {
    await boot();
    await openRequest(JSON_REQ, true);
    await requestTab('body');
    const body = await viewWith(document, VARIABLES);
    const bodyMark = await waitFor(() => {
      const cls = markOf(body, '{{continent}}');
      if (!cls) throw new Error('body editor marks nothing');
      return cls;
    });

    const el = await editorOf(COUNTRIES);
    const tab = await waitFor(() => tabsOf(el).find((x) => textOf(x).startsWith('Variables')) ?? Promise.reject(new Error('no Variables tab')));
    await fireEvent.click(tab);
    const vars = await viewWith(el, VARIABLES);
    expect(vars.state.facet(language)?.name).toBe('json');
    await waitFor(() => expect(markOf(vars, '{{continent}}')).toBe(bodyMark));
  });
});

describe('GQL kind pop-up', () => {
  // The face reads the short label `GQL`; the list names the nine kinds in full under one header, the
  // current one marked (no methods: those belong to HTTP).
  const KINDS = ['http', 'graphql', 'websocket', 'sse', 'grpc', 'mcp', 'socketio', 'mqtt', 'soap'];
  const kindEdits = () => editsOf('Kind');
  const face = () => waitFor(() => pickerFace('graphql-kind'));

  it('ac20_g_lists_the_nine_kinds', async () => {
    await boot();
    await editorOf(COUNTRIES);
    expect(faceLabel(await face())).toBe('GQL');
    expect(await listRows(await face())).toEqual([
      `# ${t('request-kind-picker-change')}`,
      ...KINDS.map((k) => `${k === 'graphql' ? '✓ ' : ''}${t(`request-kind-${k}`)}`),
    ]);
  });

  it('ac20_g_another_kind_edits_the_kind_and_the_current_kind_does_nothing', async () => {
    await boot();
    await editorOf(COUNTRIES);
    await choose(await face(), t('request-kind-graphql'));
    await settle();
    expect(kindEdits()).toEqual([]);
    await choose(await face(), t('request-kind-websocket'));
    await waitFor(() => expect(kindEdits()).toEqual([expect.objectContaining({ id: COUNTRIES, edit: { Kind: 'websocket' } })]));
  });

  it('picking HTTP switches the request back to HTTP', async () => {
    await boot();
    await editorOf(COUNTRIES);
    await choose(await face(), t('request-kind-http'));
    await waitFor(() => expect(kindEdits()).toEqual([expect.objectContaining({ id: COUNTRIES, edit: { Kind: 'http' } })]));
  });
});

describe('Vietnamese', () => {
  it('ac25_d_tabs_run_and_hint_read_in_vietnamese', async () => {
    await boot();
    setLang('vi');
    const el = await editorOf(COUNTRIES);
    await waitFor(() => {
      const labels = tabsOf(el).map(textOf);
      expect(labels.some((l) => l.startsWith(tr('vi', 'graphql-tab-variables')))).toBe(true);
      expect(labels.some((l) => l.startsWith(tr('vi', 'graphql-tab-docs')))).toBe(true);
    });
    expect(textOf(one('graphql-run', el))).toContain(tr('vi', 'graphql-run'));
    expect(textOf(one('graphql-subscription-hint', el))).toContain(tr('vi', 'graphql-subscription-hint'));
  });
});
