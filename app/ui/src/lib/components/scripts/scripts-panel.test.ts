// Scripts tab of a request and the `ScriptsPanel` it shows.
//
// | Clause  | Tests |
// | AC-19.a | tab order puts Scripts between Body and Settings |
// | AC-19.b | dot shows while a block is filled and goes when both are cleared |
// | AC-19.c | kind pop-up shows Post-response / Pre-request by default; switching swaps the text |
// | AC-19.d | caption, line numbers and JavaScript highlight |
// | AC-19.e | `pm.` completes the ten listed members (panel and `scriptExtensions`) |
// | AC-19.f | typing dirties the draft (Scripts edit); Cmd/Ctrl+S request_save writes the typed scripts |
// | AC-19.g | no eval / Function / JS parser in the panel or `cm/script.ts` |
// | AC-12.a | ac12_a: request Scripts tab has `assertions-table` under the editor; folder/collection settings do not |

import { currentCompletions, startCompletion } from '@codemirror/autocomplete';
import type { Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import type { Component } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  ID,
  arg,
  bootWorkspace,
  calls,
  callCount,
  defaultRequests,
  openRequest,
  press,
  type Json,
} from '../../../../tests/acceptance/harness';
import { configure } from '../../../../tests/acceptance/m3b/helpers';
import type { Scripts } from '../../bindings';
import { t } from '../../i18n';

const PM = [
  'environment',
  'variables',
  'collectionVariables',
  'globals',
  'request',
  'response',
  'test',
  'expect',
  'sendRequest',
  'info',
];
const POST = 'pm.test("ok", () => pm.response.to.have.status(200));';
const PRE = 'pm.variables.set("a", "1");';

const panels = import.meta.glob<{ default: Component<{ scripts: Scripts; onchange: (s: Scripts) => void }> }>(
  './ScriptsPanel.svelte',
);
const scriptModules = import.meta.glob<{ scriptExtensions(): Extension[] }>('../../cm/script.ts');
const sources = import.meta.glob<string>(['./*.svelte', './*.ts', '!./*.test.ts', '../../cm/script.ts'], {
  query: '?raw',
  import: 'default',
});

async function panelComponent() {
  const load = panels['./ScriptsPanel.svelte'];
  if (!load) throw new Error('components/scripts/ScriptsPanel.svelte does not exist');
  return (await load()).default;
}

function one(id: string, root: ParentNode = document): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => one(id, root) ?? Promise.reject(new Error(`${id} not rendered`)));
}

async function viewIn(root: HTMLElement): Promise<EditorView> {
  const dom = await waitFor(
    () => root.querySelector<HTMLElement>('.cm-editor') ?? Promise.reject(new Error('no editor')),
  );
  return EditorView.findFromDOM(dom)!;
}

const PRE_KIND = /pre-request/i;
const POST_KIND = /post-response/i;

function nativeSelect(el: HTMLElement): HTMLSelectElement | null {
  return el instanceof HTMLSelectElement ? el : el.querySelector('select');
}

/** Visible label of the `scripts-kind` pop-up, whatever control implements it. */
function kindLabel(panel: HTMLElement): string {
  const el = one('scripts-kind', panel)!;
  const s = nativeSelect(el);
  return (s ? s.options[s.selectedIndex]?.textContent : el.textContent)?.trim() ?? '';
}

/** Picks the kind whose visible label matches: a native option, or a clicked menu item / option / button. */
async function pickKind(panel: HTMLElement, label: RegExp) {
  const el = await find('scripts-kind', panel);
  const s = nativeSelect(el);
  if (s) {
    s.value = [...s.options].find((o) => label.test(o.textContent ?? ''))!.value;
    await fireEvent.change(s);
    return;
  }
  await fireEvent.click(el);
  const items = '[role="option"], [role="menuitem"], [role="menuitemradio"], [role="radio"], button';
  const item = await waitFor(
    () =>
      [...document.querySelectorAll<HTMLElement>(items)].find((e) => e !== el && label.test(e.textContent ?? '')) ??
      Promise.reject(new Error(`kind ${label} not offered`)),
  );
  await fireEvent.click(item);
}

