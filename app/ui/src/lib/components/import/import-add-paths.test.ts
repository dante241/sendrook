// Paths added to the Import sheet (a drop on the open sheet) while a preview runs or after an import.
//
// | Clause  | Test |
// |---------|------|
// | AC-15.e | a drop while the preview is still running starts no second preview; the first batch is shown |
// | AC-15.e | a drop on the Done step previews a fresh batch of only the new paths and returns to Review |
// | AC-14.n | (Done step as M4) nothing already imported is previewed again, so it cannot be imported twice |
import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../i18n';
import {
  PICKED,
  artboardBatch,
  batch,
  callsOf,
  commitButton,
  item,
  mount,
  mountReview,
  oneId,
  rowKeys,
  rows,
  source,
} from './import-m4c-fixtures';

vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: vi.fn(async () => null),
  save: vi.fn(async () => null),
}));

const NEW = '/Users/ann/Downloads/more/billing.postman_collection.json';

/** A batch of only the new Billing source. */
const billingBatch = () =>
  batch(
    [
      source(NEW, 'billing.postman_collection.json', 'postman_collection', [
        item('k-billing', 'collection', 'Billing', { requests: 4 }),
      ]),
    ],
    { inputs: 1 },
  );

const artboardKeys = () => {
  const b = artboardBatch() as { sources: { items: { key: string }[] }[] };
  return b.sources.flatMap((s) => s.items.map((i) => i.key));
};

const settle = () => new Promise((r) => setTimeout(r, 30));

beforeEach(() => setLang('en'));
afterEach(() => cleanup());

describe('addPaths on the open Import sheet', () => {
  it('ac15_e a drop while the preview runs starts no second preview and the first batch is shown', async () => {
    let release!: (b: unknown) => void;
    const first = new Promise((r) => (release = r));
    let n = 0;
    const { sheet } = mount({
      paths: PICKED,
      handlers: {
        import_preview_paths: () => (n++ === 0 ? first : billingBatch()),
      },
    });
    await waitFor(() => expect(callsOf('import_preview_paths')).toHaveLength(1));

    await Promise.race([sheet.addPaths([NEW]), settle()]);
    await settle();
    expect(callsOf('import_preview_paths')).toEqual([{ paths: PICKED }]);

    release(artboardBatch());
    await waitFor(() => expect(rows().length).toBeGreaterThan(0));
    await settle();
    expect(rowKeys()).toEqual(artboardKeys());
    expect(callsOf('import_preview_paths')).toHaveLength(1);
  });

  it('ac15_e a drop on the Done step previews only the new paths and returns to Review', async () => {
    let n = 0;
    const { sheet } = await mountReview({
      import_preview_paths: () => (n++ === 0 ? artboardBatch() : billingBatch()),
    });
    await fireEvent.click(commitButton());
    await waitFor(() => expect(oneId('import-step-done')?.getAttribute('aria-pressed')).toBe('true'));

    await sheet.addPaths([NEW]);
    await waitFor(() => expect(callsOf('import_preview_paths')).toHaveLength(2));
    expect(callsOf('import_preview_paths')[1]).toEqual({ paths: [NEW] });
    await waitFor(() => expect(oneId('import-step-review')?.getAttribute('aria-pressed')).toBe('true'));
    expect(rowKeys()).toEqual(['k-billing']);

    await fireEvent.click(commitButton());
    await waitFor(() => expect(callsOf('import_commit')).toHaveLength(2));
    expect(callsOf('import_commit')[1].include).toEqual(['k-billing']);
  });
});
