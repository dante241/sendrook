// GraphQL language support of the query editor: completion and lint from a loaded schema, the schema swapped
// on a live editor, and the operations of the document being typed.
//
// Clause → test:
//   AC-21.c schema completion        ac21_c_*
//   AC-21.d no schema / syntax lint  ac21_d_*
//   AC-21.e operations of the doc    ac21_e_*
//   AC-25.e completion keys          ac25_e_*

import {
  completionStatus,
  currentCompletions,
  selectedCompletionIndex,
  startCompletion,
} from '@codemirror/autocomplete';
import { forceLinting } from '@codemirror/lint';
import type { EditorView } from '@codemirror/view';
import { waitFor } from '@testing-library/svelte';
import { buildSchema, introspectionFromSchema } from 'graphql';
import { afterEach, describe, expect, it } from 'vitest';
import type { GraphqlSchemaInfo } from '../bindings';
import { graphqlExtensions, operationsOf, setSchema } from './graphql';
import { createEditor } from './index';

/** The schema fixture of the phase, as `graphql_schema` serves it (`schema_json` = `data.__schema`). */
const SDL = `
type Query {
  continent(code: ID!): Continent
  countries: [Country!]!
  country(code: ID!): Country
}
type Mutation {
  addCountry(code: ID!, name: String!): Country
}
type Continent {
  code: ID!
  name: String!
  countries: [Country!]!
}
type Country {
  code: ID!
  name: String!
  "Capital city, **if any**"
  capital: String
  currency: String
  languages: [Language!]!
}
type Language {
  code: ID!
  name: String
}
`;

const INFO: GraphqlSchemaInfo = {
  fetched_unix_ms: new Date(2026, 11, 13, 23, 1).getTime(),
  type_count: 18,
  schema_json: JSON.stringify(introspectionFromSchema(buildSchema(SDL)).__schema),
};

/** The artboard document: the cursor goes right after `cap`. */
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

const views: EditorView[] = [];

afterEach(() => {
  for (const view of views.splice(0)) view.destroy();
  document.body.innerHTML = '';
});

/** A query editor with the GraphQL extensions (schema `info` if given), cursor at `at`. */
async function editor(doc: string, at: number, info?: GraphqlSchemaInfo): Promise<EditorView> {
  const parent = document.createElement('div');
  document.body.append(parent);
  const ext = await Promise.resolve(info ? graphqlExtensions(info) : graphqlExtensions());
  const view = createEditor({ parent, doc, lang: 'text', extensions: [ext] });
  views.push(view);
  view.dispatch({ selection: { anchor: at } });
  return view;
}

const labels = (view: EditorView) => currentCompletions(view.state).map((c) => c.label);

/** Lets CodeMirror's completion take keys (it ignores them for a moment after opening). */
const settle = (ms = 150) => new Promise((r) => setTimeout(r, ms));

function key(view: EditorView, k: string) {
  view.contentDOM.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
}

async function openCompletion(view: EditorView) {
  startCompletion(view);
  await waitFor(() => expect(currentCompletions(view.state).length).toBeGreaterThan(0));
  await settle();
}

describe('completion from the schema', () => {
  it('ac21_c_after_cap_in_countries_the_first_completion_is_capital_typed_string', async () => {
    const view = await editor(ARTBOARD, AFTER_CAP, INFO);
    await openCompletion(view);
    const [first] = currentCompletions(view.state);
    expect(first.label).toBe('capital');
    expect(first.detail).toBe('String');
  });

  it('ac21_c_enter_accepts_capital_into_the_document', async () => {
    const view = await editor(ARTBOARD, AFTER_CAP, INFO);
    await openCompletion(view);
    key(view, 'Enter');
    await waitFor(() => expect(view.state.doc.toString()).toBe(ARTBOARD.replace('      cap\n', '      capital\n')));
  });

  it('ac21_c_set_schema_feeds_a_live_editor_and_null_takes_it_away', async () => {
    const view = await editor(ARTBOARD, AFTER_CAP);
    await Promise.resolve(setSchema(view, INFO));
    await openCompletion(view);
    expect(labels(view)[0]).toBe('capital');

    key(view, 'Escape');
    await Promise.resolve(setSchema(view, null));
    startCompletion(view);
    await settle();
    expect(labels(view)).not.toContain('capital');
  });
});

describe('without a schema, and lint', () => {
  it('ac21_d_no_schema_completion_has_no_schema_field_and_no_error', async () => {
    const view = await editor(ARTBOARD, AFTER_CAP);
    startCompletion(view);
    await settle();
    expect(labels(view)).not.toContain('capital');
    expect(labels(view)).not.toContain('currency');
  });

  it('ac21_d_a_syntax_error_is_marked_by_lint', async () => {
    const view = await editor('{ continent( }', 0, INFO);
    forceLinting(view);
    await waitFor(() => expect(view.dom.querySelector('.cm-lintRange-error')).not.toBeNull());
  });

  it('ac21_d_without_schema_a_syntax_error_is_marked_at_its_place', async () => {
    const view = await editor('{ continent( }', 0);
    forceLinting(view);
    await waitFor(() => expect(view.dom.querySelector('.cm-lintRange-error')?.textContent).toBe('}'));
  });

  it('ac21_d_without_schema_a_valid_or_unterminated_document_lints_in_range', async () => {
    const valid = await editor('{ countries { code } }', 0);
    forceLinting(valid);
    await settle();
    expect(valid.dom.querySelector('.cm-lintRange-error')).toBeNull();
    const open = await editor('{ countries {', 0);
    forceLinting(open);
    await waitFor(() => expect(open.dom.querySelector('.cm-lintRange-error')?.textContent).toBe('{'));
  });
});

describe('operations of the document', () => {
  it('ac21_e_lists_each_named_operation_with_its_type_in_order', async () => {
    const doc = [
      'query Countries { countries { code } }',
      'query Country($code: ID!) { country(code: $code) { name } }',
      'mutation AddCountry { addCountry(code: "XX", name: "X") { code } }',
    ].join('\n');
    expect(await Promise.resolve(operationsOf(doc))).toEqual([
      { name: 'Countries', type: 'query' },
      { name: 'Country', type: 'query' },
      { name: 'AddCountry', type: 'mutation' },
    ]);
  });
});

describe('completion keys', () => {
  /** Cursor after a lone `c` in `countries { … }`: several Country fields match. */
  const DOC = '{\n  countries {\n    c\n  }\n}';
  const AFTER_C = DOC.indexOf('    c\n') + '    c'.length;

  it('ac25_e_arrow_down_and_up_move_the_selection_and_enter_accepts_it', async () => {
    const view = await editor(DOC, AFTER_C, INFO);
    await openCompletion(view);
    expect(currentCompletions(view.state).length).toBeGreaterThan(1);
    expect(selectedCompletionIndex(view.state)).toBe(0);
    key(view, 'ArrowDown');
    expect(selectedCompletionIndex(view.state)).toBe(1);
    key(view, 'ArrowUp');
    expect(selectedCompletionIndex(view.state)).toBe(0);
    const chosen = labels(view)[0];
    key(view, 'Enter');
    await waitFor(() => expect(view.state.doc.toString()).toBe(DOC.replace('    c\n', `    ${chosen}\n`)));
  });

  it('ac25_e_escape_closes_the_completion_without_changing_the_text', async () => {
    const view = await editor(DOC, AFTER_C, INFO);
    await openCompletion(view);
    key(view, 'Escape');
    await waitFor(() => expect(completionStatus(view.state)).toBeNull());
    expect(view.state.doc.toString()).toBe(DOC);
  });
});
