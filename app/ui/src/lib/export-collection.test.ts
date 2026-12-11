// Collection export flow `exportCollection(id, name, format)` and its file table `EXPORT_FILES`.
// Clauses: AC-16.b (HAR: save dialog `users.har` + HAR filter, then `collection_export` once),
// AC-16.c (OpenAPI 3 `.openapi.yaml`/`yaml`, Postman `.postman_collection.json`/`json`),
// AC-16.e (`export-done` status with format + warning count, warnings passed through),
// AC-16.f (cancelled dialog: no IPC, no message; `export.write` failure: error card by code).
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../test/ipc-mock';
import type { Diagnostic, ExportFormat } from './bindings';
import { setLang, t } from './i18n';
import { notify } from './stores/notify';

/** The module's contract; declared here so the suite type-checks before the module exists. */
type ExportModule = {
  EXPORT_FILES: Record<ExportFormat, { suffix: string; ext: string }>;
  exportCollection(id: string, name: string, format: ExportFormat): Promise<void>;
};

type Json = any;

const picker = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: picker.open,
  save: picker.save,
}));

// Loaded by glob: a missing module fails each test's assertions instead of the whole file's import.
const mod = Object.values(import.meta.glob<ExportModule>('./export-collection.ts', { eager: true }))[0];

const ID = '01HZZZZZZZZZZZZZZZZZZZZZZZ';
const WARNING: Diagnostic = {
  code: 'export.field_dropped',
  args: { location: 'Users / Login' },
  message: 'dropped',
};

function exporter() {
  if (!mod) throw new Error('lib/export-collection.ts does not exist');
  return mod;
}

/** Engine double: `collection_export` answers with `warnings`, or throws `error`. */
function engine(warnings: Diagnostic[] = [], error?: Json) {
  mockCommands({
    collection_export: (a: Json) => {
      if (error) throw error;
      return { path: a.path, bytes: 128, warnings };
    },
  });
}

const exports = () => calls('collection_export') as Json[];

beforeEach(() => {
  setLang('en');
  notify.clear();
  picker.save.mockReset();
});

afterEach(() => notify.clear());

describe('EXPORT_FILES', () => {
  it('names the suffix and extension of every format', () => {
    expect(exporter().EXPORT_FILES).toEqual({
      postman: { suffix: '.postman_collection.json', ext: 'json' },
      openapi3: { suffix: '.openapi.yaml', ext: 'yaml' },
      har: { suffix: '.har', ext: 'har' },
    });
  });
});

describe('exportCollection', () => {
  it('HAR: asks to save users.har with the HAR filter, then exports once to that path', async () => {
    engine();
    picker.save.mockResolvedValue('/tmp/out/users.har');
    await exporter().exportCollection(ID, 'Users', 'har');
    expect(picker.save).toHaveBeenCalledTimes(1);
    expect(picker.save).toHaveBeenCalledWith({
      defaultPath: 'users.har',
      filters: [{ name: 'HAR', extensions: ['har'] }],
    });
    expect(exports()).toEqual([{ id: ID, format: 'har', path: '/tmp/out/users.har' }]);
  });

  it.each([
    ['openapi3', 'users.openapi.yaml', 'yaml'],
    ['postman', 'users.postman_collection.json', 'json'],
  ] as [ExportFormat, string, string][])('%s: default path %s with the %s filter', async (format, file, ext) => {
    engine();
    picker.save.mockResolvedValue(`/tmp/out/${file}`);
    await exporter().exportCollection(ID, 'Users', format);
    expect(picker.save).toHaveBeenCalledWith({
      defaultPath: file,
      filters: [{ name: t(`export-format-${format}`), extensions: [ext] }],
    });
    expect(exports()).toEqual([{ id: ID, format, path: `/tmp/out/${file}` }]);
  });

  it('the default file name is the collection name as a slug', async () => {
    engine();
    picker.save.mockResolvedValue(null);
    await exporter().exportCollection(ID, 'Shop API', 'har');
    expect(picker.save.mock.calls[0][0].defaultPath).toBe('shop-api.har');
  });

  it('no warnings: an export-done message with the format and 0 warnings', async () => {
    engine();
    picker.save.mockResolvedValue('/tmp/out/users.har');
    await exporter().exportCollection(ID, 'Users', 'har');
    const status = get(notify.current);
    expect(status?.key).toBe('export-done');
    expect(status?.args).toEqual({
      format: t('export-format-har'),
      warnings: 0,
    });
    expect(status?.warnings).toEqual([]);
  });

  it('warnings: the message counts them and carries the engine warnings as they came', async () => {
    engine([WARNING, WARNING]);
    picker.save.mockResolvedValue('/tmp/out/users.openapi.yaml');
    await exporter().exportCollection(ID, 'Users', 'openapi3');
    const status = get(notify.current);
    expect(status?.key).toBe('export-done');
    expect(status?.args).toEqual({
      format: t('export-format-openapi3'),
      warnings: 2,
    });
    expect(status?.warnings).toEqual([WARNING, WARNING]);
  });

  it('a cancelled save dialog exports nothing and shows no message', async () => {
    engine();
    picker.save.mockResolvedValue(null);
    await exporter().exportCollection(ID, 'Users', 'har');
    expect(exports()).toEqual([]);
    expect(get(notify.current)).toBeNull();
    expect(get(notify.errors)).toEqual([]);
  });

  it('a failed write becomes an error card with the engine code', async () => {
    engine([], {
      code: 'export.write',
      message: 'denied',
      detail: { path: '/tmp/out/users.har' },
    });
    picker.save.mockResolvedValue('/tmp/out/users.har');
    await exporter().exportCollection(ID, 'Users', 'har');
    expect(get(notify.errors).map((e) => e.error.code)).toEqual(['export.write']);
    expect(get(notify.current)).toBeNull();
  });
});