function typeAtEnd(view: EditorView, text: string) {
  const end = view.state.doc.length;
  view.dispatch({
    changes: { from: end, insert: text },
    selection: { anchor: end + text.length },
    userEvent: 'input.type',
  });
}

async function labelsAfterPm(view: EditorView): Promise<string[]> {
  typeAtEnd(view, '\npm.');
  startCompletion(view);
  return waitFor(() => {
    const labels = currentCompletions(view.state).map((c) => c.label.replace(/^pm\./, ''));
    if (labels.length === 0) throw new Error('no completions yet');
    return labels;
  });
}

async function mountPanel(scripts: Scripts) {
  const changes: Scripts[] = [];
  render(await panelComponent(), { scripts, onchange: (s: Scripts) => void changes.push(s) });
  return { panel: await find('scripts-panel'), changes };
}

/** Workspace where `List users` has a post-response script; request_edit applies Scripts edits. */
async function bootWith(scripts: Scripts) {
  const requests = defaultRequests();
  requests[ID.list] = { ...requests[ID.list], scripts };
  const current: Record<string, Json> = structuredClone(requests);
  const saved: Record<string, Json> = structuredClone(requests);
  const draft = (id: string, dirty: boolean) => ({ request: structuredClone(current[id]), dirty, conflict: null });
  await bootWorkspace({
    requests,
    handlers: {
      request_get: (a) => draft(a.id, false),
      request_edit: (a) => (
        'Scripts' in a.edit && (current[a.id] = { ...current[a.id], scripts: a.edit.Scripts }),
        draft(a.id, true)
      ),
      request_save: (a) => ((saved[a.id] = structuredClone(current[a.id])), draft(a.id, false)),
    },
  });
  await openRequest(ID.list, true);
  return saved;
}

afterEach(() => cleanup());

describe('assertions table placement', () => {
  it('ac12_a_request_scripts_tab_has_assertions_table_under_the_editor', async () => {
    await bootWith({ post_response: POST });
    await fireEvent.click(await find('req-tab-scripts'));
    const editor = await find('scripts-editor');
    const table = await find('assertions-table');
    expect(editor.compareDocumentPosition(table) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it.each([
    ['folder', ID.auth],
    ['collection', ID.users],
  ])('ac12_a_%s_settings_scripts_have_no_assertions_table', async (_kind, id) => {
    await bootWorkspace({});
    const dlg = await configure(id);
    await fireEvent.click(await find('item-config-section-scripts', dlg));
    await find('scripts-panel', dlg);
    expect(one('assertions-table')).toBeNull();
    expect(one('assertion-add')).toBeNull();
  });
});

describe('request Scripts tab', () => {
  it('sits between Body and Settings', async () => {
    await bootWith({ post_response: POST });
    const bar = await find('request-tabs');
    const ids = [...bar.querySelectorAll('[role="tab"]')].map((e) => e.getAttribute('data-testid'));
    expect(ids.slice(0, 6)).toEqual(
      ['params', 'auth', 'headers', 'body', 'scripts', 'settings'].map((k) => `req-tab-${k}`),
    );
    expect(one('req-tab-scripts', bar)!.textContent).toContain(t('editor-tab-scripts'));
  });

  it('shows the filled dot while a block has text and drops it when both are cleared', async () => {
    await bootWith({ post_response: POST });
    await waitFor(() => expect(one('req-tab-dot', one('req-tab-scripts')!)).not.toBeNull());
    await fireEvent.click(one('req-tab-scripts')!);
    const view = await viewIn(await find('scripts-editor'));
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: '' }, userEvent: 'delete' });
    await waitFor(() => expect(one('req-tab-dot', one('req-tab-scripts')!)).toBeNull());
  });

  it('typing dirties the draft with a Scripts edit and Cmd/Ctrl+S saves the typed scripts', async () => {
    const saved = await bootWith({ post_response: POST });
    await fireEvent.click(await find('req-tab-scripts'));
    typeAtEnd(await viewIn(await find('scripts-editor')), '\n// saved-marker');
    await waitFor(() => {
      const edits = (calls('request_edit' as never) as Json[]).map((a) => a.edit).filter((e) => e && 'Scripts' in e);
      expect(edits.at(-1)?.Scripts?.post_response).toBe(`${POST}\n// saved-marker`);
    });
    await waitFor(() =>
      expect(document.querySelector('[data-testid="tab"][data-active]')?.hasAttribute('data-dirty')).toBe(true),
    );
    press('s', { mod: true, code: 'KeyS' }, document.body);
    await waitFor(() => expect(callCount('request_save')).toBe(1));
    expect(arg(calls('request_save' as never)[0], 'id')).toBe(ID.list);
    expect(saved[ID.list].scripts).toMatchObject({ post_response: `${POST}\n// saved-marker` });
  });
});

