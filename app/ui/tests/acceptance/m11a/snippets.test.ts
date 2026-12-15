// Snippets in a request tab. The Headers table menu saves the enabled rows as a snippet and inserts a
// header snippet through the engine (`template_insert_snippet`), then shows the returned draft; its
// empty area has the same Insert entry. From the body editor, the palette saves the selection (or the
// whole body) as a snippet and inserts a body snippet at the cursor in one undoable step. Without header
// snippets the Insert entry is a disabled placeholder, and the body commands are disabled outside the
// body editor.
//
// | Clause  | Tests |
// | AC-27.a | ac27_a_* |
// | AC-27.b | ac27_b_* |
// | AC-27.c | ac27_c_* |
// | AC-27.d | ac27_d_* |
// | AC-27.e | ac27_e_* |

import { undo } from '@codemirror/commands';
import { EditorView } from '@codemirror/view';
import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { availability } from '../../../src/lib/commands';
import { byTestId, defaultRequests, lastCall, menuItem, openMenu, openRequest, requestTab, reveal, type RecordedMenu } from '../harness';
import { activate, openPalette, options, paletteInput, query, runFromPalette } from '../m2/helpers';
import {
  ID,
  JSON_BODY,
  JSON_BODY_INFO,
  JSON_BODY_TEXT,
  PAGINATED_INFO,
  TENANT,
  TENANT_INFO,
  answerPrompt,
  bootMain,
  callsOf,
  closeWindow,
  commandId,
  entryOf,
  kv,
  labelsOf,
  one,
  request,
  resetBackend,
  settle,
  submenu,
  templateList,
  text,
  type Json,
} from './helpers';

beforeEach(() => resetBackend({ templates: templateList([JSON_BODY_INFO, PAGINATED_INFO, TENANT_INFO]) }));
afterEach(closeWindow);

const BODY = '{"a":1}';
const HEADERS = [kv('Accept', 'application/json'), kv('X-Off', '1', false), kv('X-Trace', '{{trace}}')];

/** `List users` with three headers (one off) and a JSON body. */
function listUsers(): Json {
  return request(ID.list, 'List users', 'GET', 'https://api.x/users', { headers: HEADERS, body: { type: 'raw', lang: 'json', text: BODY } });
}

/** What the engine returns after inserting Tenant headers: the draft with both headers appended. */
function insertedDraft(): Json {
  const r = listUsers();
  return { request: { ...r, headers: [...r.headers, kv('X-Tenant', '{{tenant}}'), kv('x-request-source', 'sendrook')] }, dirty: true, conflict: null };
}

async function openListUsers(handlers: Record<string, (a: Json) => unknown> = {}): Promise<void> {
  await bootMain({ template_insert_snippet: () => insertedDraft(), ...handlers }, { requests: { ...defaultRequests(), [ID.list]: listUsers() } });
  await openRequest(ID.list, true);
}

const kvRows = () => byTestId('kv-row');

async function kvRow(key: string): Promise<HTMLElement> {
  return waitFor(() => {
    const r = kvRows().find((el) => el.dataset.key === key);
    if (!r) throw new Error(`kv-row ${key} not rendered`);
    return r;
  });
}

/** The Headers panel with its rows shown. */
async function headers(): Promise<HTMLElement> {
  await requestTab('headers');
  await kvRow('Accept');
  const panel = document.querySelector<HTMLElement>('[data-testid="req-panel"][data-tab="headers"]');
  if (!panel) throw new Error('no headers panel');
  return panel;
}

/** The body CodeMirror view, focused. */
async function bodyEditor(): Promise<EditorView> {
  await requestTab('body');
  const host = await reveal('body-editor');
  const dom = await waitFor(() => {
    const el = host.querySelector<HTMLElement>('.cm-editor');
    if (!el) throw new Error('no body CodeMirror');
    return el;
  });
  const view = EditorView.findFromDOM(dom);
  if (!view) throw new Error('no EditorView');
  await waitFor(() => expect(view.state.doc.toString()).toBe(BODY));
  view.focus();
  view.contentDOM.focus();
  await fireEvent.focusIn(view.contentDOM);
  return view;
}

/** The entries of the Insert Snippet submenu of `menu`. */
const insertItems = (menu: RecordedMenu): Json[] => submenu(menu, 'kv-insert-snippet');

/** The `kv-insert-snippet-none` entry, whether top-level or inside the Insert submenu. */
function noneEntry(menu: RecordedMenu): Json {
  const top = (menu.items as Json[]).find((i) => i.id === 'kv-insert-snippet-none');
  if (top) return top;
  return entryOf(insertItems(menu), 'kv-insert-snippet-none');
}

/** Runs palette command `id`, then waits for the prompt and answers it with `name`. */
async function paletteSave(id: string, name: string): Promise<void> {
  await runFromPalette(id, '>');
  await answerPrompt(name);
}

