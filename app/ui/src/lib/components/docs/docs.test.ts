// Markdown view link handling (AC-16.e), the description editor (AC-17.a, AC-17.c) and the
// collection docs screen (AC-17.d, AC-17.f–h), rendered directly with a mocked engine.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DocsEntry_Serialize, DocsExample_Serialize } from '../../bindings';
import { setLang, tCode } from '../../i18n';
import { IpcError } from '../../ipc';
import { isMac } from '../../shortcuts';
import { notify } from '../../stores/notify';
import { calls, mockCommands } from '../../../test/ipc-mock';
import ErrorCard from '../../ui/ErrorCard.svelte';
import DocsView from './DocsView.test.svelte';
import DescriptionEditor from './DescriptionEditor.svelte';
import MarkdownView from './MarkdownView.svelte';

type Json = any;

const COL = '01HXDOCSC00000000000000C1';
const FOLDER = '01HXDOCSF00000000000000F1';
const REQ_A = '01HXDOCSR00000000000000R1';
const REQ_B = '01HXDOCSR00000000000000R2';
const REQ_C = '01HXDOCSR00000000000000R3';
const EXAMPLE = '01HXDOCSE00000000000000E1';

const byTestId = (id: string, root: ParentNode = document) => Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const one = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);

async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id, root);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

const settle = (ms = 20) => new Promise((r) => setTimeout(r, ms));

function example(id: string, requestId: string, name: string, status: number): DocsExample_Serialize {
  return { id, request_id: requestId, name, status, reason: 'OK', preview: '{}', file: `${name}.example.yaml`, saved_unix_ms: null };
}

function entry(id: string, kind: 'Collection' | 'Folder' | 'Request', name: string, parent: string | null, over: Partial<DocsEntry_Serialize> = {}): DocsEntry_Serialize {
  return {
    id,
    parent,
    kind,
    name,
    description: '',
    method: kind === 'Request' ? 'GET' : null,
    url: kind === 'Request' ? `https://api.x/${name}` : null,
    examples: [],
    ...over,
  };
}

/** Collection → Folder(Auth) → Login, Logout; then List users (with an example). */
function tree(): DocsEntry_Serialize[] {
  return [
    entry(COL, 'Collection', 'Users', null, { description: 'All about users' }),
    entry(FOLDER, 'Folder', 'Auth', COL, { description: 'Auth folder' }),
    entry(REQ_A, 'Request', 'Login', FOLDER, { method: 'POST', url: 'https://api.x/login' }),
    entry(REQ_B, 'Request', 'Logout', FOLDER, { method: 'DELETE', url: 'https://api.x/logout' }),
    entry(REQ_C, 'Request', 'List users', COL, {
      url: 'https://api.x/users',
      description: 'Lists **every** user',
      examples: [example(EXAMPLE, REQ_C, 'Success', 200)],
    }),
  ];
}

function backend(entries: DocsEntry_Serialize[], extra: Record<string, (a: Json) => unknown> = {}) {
  const col = entries.find((e) => e.kind === 'Collection');
  mockCommands({
    collection_docs: (a: Json) => ({ collection_id: a.id, entries, next: null }),
    item_description: (a: Json) => ({ id: a.id, description: entries.find((e) => e.id === a.id)?.description ?? col?.description ?? '' }),
    item_set_description: (a: Json) => ({ id: a.id, description: a.value }),
    app_open_link: () => null,
    ...extra,
  });
}

