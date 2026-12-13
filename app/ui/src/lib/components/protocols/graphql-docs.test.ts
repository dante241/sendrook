// The docs explorer of a GraphQL request, reached from its editor: nothing is fetched until Load Schema,
// then the caption, browsing by field and type, the breadcrumb, search, Markdown descriptions and the
// field shown from a chosen completion.
//
// Clause → test:
//   AC-22.a no schema yet           ac22_a_*
//   AC-22.b Load and Refetch        ac22_b_*
//   AC-22.c browsing + breadcrumb   ac22_c_*
//   AC-22.d field type opens        ac22_d_*
//   AC-22.e search                  ac22_e_*
//   AC-22.f descriptions            ac22_f_*
//   AC-22.g show in docs            ac22_g_*
//   AC-22.h failed load             ac22_h_*
//   AC-25.e breadcrumb buttons      ac25_e_*

import { acceptCompletion, currentCompletions, startCompletion } from '@codemirror/autocomplete';
import { EditorView } from '@codemirror/view';
import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { bootWorkspace, callCount, calls, envSnapshot, errorInfo, openRequest, request, tr, type Json } from '../../../../tests/acceptance/harness';
import type { GraphqlSchemaInfo } from '../../bindings';
import { executeCommand } from '../../commands';
import { setLang, t } from '../../i18n';
import { notify } from '../../stores/notify';

const id = (s: string) => `01HXGQLDOC${s}`.padEnd(26, '0');
const PROTOCOLS = id('C1');
const COUNTRIES = id('R1');

/** The artboard document of `Countries`. */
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
].join('\n');
const AFTER_CAP = ARTBOARD.indexOf('      cap\n') + '      cap'.length;

const EVIL = '<img src=x onerror=alert(1)>';

const SDL = `
type Query { continent(code: ID!): Continent  countries: [Country!]!  country(code: ID!): Country }
type Mutation { addCountry(code: ID!, name: String!): Country }
type Continent { code: ID!  name: String!  countries: [Country!]! }
type Country {
  code: ID!
  name: String!
  "Capital city, **if any**"
  capital: String
  ${JSON.stringify(EVIL)}
  currency: String
  languages: [Language!]!
}
type Language { code: ID!  name: String }
`;

/** The schema fixture as `graphql_schema` serves it (fetched 23:01 local time, 18 types). */
async function schemaInfo(): Promise<GraphqlSchemaInfo> {
  const { buildSchema, introspectionFromSchema } = await vi.importActual<typeof import('graphql')>('graphql');
  return {
    fetched_unix_ms: new Date(2026, 11, 13, 23, 1).getTime(),
    type_count: 18,
    schema_json: JSON.stringify(introspectionFromSchema(buildSchema(SDL)).__schema),
  };
}

function requests(): Record<string, Json> {
  return {
    [COUNTRIES]: request(COUNTRIES, 'Countries', 'POST', '{{countriesApi}}/graphql', {
      kind: 'graphql',
      body: { type: 'graphql', query: ARTBOARD, variables: '', operation_name: 'Countries' },
    }),
  };
}

const TREE = {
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
      children: [
        { id: COUNTRIES, kind: 'Request', name: 'Countries', method: 'POST', url: '{{countriesApi}}/graphql', request_kind: 'graphql', children: [] },
      ],
    },
  ],
};

/** `graphql_schema` serves the fixture when `info` is given and fails introspection otherwise. */
async function boot(info?: GraphqlSchemaInfo) {
  await bootWorkspace({
    requests: requests(),
    envSnapshot: envSnapshot(),
    handlers: {
      workspace_open: () => ({ tree: TREE, warnings: [] }),
      workspace_tree: () => TREE,
      graphql_schema: () => {
        if (info) return info;
        throw errorInfo('graphql.introspection_failed', { status: '500', message: 'oops' });
      },
    },
  });
  await executeCommand('expand-all');
  await waitFor(() => expect(document.querySelector(`[data-testid="tree-row"][data-id="${COUNTRIES}"]`)).not.toBeNull());
}

