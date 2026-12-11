// Export from the docs toolbar, rendered directly with a mocked engine.
// Clauses: AC-16.d (`docs-export` opens a menu of `docs-export-postman`, `docs-export-openapi3`,
// `docs-export-har` that runs the same save flow for the collection on display).
import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DocsEntry_Serialize } from '../../bindings';
import { setLang, t } from '../../i18n';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { notify } from '../../stores/notify';
import { calls, mockCommands } from '../../../test/ipc-mock';
import DocsView from './DocsView.test.svelte';

const dialog = vi.hoisted(() => ({ save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

type Json = any;

const COL = '01HXDOCSC00000000000000C1';
const CHOICES = ['docs-export-postman', 'docs-export-openapi3', 'docs-export-har'];
const one = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);

const ENTRIES: DocsEntry_Serialize[] = [
  {
    id: COL,
    parent: null,
    kind: 'Collection',
    name: 'Shop API',
    description: '',
    method: null,
    url: null,
    examples: [],
  },
];

/** Menus shown through the native backend since the test started. */
let shown: MenuEntry[][] = [];

/** The export choices on screen: the native menu's entries, or elements of an in-page menu. */
async function choices(): Promise<Map<string, () => unknown>> {
  return waitFor(() => {
    const out = new Map<string, () => unknown>();
    for (const entry of shown.at(-1) ?? []) {
      if ('id' in entry && 'action' in entry) out.set(entry.id, entry.action);
    }
    for (const id of CHOICES) {
      const el = one(id);
      if (el && !out.has(id)) out.set(id, () => fireEvent.click(el));
    }
    if (out.size === 0) throw new Error('docs-export opened no menu');
    return out;
  });
}

async function openExport(): Promise<Map<string, () => unknown>> {
  render(DocsView, {
    collectionId: COL,
    unsaved: new Set<string>(),
    onopenrequest: vi.fn(),
    onopenexample: vi.fn(),
  });
  await waitFor(() => expect(one('docs-nav')?.textContent).toContain('Shop API'));
  await fireEvent.click(one('docs-export')!);
  return choices();
}

beforeEach(() => {
  setLang('en');
  notify.clear();
  dialog.save.mockReset();
  shown = [];
  setMenuBackend(async (items) => {
    shown.push(items);
  });
  mockCommands({
    collection_docs: (a: Json) => ({
      collection_id: a.id,
      entries: ENTRIES,
      next: null,
    }),
    collection_export: (a: Json) => ({ path: a.path, bytes: 64, warnings: [] }),
  });
});

afterEach(() => {
  setMenuBackend(null);
  cleanup();
});

describe('AC-16.d docs export menu', () => {
  it('docs-export offers exactly the three formats', async () => {
    const menu = await openExport();
    expect([...menu.keys()]).toEqual(CHOICES);
    expect(calls('collection_export')).toEqual([]);
  });

  for (const [id, format, file, ext] of [
    ['docs-export-postman', 'postman', 'shop-api.postman_collection.json', 'json'],
    ['docs-export-openapi3', 'openapi3', 'shop-api.openapi.yaml', 'yaml'],
    ['docs-export-har', 'har', 'shop-api.har', 'har'],
  ] as const) {
    it(`${id} saves ${file} and exports the collection on display once`, async () => {
      dialog.save.mockResolvedValue(`/tmp/${file}`);
      const menu = await openExport();
      await menu.get(id)?.();
      await waitFor(() => expect(calls('collection_export')).toHaveLength(1));
      expect(dialog.save).toHaveBeenCalledWith({
        defaultPath: file,
        filters: [{ name: t(`export-format-${format}`), extensions: [ext] }],
      });
      expect(calls('collection_export')).toEqual([{ id: COL, format, path: `/tmp/${file}` }]);
    });
  }
});
