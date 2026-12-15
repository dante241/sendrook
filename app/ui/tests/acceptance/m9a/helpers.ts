// Helpers of the API Design acceptance files: the "Fixture GUI" as a mocked IPC world (`spec_list` with
// `users.openapi.yaml` selected and `petstore.yaml`, the 17-line artboard text, its `SpecLint`, the
// `SpecDoc` of `PETS_V1`, the sync plan of scenario S), the window rendered at `?view=apidesign` with
// its menu bridge, backend events, the CodeMirror view behind `spec-editor`, and lookups by
// `data-testid`, role and Fluent text only.

import { cleanup, render, waitFor } from '@testing-library/svelte';
import { language } from '@codemirror/language';
import { EditorView } from '@codemirror/view';
import { expect } from 'vitest';
import ApiDesignWindow from '../../../src/ApiDesignWindow.svelte';
import { setLang } from '../../../src/lib/i18n';
import { startApiDesignMenuBridge } from '../../../src/lib/menu-bridge';
import { setMenuBackend } from '../../../src/lib/native-menu';
import { current, lint, revealed, selectedProblem, specs, view } from '../../../src/lib/stores/apidesign';
import { notify } from '../../../src/lib/stores/notify';
import { settings as settingsStore } from '../../../src/lib/stores/settings';
import { calls, emitEvent, mockCommands, setWindowLabel } from '../../../src/test/ipc-mock';
import { appInfo, envSnapshot, errorInfo, tr, treeOf, userSettings, type Json } from '../harness';

export { calls, errorInfo, tr, type Json };

// ---------------------------------------------------------------- fixture GUI

export const LABEL = 'apidesign-01HXACCEPTM9A00000000000AD';
export const USERS = 'specs/users.openapi.yaml';
export const PETSTORE = 'specs/petstore.yaml';
export const COLL = '01HXACCEPTM9A0000000PETSAP';
export const VARS_REVISION = 7;

/** The artboard text of `users.openapi.yaml` (17 lines, LF). */
export const USERS_TEXT = [
  'openapi: 3.1.0',
  'info:',
  '  title: Users API',
  '  version: 1.4.0',
  'paths:',
  '  /users:',
  '    get:',
  '      summary: list users',
  '      responses:',
  "        '200':",
  "          $ref: '#/components/responses/UserList'",
  '  /users/{id}:',
  '    delete:',
  '      responses: {}',
  'components:',
  '  responses:',
  '    UserList:',
  '',
].join('\n');

export function entry(path: string, name: string, patch: Json = {}): Json {
  return { path, name, version: '3.1.0', errors: 0, warnings: 0, revision: 'r1', collections: [], ...patch };
}

/** `spec_list` of the fixture GUI. */
export function specList(): Json[] {
  return [
    entry(USERS, 'users.openapi.yaml', { errors: 1, warnings: 2, revision: 'r1' }),
    entry('specs/petstore.yaml', 'petstore.yaml', { version: '3.0.3', revision: 'r2' }),
  ];
}

export function problem(patch: Json): Json {
  return { rule: 'r', code: 'spec.summary_lowercase', severity: 'warning', path: [], line: 1, column: 1, end_line: 1, end_column: 2, args: {}, message: 'm', ...patch };
}

/** `spec_lint` of the fixture GUI. */
export function specLint(patch: Json = {}): Json {
  return {
    version: '3.1.0',
    paths: 4,
    operations: 5,
    errors: 1,
    warnings: 2,
    hints: 0,
    problems: [
      { rule: 'summary-capital', code: 'spec.summary_lowercase', severity: 'warning', path: ['paths', '/users', 'get', 'summary'], line: 8, column: 7, end_line: 8, end_column: 14, args: { operation: 'GET /users' }, message: 'Summary should start with a capital letter' },
      { rule: 'operation-responses', code: 'spec.operation_no_responses', severity: 'error', path: ['paths', '/users/{id}', 'delete'], line: 14, column: 7, end_line: 14, end_column: 16, args: { operation: 'DELETE /users/{id}' }, message: 'Operation must define at least one response' },
      { rule: 'response-description', code: 'spec.response_no_description', severity: 'warning', path: ['components', 'responses', 'UserList'], line: 17, column: 5, end_line: 17, end_column: 13, args: {}, message: 'Response is missing a description' },
    ],
    ...patch,
  };
}