describe('AC-27 Headers table', () => {
  it('ac27_a_save_headers_as_snippet_sends_every_enabled_row', async () => {
    await openListUsers();
    await headers();
    const { menu } = await openMenu(await kvRow('Accept'));
    expect(menuItem(menu, 'kv-save-snippet').label).toBe('Save Headers as Snippet…');
    await menuItem(menu, 'kv-save-snippet').action();
    await answerPrompt('Trace headers');
    await waitFor(() => expect(callsOf('template_save_snippet')).toHaveLength(1));
    const call = lastCall('template_save_snippet');
    expect(call.name).toBe('Trace headers');
    expect(call.replace).toBe(false);
    expect(call.snippet.name).toBe('Trace headers');
    expect(call.snippet.body ?? null).toBeNull();
    expect(call.snippet.headers.map((h: Json) => [h.key, h.value, h.enabled])).toEqual([
      ['Accept', 'application/json', true],
      ['X-Trace', '{{trace}}', true],
    ]);
  });

  it('ac27_b_insert_snippet_lists_header_snippets_and_shows_the_returned_draft', async () => {
    await openListUsers();
    await headers();
    const { menu } = await openMenu(await kvRow('Accept'));
    expect(entryOf(menu.items as Json[], 'kv-insert-snippet').label).toBe('Insert Snippet');
    const items = insertItems(menu);
    expect(labelsOf(items)).toEqual(['Tenant headers']);
    await items[0].action();
    await waitFor(() => expect(callsOf('template_insert_snippet')).toEqual([{ request_id: ID.list, path: TENANT }]));
    await kvRow('X-Tenant');
    await kvRow('x-request-source');
    expect(callsOf('request_edit').filter((c) => c.edit?.Headers)).toEqual([]);
  });

  it('ac27_b_the_empty_area_of_the_table_has_insert_snippet', async () => {
    await openListUsers();
    const panel = await headers();
    const table = one('kv-table', panel);
    if (!table) throw new Error('no kv-table in the headers panel');
    const { menu } = await openMenu(table);
    expect(labelsOf(insertItems(menu))).toEqual(['Tenant headers']);
  });

  it('ac27_e_no_header_snippet_shows_a_disabled_placeholder', async () => {
    resetBackend({ templates: templateList([JSON_BODY_INFO, PAGINATED_INFO]) });
    await openListUsers();
    await headers();
    const { menu } = await openMenu(await kvRow('Accept'));
    const none = noneEntry(menu);
    expect(none.label).toBe('No Header Snippets');
    expect(none.enabled).toBe(false);
  });
});

describe('AC-27 body snippets', () => {
  it('ac27_c_save_body_snippet_sends_the_selection', async () => {
    await openListUsers();
    const view = await bodyEditor();
    view.dispatch({ selection: { anchor: 1, head: 6 } });
    await paletteSave('snippet-save-body', 'A field');
    await waitFor(() => expect(callsOf('template_save_snippet')).toHaveLength(1));
    const call = lastCall('template_save_snippet');
    expect(call).toMatchObject({ name: 'A field', replace: false });
    expect(call.snippet).toMatchObject({ name: 'A field', headers: [], body: '"a":1' });
  });

  it('ac27_c_save_body_snippet_without_selection_sends_the_whole_body', async () => {
    await openListUsers();
    const view = await bodyEditor();
    view.dispatch({ selection: { anchor: 3 } });
    await paletteSave('snippet-save-body', 'Whole');
    await waitFor(() => expect(callsOf('template_save_snippet')).toHaveLength(1));
    expect(lastCall('template_save_snippet').snippet).toMatchObject({ name: 'Whole', headers: [], body: BODY });
  });

  it('ac27_d_insert_body_snippet_lists_body_snippets_and_inserts_at_the_cursor_in_one_undo_step', async () => {
    await openListUsers();
    const view = await bodyEditor();
    view.dispatch({ selection: { anchor: BODY.length } });
    await openPalette();
    await query('>');
    const cmd = await waitFor(() => {
      const o = options().find((x) => x.dataset.id === 'snippet-insert');
      if (!o) throw new Error('no snippet-insert command');
      return o;
    });
    await activate(cmd);
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    const pick = await waitFor(() => {
      const o = options().find((x) => text(x).includes('JSON body'));
      if (!o) throw new Error(`no JSON body in ${JSON.stringify(options().map((x) => text(x)))}`);
      return o;
    });
    expect(options().some((x) => text(x).includes('Tenant headers'))).toBe(false);
    await activate(pick);
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    await waitFor(() => expect(callsOf('template_read')).toEqual([{ path: JSON_BODY }]));
    await waitFor(() => expect(view.state.doc.toString()).toBe(BODY + JSON_BODY_TEXT));
    await waitFor(() => expect(callsOf('request_edit').some((c) => c.edit?.Body !== undefined)).toBe(true));
    expect(undo(view)).toBe(true);
    expect(view.state.doc.toString()).toBe(BODY);
  });

  it('ac27_e_body_commands_are_disabled_with_a_reason_outside_the_body_editor', async () => {
    await openListUsers();
    await headers();
    (await kvRow('Accept')).focus();
    await settle(20);
    for (const id of ['snippet-insert', 'snippet-save-body']) {
      const a = availability(commandId(id));
      expect(a.enabled, id).toBe(false);
      expect(a.reasonKey, id).toBeTruthy();
    }
    await bodyEditor();
    await settle(20);
    for (const id of ['snippet-insert', 'snippet-save-body']) expect(availability(commandId(id)).enabled, id).toBe(true);
  });
});