const one = (testid: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const all = (testid: string, root: ParentNode = document) => Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`));
const settle = (ms = 150) => new Promise((r) => setTimeout(r, ms));
const textOf = (el: Element | null) => (el?.textContent ?? '').replace(/[\u2068\u2069]/g, '').replace(/\s+/g, ' ').trim();
/** A type reference without its list / non-null marks (`[Language!]!` → `Language`). */
const bare = (s: string) => s.replace(/[[\]!]/g, '').trim();

/** The editor of `Countries`, opened pinned. */
async function editor(): Promise<HTMLElement> {
  await openRequest(COUNTRIES, true);
  return waitFor(() => one('graphql-editor') ?? Promise.reject(new Error('no graphql-editor')));
}

/** The docs explorer: shown beside the editor, or behind its Docs tab when the aside is folded. */
async function docs(): Promise<HTMLElement> {
  const el = await editor();
  await settle();
  if (!one('graphql-docs')) {
    const tab = Array.from(el.querySelectorAll<HTMLElement>('[role="tab"]')).find((x) => textOf(x).startsWith(t('graphql-tab-docs')));
    if (!tab) throw new Error('no Docs tab');
    await fireEvent.click(tab);
  }
  return waitFor(() => one('graphql-docs') ?? Promise.reject(new Error('no graphql-docs')));
}

const docsNow = () => one('graphql-docs') ?? document.body;

/** The clickable element of `testid`: the element itself when it is a button, else the button inside. */
function button(testid: string): HTMLElement {
  const el = one(testid);
  if (!el) throw new Error(`no ${testid}`);
  return el instanceof HTMLButtonElement ? el : (el.querySelector<HTMLElement>('button') ?? el);
}

/** The docs explorer with the fixture schema loaded through Load Schema. */
async function loaded(): Promise<HTMLElement> {
  await boot(await schemaInfo());
  await docs();
  await fireEvent.click(await waitFor(() => button('graphql-docs-load')));
  await waitFor(() => expect(one('graphql-docs-caption')).not.toBeNull());
  return docsNow();
}

/** Field rows shown, by field name (the first word of the row). */
const fieldRows = () => all('graphql-docs-field');
const fieldNames = () => fieldRows().map((r) => textOf(r).split(/[\s(:]/)[0]);

function fieldRow(name: string): HTMLElement {
  const row = fieldRows().find((r) => textOf(r).split(/[\s(:]/)[0] === name);
  if (!row) throw new Error(`no field row ${name} in ${fieldNames().join(', ')}`);
  return row;
}

const clickables = (root: HTMLElement) => [root, ...Array.from(root.querySelectorAll<HTMLElement>('button, a, [role="button"], [role="link"]'))];
const isClickable = (el: HTMLElement) => el.matches('button, a, [role="button"], [role="link"]');

/** Clicks field `name` (its name in the row, or the row itself). */
async function openField(name: string) {
  const row = await waitFor(() => fieldRow(name));
  const target = clickables(row).find((el) => isClickable(el) && textOf(el) === name) ?? row;
  await fireEvent.click(target);
}

/** Clicks type `type` in the row of field `field`. */
async function openTypeOf(field: string, type: string) {
  const row = await waitFor(() => fieldRow(field));
  const target = clickables(row).find((el) => el !== row && isClickable(el) && bare(textOf(el)) === type);
  if (!target) throw new Error(`no clickable ${type} in row ${textOf(row)}`);
  await fireEvent.click(target);
}

/** The breadcrumb as text, crumbs joined by `›`. */
function crumbText(): string {
  const crumbs = all('graphql-docs-crumb');
  if (crumbs.length === 1) return textOf(crumbs[0]);
  return crumbs.map(textOf).join(' › ');
}

const crumbButtons = () => all('graphql-docs-crumb').flatMap((el) => (el instanceof HTMLButtonElement ? [el] : Array.from(el.querySelectorAll<HTMLElement>('button'))));

/** Opens `Query › continent › Continent`. */
async function toContinent() {
  await openField('continent');
  await waitFor(() => expect(crumbText()).toBe('Query › continent › Continent'));
}

/** Opens `Country` through `continent` then `countries`. */
async function toCountry() {
  await toContinent();
  await openField('countries');
  await waitFor(() => expect(fieldNames()).toEqual(['code', 'name', 'capital', 'currency', 'languages']));
}

beforeEach(() => {
  setLang('en');
});

afterEach(() => {
  cleanup();
  setLang('en');
});

describe('no schema yet', () => {
  it('ac22_a_shows_empty_and_load_schema_without_asking_the_engine', async () => {
    await boot(await schemaInfo());
    const el = await docs();
    expect(textOf(el)).toContain(t('graphql-docs-empty'));
    expect(textOf(one('graphql-docs-load', el))).toContain('Load Schema');
    await settle();
    expect(callCount('graphql_schema')).toBe(0);
  });
});

describe('Load and Refetch', () => {
  it('ac22_b_load_asks_once_without_refresh_and_captions_the_time_and_types', async () => {
    await loaded();
    expect(calls('graphql_schema')).toEqual([expect.objectContaining({ id: COUNTRIES, refresh: false })]);
    expect(textOf(one('graphql-docs-caption'))).toBe('Schema loaded 23:01 · 18 types');
    await settle();
    expect(callCount('graphql_schema')).toBe(1);
  });

  it('ac22_b_refetch_asks_with_refresh', async () => {
    await loaded();
    await fireEvent.click(await waitFor(() => button('graphql-docs-refetch')));
    await waitFor(() => expect(callCount('graphql_schema')).toBe(2));
    expect(calls('graphql_schema')[1]).toEqual(expect.objectContaining({ id: COUNTRIES, refresh: true }));
  });
});

describe('browsing', () => {
  it('ac22_c_root_shows_query_and_mutation_and_fields_open_their_types', async () => {
    const el = await loaded();
    await waitFor(() => {
      expect(textOf(el)).toContain('Query');
      expect(textOf(el)).toContain('Mutation');
    });
    await toContinent();
    await waitFor(() => expect(fieldNames()).toEqual(['code', 'name', 'countries']));
    await openField('countries');
    await waitFor(() => expect(fieldNames()).toEqual(['code', 'name', 'capital', 'currency', 'languages']));
    expect(crumbText().endsWith('Country')).toBe(true);
  });

  it('ac22_c_the_query_crumb_goes_back_to_the_root', async () => {
    await loaded();
    await toContinent();
    const query = crumbButtons().find((b) => textOf(b) === 'Query');
    if (!query) throw new Error('no Query crumb button');
    await fireEvent.click(query);
    await waitFor(() => {
      expect(crumbText()).not.toContain('Continent');
      expect(textOf(docsNow())).toContain('Mutation');
      expect(fieldNames()).toContain('continent');
    });
  });

  it('ac22_d_the_type_in_the_languages_row_opens_language', async () => {
    await loaded();
    await toCountry();
    await openTypeOf('languages', 'Language');
    await waitFor(() => expect(fieldNames()).toEqual(['code', 'name']));
    expect(crumbText().endsWith('Language')).toBe(true);
  });
});

describe('search', () => {
  async function search(text: string) {
    const el = one('graphql-docs-search');
    if (!el) throw new Error('no graphql-docs-search');
    const input = el instanceof HTMLInputElement ? el : el.querySelector('input');
    if (!input) throw new Error('graphql-docs-search has no input');
    await fireEvent.input(input, { target: { value: text } });
  }

  it('ac22_e_cap_finds_country_capital_ignoring_case', async () => {
    await loaded();
    await search('CAP');
    await waitFor(() => {
      const text = textOf(docsNow());
      expect(text).toContain('capital');
      expect(text).toContain('Country');
      expect(text).not.toContain('currency');
      expect(text).not.toContain('languages');
    });
  });

  it('ac22_e_zzz_shows_no_results', async () => {
    await loaded();
    await search('zzz');
    await waitFor(() => expect(textOf(docsNow())).toContain(t('graphql-docs-no-results')));
  });
});

describe('descriptions', () => {
  it('ac22_f_markdown_renders_and_event_handlers_are_stripped', async () => {
    await loaded();
    await toCountry();
    const el = docsNow();
    await waitFor(() => {
      const strong = Array.from(el.querySelectorAll('strong')).find((s) => textOf(s) === 'if any');
      expect(strong).toBeDefined();
    });
    expect(el.querySelector('[onerror]')).toBeNull();
    expect(el.querySelector('script')).toBeNull();
  });
});

describe('show in docs', () => {
  it('ac22_g_choosing_the_capital_completion_opens_country_and_marks_capital', async () => {
    await loaded();
    const el = await editor();
    const queryTab = Array.from(el.querySelectorAll<HTMLElement>('[role="tab"]')).find((x) => textOf(x).startsWith(t('graphql-tab-query')));
    if (queryTab && queryTab.getAttribute('aria-selected') !== 'true') await fireEvent.click(queryTab);
    const view = await waitFor(() => {
      const found = Array.from(el.querySelectorAll<HTMLElement>('[contenteditable]'))
        .map((x) => EditorView.findFromDOM(x))
        .find((v) => v?.state.doc.toString() === ARTBOARD);
      if (!found) throw new Error('no query editor');
      return found;
    });
    await settle();
    view.dispatch({ selection: { anchor: AFTER_CAP } });
    startCompletion(view);
    await waitFor(() => expect(currentCompletions(view.state)[0]?.label).toBe('capital'));
    acceptCompletion(view);
    await settle();
    if (!one('graphql-docs')) {
      const tab = Array.from(el.querySelectorAll<HTMLElement>('[role="tab"]')).find((x) => textOf(x).startsWith(t('graphql-tab-docs')));
      if (tab) await fireEvent.click(tab);
    }
    await waitFor(() => {
      expect(fieldNames()).toEqual(['code', 'name', 'capital', 'currency', 'languages']);
      expect(fieldRows().filter((r) => r.getAttribute('aria-current') === 'true').map((r) => textOf(r).split(/[\s(:]/)[0])).toEqual(['capital']);
    });
    expect(crumbText().endsWith('Country')).toBe(true);
  });
});

describe('failed load', () => {
  it('ac22_h_introspection_failed_is_notified_by_code_and_load_stays', async () => {
    await boot();
    await docs();
    await fireEvent.click(await waitFor(() => button('graphql-docs-load')));
    await waitFor(() => expect(get(notify.errors).map((e) => e.error.code)).toContain('graphql.introspection_failed'));
    await waitFor(() => expect(textOf(document.body)).toContain(tr('en', 'graphql-introspection_failed', { status: '500', message: 'oops' })));
    expect(one('graphql-docs-load')).not.toBeNull();
  });
});

describe('keyboard', () => {
  it('ac25_e_breadcrumb_crumbs_are_buttons', async () => {
    await loaded();
    await toContinent();
    const labels = crumbButtons().map(textOf);
    expect(labels).toContain('Query');
    expect(labels).toContain('continent');
  });
});
