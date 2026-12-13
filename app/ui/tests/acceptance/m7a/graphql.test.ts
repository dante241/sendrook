// The GraphQL editor of `Countries` (Fixture GUI): section tabs, schema-aware completion and lint in the
// Query editor, the operation pop-up, the subscription hint, Variables highlighting, and the Docs aside
// (load / refetch / caption, browse, breadcrumb, search, Markdown descriptions, errors).
//
// | Clause       | Tests |
// | AC-21.a      | ac21_a_* |
// | AC-21.b      | graphql-lazy.test.ts |
// | AC-21.c–g    | ac21_* |
// | AC-22.a–h    | ac22_* |
// | AC-25.e      | ac25_e_docs_breadcrumb_entries_are_buttons (here), the rest in realtime.test.ts |

import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { completionStatus, currentCompletions, selectedCompletion, startCompletion } from '@codemirror/autocomplete';
import { forceLinting } from '@codemirror/lint';
import type { EditorView } from '@codemirror/view';
import { afterEach, describe, expect, it } from 'vitest';
import { calls, errorInfo } from '../harness';
import {
  OPERATIONS_QUERY,
  P,
  VARIABLES,
  bootProto,
  byTestId,
  callCount,
  chooseLabel,
  control,
  editorIn,
  find,
  graphqlBody,
  lastCall,
  one,
  openRequest,
  optionTexts,
  protoRequests,
  schemaInfo,
  settle,
  text,
  tr,
  type Json,
} from './helpers';

afterEach(async () => {
  cleanup();
  await settle(30);
});

function withBody(body: Json): Record<string, Json> {
  const requests = protoRequests();
  requests[P.countries] = { ...requests[P.countries], body };
  return requests;
}

async function editor(): Promise<HTMLElement> {
  await openRequest(P.countries, true);
  return find('graphql-editor');
}

function sectionTabs(root: HTMLElement): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>('[role="tab"]'));
}

async function section(root: HTMLElement, key: string): Promise<void> {
  const label = tr('en', key);
  const tab = sectionTabs(root).find((t) => text(t).startsWith(label));
  if (!tab) throw new Error(`no section tab ${label}`);
  await fireEvent.click(tab);
  await settle();
}

/** The Docs aside, opened through its section tab when not shown. */
async function docs(root: HTMLElement): Promise<HTMLElement> {
  if (!one('graphql-docs')) await section(root, 'graphql-tab-docs');
  return find('graphql-docs');
}

async function queryEditor(root: HTMLElement): Promise<EditorView> {
  await section(root, 'graphql-tab-query');
  return editorIn(root);
}

async function loadSchema(root: HTMLElement): Promise<HTMLElement> {
  const d = await docs(root);
  await fireEvent.click(await find('graphql-docs-load', d));
  await waitFor(() => expect(callCount('graphql_schema')).toBe(1));
  await waitFor(() => expect(one('graphql-docs-load')).toBeNull());
  return d;
}