function op(key: string, line: number, patch: Json = {}): Json {
  const [method, path] = key.split(' ');
  return { key, method, path, summary: '', description: '', operation_id: '', deprecated: false, line, params: [], body: null, responses: [], ...patch };
}

/** `spec_doc` of `PETS_V1`. */
export function petsDoc(patch: Json = {}): Json {
  return {
    title: 'Pets API',
    version: '1.0.0',
    description: 'Pets of the **demo** store.',
    servers: [{ url: 'https://pets.example.test/v1', description: '' }],
    tags: [
      {
        name: 'pets',
        description: 'Pet operations',
        operations: [
          op('GET /pets', 13, {
            summary: 'List pets',
            operation_id: 'listPets',
            params: [{ name: 'limit', location: 'query', required: false, schema: 'integer', description: '' }],
            responses: [{ status: '200', description: 'OK', media: 'application/json', example: '[{"id":1,"name":"Rex"}]' }],
          }),
          op('POST /pets', 28, {
            summary: 'Create pet',
            operation_id: 'createPet',
            body: { media: 'application/json', example: '{"name":"Rex"}' },
            responses: [{ status: '201', description: 'Created', media: '', example: '' }],
          }),
          op('GET /pets/{id}', 40, {
            summary: 'Get pet',
            operation_id: 'getPet',
            params: [{ name: 'id', location: 'path', required: true, schema: 'string', description: '' }],
            responses: [{ status: '200', description: 'OK', media: '', example: '' }],
          }),
        ],
      },
    ],
    ...patch,
  };
}

/** Request ids of scenario S. */
export const R = {
  list: '01HXACCEPTM9A00000LISTPETS',
  create: '01HXACCEPTM9A0000CREATEPET',
  get: '01HXACCEPTM9A00000000GETPET',
  del: '01HXACCEPTM9A0000DELETEPET',
} as const;

export const PLAN_ID = '01HXACCEPTM9A00000000PLAN1';
export const UNDO = 41;

/** The plan of scenario S (`PETS_V2` over the edited collection). */
export function syncPlan(patch: Json = {}): Json {
  return {
    id: PLAN_ID,
    spec: USERS,
    spec_revision: 'r1',
    collection: COLL,
    collection_name: 'Pets API',
    added: [{ key: 'add:DELETE /pets/{id}', operation: 'DELETE /pets/{id}', name: 'Delete pet', folder: 'Pet ops' }],
    updated: [
      { key: `upd:${R.list}`, request: R.list, name: 'All pets', groups: ['params'] },
      { key: 'upd:collection', request: null, name: 'Pets API', groups: ['base_url'] },
    ],
    conflicts: [
      { key: `con:${R.list}:name`, request: R.list, name: 'All pets', group: 'name', ours: 'All pets', theirs: 'List all pets' },
      { key: `con:${R.get}:headers`, request: R.get, name: 'Get pet', group: 'headers', ours: 'X-Trace: 1', theirs: 'X-Api-Version: 2' },
    ],
    moved: [],
    orphaned: [{ key: `del:${R.create}`, request: R.create, name: 'Create pet', operation: 'POST /pets' }],
    unchanged: 0,
    relink: false,
    warnings: [],
    ...patch,
  };
}

/** A plan with nothing to add, update, keep, move or orphan. */
export function emptyPlan(relink: boolean): Json {
  return syncPlan({ added: [], updated: [], conflicts: [], orphaned: [], unchanged: 3, relink });
}

