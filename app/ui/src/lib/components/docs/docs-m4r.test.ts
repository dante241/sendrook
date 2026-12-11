// The docs screen on the macOS design (AC-26.a, AC-26.b): the navigation column, the Edit / Preview
// switch in the toolbar and Export (format menu, then the save dialog), rendered directly with a mocked engine.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DocsEntry_Serialize, ExportFormat } from '../../bindings';
import { setLang, t } from '../../i18n';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { notify } from '../../stores/notify';
import { calls, mockCommands } from '../../../test/ipc-mock';
import DocsView from './DocsView.test.svelte';

const dialog = vi.hoisted(() => ({ save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

type Json = any;

const COL = '01HXDOCSC00000000000000C1';
const FOLDER = '01HXDOCSF00000000000000F1';
const REQ = '01HXDOCSR00000000000000R1';
const EXAMPLE = '01HXDOCSE00000000000000E1';

const one = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const text = (el: Element) => el.textContent?.replace(/\s+/g, ' ').trim() ?? '';

async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id, root);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

const settle = (ms = 20) => new Promise((r) => setTimeout(r, ms));

function entry(id: string, kind: 'Collection' | 'Folder' | 'Request', name: string, parent: string | null, over: Partial<DocsEntry_Serialize> = {}): DocsEntry_Serialize {
  return { id, parent, kind, name, description: '', method: null, url: null, examples: [], ...over };
}

const ENTRIES = [
  entry(COL, 'Collection', 'Shop API', null, { description: '# Shop' }),
  entry(FOLDER, 'Folder', 'Orders', COL),
  entry(REQ, 'Request', 'List orders', FOLDER, {
    method: 'GET',
    url: 'https://api.x/orders',
    description: '**Orders** of the shop, newest first.\n\nPaged by 50.',
    examples: [
      {
        id: EXAMPLE,
        request_id: REQ,
        name: 'Empty page',
        status: 200,
        reason: 'OK',
        preview: '{ "items": [] }',
        file: 'Shop API/Orders/list-orders.empty-page.example.yaml',
        saved_unix_ms: Date.UTC(2026, 11, 6, 12),
      },
    ],
  }),
];

const props = () => ({ collectionId: COL, unsaved: new Set<string>(), onopenrequest: vi.fn(), onopenexample: vi.fn() });

beforeEach(() => {
  setLang('en');
  notify.clear();
  dialog.save.mockReset();
  mockCommands({
    collection_docs: (a: Json) => ({ collection_id: a.id, entries: ENTRIES, next: null }),
    item_set_description: (a: Json) => ({ id: a.id, description: a.value }),
    collection_export: () => ({ path: '/tmp/shop.json', warnings: [] }),
  });
});

afterEach(() => cleanup());

describe('AC-26.a docs screen', () => {
  it('ac26_a_the_nav_lists_overview_folders_requests_and_examples_in_order', async () => {
    render(DocsView, props());
    const nav = await find('docs-nav', await find('docs-window'));
    await waitFor(() => expect(text(nav)).toContain('Empty page'));
    const t = text(nav);
    expect(t.indexOf('Overview')).toBeLessThan(t.indexOf('Orders'));
    expect(t.indexOf('Orders')).toBeLessThan(t.indexOf('List orders'));
    expect(t.indexOf('List orders')).toBeLessThan(t.indexOf('Empty page'));
    expect(text(nav)).toContain('1 example');
  });

  it('ac26_a_a_nav_example_opens_the_example', async () => {
    const p = props();
    render(DocsView, p);
    await fireEvent.click(await find('docs-nav-example'));
    expect(p.onopenexample).toHaveBeenCalledWith(EXAMPLE, REQ);
    expect(p.onopenrequest).not.toHaveBeenCalled();
  });

  it('ac26_a_the_toolbar_switch_edits_and_previews_the_collection_description', async () => {
    render(DocsView, props());
    const mode = await find('docs-mode');
    expect(Array.from(mode.querySelectorAll('button')).map(text)).toEqual(['Edit', 'Preview']);
    const docs = await find('collection-docs');
    await waitFor(() => expect(docs.querySelector('[data-testid="markdown-view"] h1')?.textContent).toBe('Shop'));
    expect(one('desc-edit', docs)).toBeNull();
    await fireEvent.click(one('docs-mode-edit', mode)!);
    const input = (await find('desc-input', docs)) as HTMLTextAreaElement;
    expect(input.value).toBe('# Shop');
    await fireEvent.click(one('docs-mode-preview', mode)!);
    await waitFor(() => expect(one('desc-input', docs)).toBeNull());
  });
});

describe('AC-26.a docs overview', () => {
  it('ac26_a_the_overview_lists_the_endpoints_and_the_examples_with_their_body', async () => {
    const p = props();
    render(DocsView, p);
    const docs = await find('collection-docs');
    const table = await find('docs-endpoints', docs);
    await waitFor(() => expect(table.querySelectorAll('tbody tr')).toHaveLength(1));
    const cells = Array.from(table.querySelectorAll('tbody td')).map(text);
    // Method, the path without the host, the first line of the description.
    expect(cells).toEqual(['GET', '/orders', 'Orders of the shop, newest first']);
    const card = await find('docs-overview-example', docs);
    expect(text(card)).toContain('200 OK');
    expect(text(card)).toContain('saved Dec 6');
    expect(text(card)).toContain('{ "items": [] }');
    expect(text(docs)).toContain('list-orders.empty-page.example.yaml');
    await fireEvent.click(card);
    expect(p.onopenexample).toHaveBeenCalledWith(EXAMPLE, REQ);
  });
});

describe('AC-26.b export', () => {
  /** Menus shown through the native backend. */
  let shown: MenuEntry[][] = [];

  beforeEach(() => {
    shown = [];
    setMenuBackend(async (items) => {
      shown.push(items);
    });
  });

  afterEach(() => setMenuBackend(null));

  /** Clicks Export and runs the Postman entry of the format menu it opens. */
  async function exportPostman() {
    await fireEvent.click(await find('docs-export'));
    const entry = await waitFor(() => {
      const found = shown.at(-1)?.find((e) => 'id' in e && e.id === 'docs-export-postman');
      if (!found || !('action' in found)) throw new Error('no docs-export-postman');
      return found;
    });
    await entry.action();
  }

  it('ac26_b_export_asks_for_a_file_then_exports_the_collection_once', async () => {
    dialog.save.mockResolvedValue('/tmp/shop.json');
    render(DocsView, props());
    await waitFor(() => expect(text(one('docs-nav')!)).toContain('Shop API'));
    await exportPostman();
    await waitFor(() => expect(calls('collection_export')).toHaveLength(1));
    expect(dialog.save).toHaveBeenCalledWith({
      defaultPath: 'shop-api.postman_collection.json',
      filters: [{ name: t('export-format-postman'), extensions: ['json'] }],
    });
    // The format is an `ExportFormat` value the engine deserialises (serde snake_case), not the variant name.
    const formats: ExportFormat[] = ['postman'];
    expect(formats).toContain((calls('collection_export')[0] as Json).format);
    expect(calls('collection_export')[0]).toEqual({ id: COL, format: 'postman', path: '/tmp/shop.json' });
  });

  it('ac26_b_a_cancelled_save_dialog_exports_nothing', async () => {
    dialog.save.mockResolvedValue(null);
    render(DocsView, props());
    await waitFor(() => expect(text(one('docs-nav')!)).toContain('Shop API'));
    await exportPostman();
    await waitFor(() => expect(dialog.save).toHaveBeenCalledTimes(1));
    await settle(60);
    expect(calls('collection_export')).toEqual([]);
  });
});