/** Docs field row whose name is `name`. */
function field(name: string): HTMLElement | undefined {
  return byTestId('graphql-docs-field').find((r) => text(r).split(/[\s(:]/)[0] === name);
}

async function fieldRow(name: string): Promise<HTMLElement> {
  return waitFor(() => {
    const r = field(name);
    if (!r) throw new Error(`no docs field ${name}: ${byTestId('graphql-docs-field').map(text).join(' | ')}`);
    return r;
  });
}

async function follow(name: string): Promise<void> {
  const r = await fieldRow(name);
  const link = Array.from(r.querySelectorAll<HTMLElement>('button, a')).find((b) => text(b) === name) ?? r;
  await fireEvent.click(link);
  await settle();
}

/** Breadcrumb entries (each crumb, or the buttons inside a crumb container). */
function crumbs(): HTMLElement[] {
  const all = byTestId('graphql-docs-crumb');
  const inner = all.flatMap((c) => Array.from(c.querySelectorAll<HTMLElement>('button')));
  return all.length === 1 && inner.length > 0 ? inner : all;
}

/** The element showing type `name` inside a field row (a button or link when there is one). */
function typeIn(row: HTMLElement, name: string): HTMLElement {
  const all = Array.from(row.querySelectorAll<HTMLElement>('*'));
  const el =
    all.find((e) => e.matches('button, a, [role="link"], [role="button"]') && text(e).replace(/[[\]!]/g, '') === name) ??
    all.reverse().find((e) => text(e).replace(/[[\]!]/g, '') === name);
  if (!el) throw new Error(`no ${name} in ${text(row)}`);
  return el;
}

function caret(view: EditorView, after: string): void {
  const at = view.state.doc.toString().indexOf(after) + after.length;
  view.dispatch({ selection: { anchor: at } });
  view.focus();
}

describe('AC-21 GraphqlEditor', () => {
  it('ac21_a_section_tabs_with_the_variables_count', async () => {
    await bootProto();
    const root = await editor();
    const labels = sectionTabs(root).slice(0, 7).map(text);
    const want = [
      tr('en', 'graphql-tab-query'),
      tr('en', 'graphql-tab-variables'),
      'Headers',
      'Auth',
      'Scripts',
      'Settings',
      tr('en', 'graphql-tab-docs'),
    ];
    want.forEach((w, i) => expect(labels[i], w).toMatch(new RegExp(`^${w}`)));
    expect(labels[1]).toMatch(/1/);
  });

  it('ac21_c_completion_after_cap_offers_capital_first_and_enter_inserts_it', async () => {
    await bootProto();
    const root = await editor();
    await loadSchema(root);
    const view = await queryEditor(root);
    caret(view, '      cap');
    startCompletion(view);
    await waitFor(() => {
      const first = currentCompletions(view.state)[0];
      expect(first?.label).toBe('capital');
      expect(String(first?.detail ?? '')).toContain('String');
    });
    await fireEvent.keyDown(view.contentDOM, { key: 'Enter' });
    await waitFor(() => expect(view.state.doc.line(7).text.trim()).toBe('capital'));
  });

  it('ac25_e_completion_moves_with_arrows_and_closes_with_escape', async () => {
    await bootProto();
    const root = await editor();
    await loadSchema(root);
    const view = await queryEditor(root);
    // Only `c` typed, so several Country fields match.
    const at = view.state.doc.toString().indexOf('      cap') + '      c'.length;
    view.dispatch({ changes: { from: at, to: at + 2 }, selection: { anchor: at } });
    view.focus();
    startCompletion(view);
    await waitFor(() => expect(currentCompletions(view.state).length).toBeGreaterThan(1));
    const [first, second] = currentCompletions(view.state).map((c) => c.label);
    await waitFor(() => expect(selectedCompletion(view.state)?.label).toBe(first));
    await fireEvent.keyDown(view.contentDOM, { key: 'ArrowDown' });
    await waitFor(() => expect(selectedCompletion(view.state)?.label).toBe(second));
    await fireEvent.keyDown(view.contentDOM, { key: 'ArrowUp' });
    await waitFor(() => expect(selectedCompletion(view.state)?.label).toBe(first));
    await fireEvent.keyDown(view.contentDOM, { key: 'Escape' });
    await waitFor(() => expect(completionStatus(view.state)).toBeNull());
  });

  it('ac21_d_without_schema_no_schema_fields_and_syntax_errors_still_run', async () => {
    await bootProto();
    const root = await editor();
    const view = await queryEditor(root);
    caret(view, '      cap');
    startCompletion(view);
    await settle(200);
    expect(currentCompletions(view.state).map((c) => c.label)).not.toContain('capital');
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: '{ continent( }' }, userEvent: 'input.type' });
    forceLinting(view);
    await waitFor(() => expect(root.querySelector('.cm-lintRange-error')).not.toBeNull(), { timeout: 3000 });
    await fireEvent.click(await find('graphql-run'));
    await waitFor(() => expect(callCount('request_send')).toBe(1));
  });

  it('ac21_e_operation_pop_up_lists_the_documents_operations_and_edits_the_body', async () => {
    await bootProto({}, withBody(graphqlBody(OPERATIONS_QUERY, VARIABLES, 'Countries')));
    await editor();
    const op = await find('graphql-operation');
    expect(optionTexts(op)).toEqual(['query Countries', 'query Country', 'mutation AddCountry']);
    await chooseLabel(op, 'query Country');
    await waitFor(() => expect(callCount('request_edit')).toBeGreaterThan(0));
    expect(lastCall('request_edit')).toEqual({
      id: P.countries,
      edit: { Body: { type: 'graphql', query: OPERATIONS_QUERY, variables: VARIABLES, operation_name: 'Country' } },
    });
  });

  it('ac21_f_subscription_hint_only_when_the_document_has_a_subscription', async () => {
    await bootProto();
    await editor();
    const hint = await find('graphql-subscription-hint');
    expect(text(hint)).toContain(tr('en', 'graphql-subscription-hint'));
    cleanup();
    await bootProto({}, withBody(graphqlBody(OPERATIONS_QUERY)));
    await editor();
    await settle(100);
    expect(one('graphql-subscription-hint')).toBeNull();
  });

  it('ac21_g_variables_editor_highlights_template_variables', async () => {
    await bootProto({}, withBody(graphqlBody(undefined, '{"continent": "{{continent}}"}')));
    const root = await editor();
    await section(root, 'graphql-tab-variables');
    await waitFor(
      () => {
        const marked = Array.from(root.querySelectorAll('.cm-template-defined')).map((e) => e.textContent ?? '');
        expect(marked.join('')).toContain('{{continent}}');
      },
      { timeout: 3000 },
    );
  });
});