describe('ScriptsPanel', () => {
  it('opens on the first filled block, else Pre-request, and switching kind swaps the text', async () => {
    const { panel } = await mountPanel({ pre_request: '', post_response: POST });
    expect(kindLabel(panel)).toMatch(POST_KIND);
    const view = await viewIn(await find('scripts-editor', panel));
    expect(view.state.doc.toString()).toBe(POST);
    await pickKind(panel, PRE_KIND);
    await waitFor(() => expect(view.state.doc.toString()).toBe(''));
    await pickKind(panel, POST_KIND);
    await waitFor(() => expect(view.state.doc.toString()).toBe(POST));
    cleanup();
    const empty = await mountPanel({});
    expect(kindLabel(empty.panel)).toMatch(PRE_KIND);
  });

  it('shows the JavaScript caption, line numbers and highlighted code', async () => {
    const { panel } = await mountPanel({ pre_request: PRE });
    expect(one('scripts-caption', panel)!.textContent?.trim()).toBe('JavaScript · pm.*');
    const editor = await find('scripts-editor', panel);
    await waitFor(() => expect(editor.querySelector('.cm-lineNumbers')).not.toBeNull());
    await waitFor(() => expect(editor.querySelector('.cm-content span[class]')).not.toBeNull());
  });

  it('reports each edit as the whole Scripts value, keeping the other block', async () => {
    const { panel, changes } = await mountPanel({ pre_request: PRE, post_response: POST });
    typeAtEnd(await viewIn(await find('scripts-editor', panel)), '\n// more');
    await waitFor(() => expect(changes.at(-1)).toMatchObject({ pre_request: `${PRE}\n// more`, post_response: POST }));
  });

  it('completes `pm.` with the scripting API', async () => {
    const { panel } = await mountPanel({});
    const labels = await labelsAfterPm(await viewIn(await find('scripts-editor', panel)));
    for (const name of PM) expect(labels, name).toContain(name);
  });
});

describe('cm/script', () => {
  it('scriptExtensions completes the ten pm members', async () => {
    const load = scriptModules['../../cm/script.ts'];
    if (!load) throw new Error('cm/script.ts does not exist');
    const { scriptExtensions } = await load();
    const parent = document.body.appendChild(document.createElement('div'));
    const view = new EditorView({ parent, doc: '', extensions: scriptExtensions() });
    try {
      const labels = await labelsAfterPm(view);
      for (const name of PM) expect(labels, name).toContain(name);
    } finally {
      view.destroy();
    }
  });

  it('never evaluates or parses script text', async () => {
    const files = Object.keys(sources);
    expect(files).toEqual(expect.arrayContaining(['./ScriptsPanel.svelte', '../../cm/script.ts']));
    for (const path of files) {
      const src = await sources[path]();
      expect(src, path).not.toMatch(/\beval\s*\(|\bFunction\s*\(/);
      expect(src, path).not.toMatch(/from\s+['"](acorn|esprima|espree|meriyah|quickjs[^'"]*|@babel\/[^'"]+)['"]/);
    }
  });
});
