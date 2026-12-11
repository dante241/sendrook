// The Import sheet's Format and Requests columns for every source format, and an environment row without a rename.
//
// | Clause  | Test |
// |---------|------|
// | AC-14.d | an environment row without `rename` reads `Environment "Local"` |
// | AC-14.e | format labels of all ten formats, a pasted cURL batch's label, request counts (empty for env/globals) |
import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../i18n';
import { allFormatsBatch, mount, mountReview, oneId, rowByKey, rowKeys, rows, textOf } from './import-m4c-fixtures';

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(async () => null), save: vi.fn(async () => null) }));

/** AC-14.e labels, in the order of `allFormatsBatch`'s sources. */
const LABELS = [
  'Postman v2.1',
  'Postman env',
  'Postman globals',
  'Bruno',
  'Swagger 2.0',
  'HAR 1.2',
  'OpenAPI 3',
  'Insomnia v4',
  'Insomnia v5',
  'cURL',
];

beforeEach(() => setLang('en'));
afterEach(() => cleanup());

const cell = (key: string, id: string) => textOf(oneId(id, rowByKey(key)));

describe('AC-14 format column', () => {
  it('ac14_d an environment without a rename reads Environment "Local"', async () => {
    await mountReview({ import_preview_paths: () => allFormatsBatch() });
    const local = textOf(rowByKey('k-postman_environment'));
    expect(local).toMatch(/Environment\s*["“]Local["”]/);
    expect(local).not.toContain('→');
  });

  it('ac14_e format labels of every source format and request counts', async () => {
    await mountReview();
    expect(rowKeys().map((k) => cell(k, 'import-row-requests'))).toEqual(['36', '', '', '12', '19', '143']);
    cleanup();
    await mountReview({ import_preview_paths: () => allFormatsBatch() });
    expect(rowKeys().map((k) => cell(k, 'import-row-format'))).toEqual(LABELS);
  });

  it('ac14_e a pasted cURL batch is labelled cURL', async () => {
    mount();
    await fireEvent.input(oneId('import-text')!, { target: { value: 'curl https://x.test' } });
    await fireEvent.click(oneId('import-preview-text')!);
    await waitFor(() => expect(rows()).toHaveLength(1));
    expect(cell('k-text', 'import-row-format')).toBe('cURL');
  });
});