describe('AC-22 Docs', () => {
  it('ac22_a_no_schema_shows_load_and_mounting_does_not_introspect', async () => {
    await bootProto();
    const root = await editor();
    const d = await docs(root);
    const load = await find('graphql-docs-load', d);
    expect(text(load)).toContain(tr('en', 'graphql-docs-load'));
    expect(text(d)).toContain(tr('en', 'graphql-docs-empty'));
    expect(callCount('graphql_schema')).toBe(0);
  });

  it('ac22_b_load_then_caption_then_refetch', async () => {
    await bootProto();
    const root = await editor();
    await loadSchema(root);
    expect(lastCall('graphql_schema')).toEqual({ id: P.countries, refresh: false });
    expect(text(await find('graphql-docs-caption'))).toBe('Schema loaded 23:01 · 18 types');
    await fireEvent.click(await find('graphql-docs-refetch'));
    await waitFor(() => expect(callCount('graphql_schema')).toBe(2));
    expect(lastCall('graphql_schema')).toEqual({ id: P.countries, refresh: true });
  });

  it('ac22_c_browse_root_types_fields_and_breadcrumb', async () => {
    await bootProto();
    const root = await editor();
    const d = await loadSchema(root);
    expect(text(d)).toContain('Query');
    expect(text(d)).toContain('Mutation');
    if (!field('continent')) await fireEvent.click(control(d, 'Query'));
    await follow('continent');
    await fieldRow('countries');
    expect(text(await find('graphql-docs'))).toContain('Continent');
    expect(crumbs().map(text)).toEqual(['Query', 'continent', 'Continent']);
    await follow('countries');
    await fieldRow('capital');
    expect(text(await find('graphql-docs'))).toContain('Country');
    await fireEvent.click(crumbs()[0]);
    await settle();
    await fieldRow('continent');
    expect(field('capital')).toBeUndefined();
  });

  it('ac25_e_docs_breadcrumb_entries_are_buttons', async () => {
    await bootProto();
    const root = await editor();
    const d = await loadSchema(root);
    if (!field('continent')) await fireEvent.click(control(d, 'Query'));
    await follow('continent');
    await waitFor(() => expect(crumbs().length).toBeGreaterThan(1));
    for (const c of crumbs()) expect(c.tagName, text(c)).toBe('BUTTON');
  });

  it('ac22_d_type_in_a_field_row_opens_that_type', async () => {
    await bootProto();
    const root = await editor();
    const d = await loadSchema(root);
    if (!field('continent')) await fireEvent.click(control(d, 'Query'));
    await follow('countries');
    const languages = await fieldRow('languages');
    expect(text(languages)).toContain('[Language!]!');
    await fireEvent.click(typeIn(languages, 'Language'));
    await settle();
    await fieldRow('code');
    expect(field('capital')).toBeUndefined();
    expect(crumbs().map(text).at(-1)).toBe('Language');
  });

  it('ac22_e_search_finds_fields_case_insensitively_or_shows_no_results', async () => {
    await bootProto();
    const root = await editor();
    await loadSchema(root);
    const box = await find('graphql-docs-search');
    const input = (box.matches('input') ? box : box.querySelector('input')) as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'CAP' } });
    await waitFor(() => expect(text(one('graphql-docs'))).toContain('Country.capital'));
    await fireEvent.input(input, { target: { value: 'zzz' } });
    await waitFor(() => expect(text(one('graphql-docs'))).toContain(tr('en', 'graphql-docs-no-results')));
  });

  it('ac22_f_descriptions_render_markdown_without_unsafe_attributes', async () => {
    await bootProto({
      handlers: { graphql_schema: () => schemaInfo('<img src=x onerror=alert(1)>') },
    });
    const root = await editor();
    const d = await loadSchema(root);
    if (!field('continent')) await fireEvent.click(control(d, 'Query'));
    await follow('countries');
    await waitFor(() => expect(one('graphql-docs')!.innerHTML).toContain('<strong>if any</strong>'));
    const languages = await fieldRow('languages');
    await fireEvent.click(typeIn(languages, 'Language'));
    await settle(60);
    expect(one('graphql-docs')!.querySelector('[onerror]')).toBeNull();
  });

  it('ac22_g_choosing_the_capital_completion_shows_it_in_the_docs', async () => {
    await bootProto();
    const root = await editor();
    await loadSchema(root);
    const view = await queryEditor(root);
    caret(view, '      cap');
    startCompletion(view);
    await waitFor(() => expect(currentCompletions(view.state)[0]?.label).toBe('capital'));
    await fireEvent.keyDown(view.contentDOM, { key: 'Enter' });
    await waitFor(() => expect(view.state.doc.line(7).text.trim()).toBe('capital'));
    // jsdom's 1024 px window is below the docs aside's threshold, so the Docs tab shows them.
    await docs(root);
    await waitFor(
      () => {
        const row = field('capital');
        expect(row?.getAttribute('aria-current')).toBe('true');
        expect(text(one('graphql-docs'))).toContain('Country');
      },
      { timeout: 3000 },
    );
  });

  it('ac22_h_introspection_error_is_notified_and_load_stays', async () => {
    await bootProto({
      handlers: {
        graphql_schema: () => {
          throw errorInfo('graphql.introspection_failed', { status: '500', message: '' });
        },
      },
    });
    const root = await editor();
    const d = await docs(root);
    await fireEvent.click(await find('graphql-docs-load', d));
    await waitFor(() => expect(callCount('graphql_schema')).toBe(1));
    await waitFor(() => {
      const card = byTestId('error-card').find(
        (c) => c.dataset.code === 'graphql.introspection_failed' || text(one('error-card-code', c)) === 'graphql.introspection_failed',
      );
      expect(card, 'an error card for graphql.introspection_failed').toBeDefined();
      const translated = tr('en', 'graphql-introspection_failed', { status: '500', message: '' }).replace(/\s+/g, ' ').trim();
      expect(text(card!)).toContain(translated);
    });
    expect(one('graphql-docs-load')).not.toBeNull();
    expect((calls('graphql_schema' as never) as Json[]).length).toBe(1);
  });
});
