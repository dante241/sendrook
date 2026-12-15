// The Import sheet's Format column for a source read by an importer plugin: the importer's label.
import { cleanup } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../i18n';
import { batch, item, mountReview, oneId, rowByKey, source, textOf } from './import-m4c-fixtures';

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(async () => null), save: vi.fn(async () => null) }));

beforeEach(() => setLang('en'));
afterEach(() => cleanup());

const pluginBatch = () =>
  batch([
    source('/d/thunder.json', 'thunder.json', 'plugin', [item('k-thunder', 'collection', 'Thunder', { requests: 1 })], {
      plugin: { id: 'thunder', label: 'Thunder Client' },
    }),
    source('/d/c.json', 'c.json', 'postman_collection', [item('k-postman', 'collection', 'Team', { requests: 2 })]),
  ]);

describe('importer plugin label', () => {
  it('names a plugin source by its importer and keeps built-in labels', async () => {
    await mountReview({ import_preview_paths: () => pluginBatch() });
    expect(textOf(oneId('import-row-format', rowByKey('k-thunder')))).toBe('Thunder Client (plugin)');
    expect(textOf(oneId('import-row-format', rowByKey('k-postman')))).toBe('Postman v2.1');
  });

  it('follows the language', async () => {
    setLang('vi');
    await mountReview({ import_preview_paths: () => pluginBatch() });
    expect(textOf(oneId('import-row-format', rowByKey('k-thunder')))).toBe('Thunder Client (từ plugin)');
  });
});