beforeEach(() => {
  setLang('en');
  notify.clear();
  backend(tree());
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe('AC-16.e Markdown view links open through the backend', () => {
  it('ac16_e_clicking_an_https_link_prevents_navigation_and_calls_app_open_link_once', async () => {
    render(MarkdownView, { source: 'See [docs](https://a.b).' });
    const view = await find('markdown-view');
    const link = await waitFor(() => {
      const a = view.querySelector('a');
      if (!a) throw new Error('no link rendered');
      return a;
    });
    const event = new MouseEvent('click', { bubbles: true, cancelable: true });
    link.dispatchEvent(event);
    await settle();
    expect(event.defaultPrevented).toBe(true);
    expect(calls('app_open_link')).toEqual([{ url: 'https://a.b' }]);
  });

  it('ac16_e_the_context_menu_and_middle_click_on_a_link_never_navigate', async () => {
    render(MarkdownView, { source: 'See [docs](https://a.b).' });
    const view = await find('markdown-view');
    const link = await waitFor(() => {
      const a = view.querySelector('a');
      if (!a) throw new Error('no link rendered');
      return a;
    });
    for (const type of ['contextmenu', 'auxclick']) {
      const event = new MouseEvent(type, { bubbles: true, cancelable: true, button: type === 'auxclick' ? 1 : 2 });
      link.dispatchEvent(event);
      expect(event.defaultPrevented, type).toBe(true);
    }
    await settle();
    expect(calls('app_open_link')).toEqual([]);
  });

  it('ac16_e_renders_the_source_as_markdown', async () => {
    render(MarkdownView, { source: '# Title' });
    const view = await find('markdown-view');
    await waitFor(() => expect(view.querySelector('h1')?.textContent).toBe('Title'));
  });

  it('ac16_e_follows_source_changes', async () => {
    const r = render(MarkdownView, { source: '# One' });
    const view = await find('markdown-view');
    await waitFor(() => expect(view.querySelector('h1')?.textContent).toBe('One'));
    await r.rerender({ source: '# Two' });
    await waitFor(() => expect(view.querySelector('h1')?.textContent).toBe('Two'));
  });
});

/** Saves the editor's text with Mod+S in `desc-input` (D54: the description save is Mod+S in `desc-input`). */
async function save(editor: HTMLElement) {
  const input = await find('desc-input', editor);
  const mac = isMac();
  await fireEvent.keyDown(input, { key: 's', code: 'KeyS', metaKey: mac, ctrlKey: !mac, bubbles: true });
  await settle();
}

describe('AC-17.a description editor', () => {
  it('ac17_a_has_edit_and_preview_and_the_preview_renders_markdown', async () => {
    render(DescriptionEditor, { value: '# Users\n\nText', onchange: vi.fn() });
    const editor = await find('desc-editor');
    expect(one('desc-edit', editor)).not.toBeNull();
    expect(one('desc-preview', editor)).not.toBeNull();
    await fireEvent.click(one('desc-preview', editor)!);
    const view = await find('markdown-view', editor);
    await waitFor(() => expect(view.querySelector('h1')?.textContent).toBe('Users'));
  });

  it('ac17_a_edit_mode_shows_the_text_and_reports_changes', async () => {
    const onchange = vi.fn();
    render(DescriptionEditor, { value: 'Old', onchange });
    const editor = await find('desc-editor');
    await fireEvent.click(one('desc-edit', editor)!);
    const input = (await find('desc-input', editor)) as HTMLTextAreaElement;
    expect(input.value).toBe('Old');
    await fireEvent.input(input, { target: { value: 'New text' } });
    await waitFor(() => expect(onchange).toHaveBeenLastCalledWith('New text'));
  });

  it('ac17_a_a_successful_save_calls_onsave', async () => {
    const onsave = vi.fn(() => Promise.resolve());
    render(DescriptionEditor, { value: '', onchange: vi.fn(), onsave });
    const editor = await find('desc-editor');
    await fireEvent.click(one('desc-edit', editor)!);
    await fireEvent.input(await find('desc-input', editor), { target: { value: 'Saved' } });
    await save(editor);
    expect(onsave).toHaveBeenCalled();
  });
});

describe('AC-17.c failed description save', () => {
  it('ac17_c_reject_shows_a_translated_toast_and_keeps_text_in_edit_mode', async () => {
    render(ErrorCard);
    const onsave = vi.fn(() => Promise.reject(new IpcError({ code: 'workspace.read_only', message: 'read only', detail: {} })));
    render(DescriptionEditor, { value: '', onchange: vi.fn(), onsave });
    const editor = await find('desc-editor');
    await fireEvent.click(one('desc-edit', editor)!);
    await fireEvent.input(await find('desc-input', editor), { target: { value: 'Draft text' } });
    await save(editor);
    expect(onsave).toHaveBeenCalled();
    const toast = await waitFor(() => {
      const t = byTestId('error-card').find((el) => el.dataset.code === 'workspace.read_only');
      if (!t) throw new Error('no toast');
      return t;
    });
    expect(toast.textContent).toContain(tCode('workspace.read_only'));
    const input = one('desc-input', editor) as HTMLTextAreaElement | null;
    expect(input).not.toBeNull();
    expect(input!.value).toBe('Draft text');
  });
});

/** Picks entry `id` in the docs navigation and returns its section on the page that opens. */
async function openPage(id: string): Promise<HTMLElement> {
  const item = await waitFor(() => {
    const b = byTestId('docs-nav-item').find((el) => el.dataset.id === id);
    if (!b) throw new Error(`no nav item ${id}`);
    return b;
  });
  await fireEvent.click(item);
  return waitFor(() => {
    const e = byTestId('docs-entry').find((el) => el.dataset.id === id);
    if (!e) throw new Error('no entry');
    return e;
  });
}

/** Request ids of the Overview's endpoints table, top to bottom. */
const endpoints = (root: ParentNode) => Array.from(root.querySelectorAll<HTMLElement>('[data-testid="docs-endpoints"] tbody tr')).map((r) => r.dataset.id);

describe('AC-17.d collection docs', () => {
  const props = () => ({ collectionId: COL, unsaved: new Set<string>(), onopenrequest: vi.fn(), onopenexample: vi.fn() });

  it('ac17_d_shows_collection_description_and_entries_in_order', async () => {
    render(DocsView, props());
    const docs = await find('collection-docs');
    await waitFor(() => expect(docs.textContent).toContain('All about users'));
    expect(calls('collection_docs')[0]).toMatchObject({ id: COL, cursor: null });
    // The tree in order: the navigation lists every entry, the Overview's endpoints every request.
    await waitFor(() => expect(byTestId('docs-nav-item').map((e) => e.dataset.id)).toEqual([FOLDER, REQ_A, REQ_B, REQ_C]));
    expect(endpoints(docs)).toEqual([REQ_A, REQ_B, REQ_C]);
    // A folder's page shows it, then everything under it in order.
    const folder = await openPage(FOLDER);
    const entries = byTestId('docs-entry', docs);
    expect(entries.map((e) => e.dataset.id)).toEqual([FOLDER, REQ_A, REQ_B]);
    // `data-kind=request` is named by AC-17.d and tests/acceptance/m2/docs.test.ts; other kinds' values are not.
    for (const req of entries.slice(1)) expect(req.dataset.kind).toBe('request');
    expect(folder.dataset.kind).not.toBe('request');
    expect(folder.textContent).toContain('Auth');
    await waitFor(() => expect(folder.textContent).toContain('Auth folder'));
  });

  it('ac17_d_a_request_entry_has_method_url_description_and_examples', async () => {
    render(DocsView, props());
    const docs = await find('collection-docs');
    const list = await openPage(REQ_C);
    expect(docs.contains(list)).toBe(true);
    expect(list.dataset.kind).toBe('request');
    expect(list.textContent).toContain('List users');
    expect(list.textContent).toContain('GET');
    expect(list.textContent).toContain('https://api.x/users');
    await waitFor(() => expect(list.textContent).toContain('every'));
    const ex = one('docs-example', list)!;
    expect(ex).not.toBeNull();
    expect(ex.dataset.id).toBe(EXAMPLE);
    expect(ex.textContent).toContain('Success');
    expect(ex.textContent).toContain('200');
    expect(one('docs-empty', docs)).toBeNull();
  });

  it('ac17_d_pages_are_fetched_on_demand_with_the_returned_cursor', async () => {
    const page = (start: number, n: number, next: number | null) => ({
      collection_id: COL,
      entries: Array.from({ length: n }, (_, i) => entry(`01HXDOCSP${String(start + i).padStart(17, '0')}`, 'Request', `Entry ${start + i}`, COL)),
      next,
    });
    backend([], {
      collection_docs: (a: Json) => (a.cursor == null ? page(0, 3, 3) : a.cursor === 3 ? page(3, 3, 6) : page(6, 1, null)),
    });
    render(DocsView, props());
    const docs = await find('collection-docs');
    await waitFor(() => expect(endpoints(docs)).toHaveLength(3));
    // D54: arguments follow bindings.ts `collectionDocs(id, cursor, count)`; the first page has `cursor: null`.
    const first = calls('collection_docs')[0] as Json;
    expect(first).toEqual({ id: COL, cursor: null, count: expect.any(Number) });
    await fireEvent.click(await find('docs-more', docs));
    await waitFor(() => expect((calls('collection_docs').at(-1) as Json).cursor).toBe(3));
    await waitFor(() => expect(endpoints(docs)).toHaveLength(6));
    await fireEvent.click(await find('docs-more', docs));
    await waitFor(() => expect((calls('collection_docs').at(-1) as Json).cursor).toBe(6));
    await waitFor(() => expect(endpoints(docs)).toHaveLength(7));
    expect(one('docs-more', docs)).toBeNull();
    expect(docs.querySelector('[data-testid="docs-endpoints"]')!.textContent).toContain('Entry 6');
    expect(byTestId('docs-nav-item').map((e) => e.textContent?.includes('Entry 6'))).toContain(true);
  });
});

describe('AC-17.f opening from the docs', () => {
  it('ac17_f_clicking_a_request_entry_calls_onopenrequest', async () => {
    const onopenrequest = vi.fn();
    const onopenexample = vi.fn();
    render(DocsView, { collectionId: COL, unsaved: new Set<string>(), onopenrequest, onopenexample });
    await find('collection-docs');
    const list = await openPage(REQ_C);
    await fireEvent.click(list);
    expect(onopenrequest).toHaveBeenCalledWith(REQ_C);
    expect(onopenexample).not.toHaveBeenCalled();
  });

  it('ac17_f_clicking_an_example_calls_onopenexample', async () => {
    const onopenrequest = vi.fn();
    const onopenexample = vi.fn();
    render(DocsView, { collectionId: COL, unsaved: new Set<string>(), onopenrequest, onopenexample });
    await find('collection-docs');
    const list = await openPage(REQ_C);
    await fireEvent.click(await find('docs-example', list));
    expect(onopenexample).toHaveBeenCalledWith(EXAMPLE, REQ_C);
    expect(onopenrequest).not.toHaveBeenCalled();
  });
});

describe('AC-17.g empty collection', () => {
  it('ac17_g_no_folder_request_or_description_shows_docs_empty', async () => {
    backend([entry(COL, 'Collection', 'Empty', null)]);
    render(DocsView, { collectionId: COL, unsaved: new Set<string>(), onopenrequest: vi.fn(), onopenexample: vi.fn() });
    const docs = await find('collection-docs');
    await find('docs-empty', docs);
  });

  it('ac17_g_a_collection_with_requests_is_not_empty', async () => {
    render(DocsView, { collectionId: COL, unsaved: new Set<string>(), onopenrequest: vi.fn(), onopenexample: vi.fn() });
    const docs = await find('collection-docs');
    await waitFor(() => expect(endpoints(docs).length).toBeGreaterThan(0));
    expect(one('docs-empty', docs)).toBeNull();
  });

  it('ac17_g_a_collection_with_only_a_description_is_not_empty', async () => {
    backend([entry(COL, 'Collection', 'Notes', null, { description: 'Read me first' })]);
    render(DocsView, { collectionId: COL, unsaved: new Set<string>(), onopenrequest: vi.fn(), onopenexample: vi.fn() });
    const docs = await find('collection-docs');
    await waitFor(() => expect(docs.textContent).toContain('Read me first'));
    await settle();
    expect(one('docs-empty', docs)).toBeNull();
  });
});

describe('AC-17.h unsaved description', () => {
  it('ac17_h_shows_the_saved_text_and_an_unsaved_mark', async () => {
    render(DocsView, { collectionId: COL, unsaved: new Set([REQ_C]), onopenrequest: vi.fn(), onopenexample: vi.fn() });
    await find('collection-docs');
    const list = await openPage(REQ_C);
    await waitFor(() => expect(list.textContent).toContain('every'));
    expect(one('docs-unsaved', list)).not.toBeNull();
    const other = await openPage(REQ_A);
    expect(one('docs-unsaved', other)).toBeNull();
  });
});