export function syncReport(patch: Json = {}): Json {
  return { collection: COLL, created: [R.del], updated: [R.list, R.get], deleted: [], undo: UNDO, delete_undo: null, tree: treeOf({}), warnings: [], ...patch };
}

/** `users.openapi.yaml` linked to `Pets API` (stale or not). */
export function linkedList(stale = false): Json[] {
  const [users, pet] = specList();
  return [{ ...users, collections: [{ collection: COLL, name: 'Pets API', stale }] }, pet];
}

// ---------------------------------------------------------------- window

type Handler = (args: Json) => unknown;

export interface ApiDesignOptions {
  lang?: 'en' | 'vi';
  /** Query after `?view=apidesign` (e.g. `&spec=specs%2Fpetstore.yaml`). */
  search?: string;
  /** Replacing / extra command handlers. */
  handlers?: Record<string, Handler>;
}

/** Commands in the order they were invoked; an async handler's completion adds `<cmd>:done`. */
export const order: string[] = [];

let stopBridge: (() => void) | null = null;
let saves = 0;

/** The fixture GUI's handlers: `spec_save` answers `r2`, `r3`, … */
export function fixtureHandlers(): Record<string, Handler> {
  return {
    app_info: () => appInfo({ platform: 'macos' }),
    settings_get: () => ({ settings: userSettings({ onboarding_seen: true }), revision: 0 }),
    'plugin:window|show': () => null,
    spec_list: () => specList(),
    mock_server_list: () => [],
    mock_list: () => [],
    spec_read: ({ path }) => ({ path, text: USERS_TEXT, revision: 'r1' }),
    spec_save: () => `r${++saves + 1}`,
    spec_lint: () => specLint(),
    spec_doc: () => petsDoc(),
    spec_sync_preview: () => syncPlan(),
    spec_sync_commit: () => syncReport(),
    spec_sync_undo: () => ({ tree: treeOf({}), warnings: [] }),
    env_list: () => envSnapshot({ revision: VARS_REVISION }),
    window_close: () => null,
    window_run_command: () => null,
  };
}

/** Renders the API Design window over the fixture GUI (with `opts`) and starts its menu bridge. */
export async function openApiDesign(opts: ApiDesignOptions = {}): Promise<void> {
  const lang = opts.lang ?? 'en';
  order.length = 0;
  saves = 0;
  setLang(lang);
  settingsStore.reset();
  notify.clear();
  specs.set([]);
  current.set(null);
  lint.set(null);
  view.set('editor');
  selectedProblem.set(null);
  revealed.set(null);
  const all: Record<string, Handler> = { ...fixtureHandlers(), ...opts.handlers };
  if (lang !== 'en') {
    const base = all.settings_get;
    all.settings_get = (a) => {
      const s = base(a) as Json;
      return { ...s, settings: { ...s.settings, language: lang } };
    };
  }
  const logged: Record<string, Handler> = {};
  for (const [cmd, h] of Object.entries(all)) {
    logged[cmd] = (a) => {
      order.push(cmd);
      const out = h(a);
      if (out instanceof Promise) return out.finally(() => order.push(`${cmd}:done`));
      return out;
    };
  }
  setWindowLabel(LABEL);
  mockCommands(logged as never);
  window.history.replaceState(null, '', `/?view=apidesign${opts.search ?? ''}`);
  render(ApiDesignWindow);
  stopBridge = await startApiDesignMenuBridge();
  await waitFor(() => expect(calls('spec_list').length).toBeGreaterThan(0));
}

/** Unmounts the window and stops its bridge (an `afterEach`). */
export async function closeApiDesign(): Promise<void> {
  stopBridge?.();
  stopBridge = null;
  setMenuBackend(null);
  cleanup();
  window.history.replaceState(null, '', '/');
  await settle(30);
}

/** `spec://changed` from the engine to this window. */
export function specChanged(path: string, revision: string | null): Promise<void> {
  return emitEvent('spec://changed', { path, revision }, LABEL);
}

/** A menu item clicked while this window is focused. */
export function menu(command: string): Promise<void> {
  return emitEvent('menu://command', { command }, LABEL);
}

/** The app asks this window to close. */
export function closeRequested(): Promise<void> {
  return emitEvent('window://close-requested', [], LABEL);
}

// ---------------------------------------------------------------- DOM

export async function settle(ms = 30): Promise<void> {
  await new Promise((r) => setTimeout(r, ms));
}

export function all(id: string, root: ParentNode = document): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
}

export function one(id: string, root: ParentNode = document): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

export async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id, root);
    if (!el) throw new Error(`no ${id}`);
    return el;
  });
}

export function text(el: Element | null | undefined): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
}

export const rows = () => all('spec-row');
export const rowOf = (path: string) => rows().find((r) => r.dataset.path === path);

/** The button of the kit `Segmented` `testid` whose label is the en/vi text of `key`. */
export function segment(testid: string, key: string, lang: 'en' | 'vi' = 'en'): HTMLButtonElement {
  const group = one(testid);
  const label = tr(lang, key, { count: '' }).trim();
  const b = Array.from(group?.querySelectorAll('button') ?? []).find((x) => text(x).startsWith(label));
  if (!b) throw new Error(`no ${label} in ${testid}`);
  return b;
}

/** The sync row of `key`. */
export function syncRow(key: string): HTMLElement {
  const r = all('spec-sync-row').find((x) => x.dataset.key === key);
  if (!r) throw new Error(`no sync row ${key}`);
  return r;
}

export function checkbox(row: HTMLElement): HTMLInputElement | null {
  return row.querySelector<HTMLInputElement>('input[type="checkbox"]');
}

/** Text nodes of `root`, outside scripts and styles. */
export function textNodes(root: Node = document.body): string[] {
  const out: string[] = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (n.parentElement?.closest('script, style')) continue;
    const t = (n.textContent ?? '').replace(/\s+/g, ' ').trim();
    if (t) out.push(t);
  }
  return out;
}

// ---------------------------------------------------------------- editor

/** The CodeMirror view inside `spec-editor`. */
export function editorView(): EditorView {
  const dom = one('spec-editor')?.querySelector<HTMLElement>('.cm-editor');
  const v = dom ? EditorView.findFromDOM(dom) : null;
  if (!v) throw new Error('no CodeMirror view in spec-editor');
  return v;
}

export async function editorReady(): Promise<EditorView> {
  return waitFor(() => {
    const v = editorView();
    if (v.state.doc.length === 0) throw new Error('editor still empty');
    return v;
  });
}

export const editorText = () => editorView().state.doc.toString();
export const languageName = () => editorView().state.facet(language)?.name ?? null;

/** Types `s` at the end of the document, as the user would. */
export function typeAtEnd(s: string): void {
  const v = editorView();
  v.dispatch({ changes: { from: v.state.doc.length, insert: s }, userEvent: 'input.type' });
}

/** Puts the cursor at offset `pos`. */
export function setCursor(pos: number): void {
  editorView().dispatch({ selection: { anchor: pos } });
}

export const cursor = () => editorView().state.selection.main.head;

/** 1-based line and column of the cursor. */
export function cursorAt(): { line: number; column: number } {
  const v = editorView();
  const head = v.state.selection.main.head;
  const line = v.state.doc.lineAt(head);
  return { line: line.number, column: head - line.from + 1 };
}

/** Line numbers of the editor lines carrying class `cls`. */
export function linesWithClass(cls: string): number[] {
  const v = editorView();
  return Array.from(v.contentDOM.querySelectorAll<HTMLElement>(`.cm-line.${cls}`)).map((el) => v.state.doc.lineAt(v.posAtDOM(el)).number);
}

export const markers = () => all('spec-gutter-marker');
