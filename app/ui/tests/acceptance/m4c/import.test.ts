// AC-14 (except the drop caption, see drop.test.ts) and AC-17.c (import.ftl): the
// multi-source Import sheet over a mocked `ImportBatch` — title, steps, one row per item
// with include checkbox / format label / request count, error rows, secrets, scripts and
// examples, prefixed warning locations, Add Files… through the native menu, Choose
// Files…/Folder…, and `import_commit` with the selected keys.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { arg, byTestId, callCount, lastCall, localeSources, menus, one, tr, typeInto, type Json } from '../harness';
import { hasKey, trCode } from '../m2/helpers';
import {
  DEFAULT_INCLUDE,
  PICKED,
  artboardBatch,
  batch,
  bootImport,
  checkOf,
  commitButton,
  find,
  isChecked,
  item,
  openImport,
  rowByKey,
  rowKeys,
  importRows,
  runEntry,
  settle,
  source,
  text,
  titleOf,
  toggle,
  warning,
} from './helpers';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

beforeEach(() => {
  dialog.open.mockReset();
  dialog.save.mockReset();
});

/** Opens the sheet and picks the artboard's four paths with Choose Files…; `rows` waits for at least one import row first. */
async function review(handlers: Record<string, (a: Json) => unknown> = {}, rows = true): Promise<HTMLElement> {
  await bootImport(handlers);
  const sheet = await openImport();
  dialog.open.mockResolvedValueOnce(PICKED);
  await fireEvent.click(await find('import-pick'));
  await waitFor(() => expect(callCount('import_preview_paths')).toBe(1));
  await find('import-step-review');
  if (rows) await waitFor(() => expect(importRows().length).toBeGreaterThan(0));
  return sheet;
}

async function addFiles(kind: 'files' | 'folder', picked: string[] | string | null): Promise<void> {
  const before = menus.length;
  dialog.open.mockResolvedValueOnce(picked);
  await fireEvent.click(await find('import-add-files'));
  const menu = await waitFor(() => {
    if (menus.length === before) throw new Error('Add Files… opened no menu');
    return menus[menus.length - 1];
  });
  expect((menu.items as Json[]).map((e) => e.id)).toEqual(['import-add-files-files', 'import-add-files-folder']);
  await runEntry(menu, `import-add-files-${kind}`);
}

describe('AC-14 review step', () => {
  it('ac14_a title counts inputs for paths and stays Import for pasted text', async () => {
    const sheet = await review();
    expect(titleOf(sheet)).toBe(tr('en', 'import-title-files', { count: 4 }));

    await bootImport();
    const pasted = await openImport();
    await typeInto(await find('import-text'), 'curl https://x.test');
    await fireEvent.click(await find('import-preview-text'));
    await waitFor(() => expect(callCount('import_preview_text')).toBe(1));
    await find('import-step-review');
    expect(titleOf(pasted)).toBe(tr('en', 'import-title'));
  });

  it('ac14_b not opened from a drop: the caption is the existing hint', async () => {
    await review();
    expect(text(await find('import-caption'))).toBe(tr('en', 'import-hint'));
  });

  it('ac14_c steps Source / Review / Done, at Review', async () => {
    const sheet = await review();
    const shown = text(sheet);
    for (const step of ['import-step-source', 'import-step-review', 'import-step-done']) {
      expect(shown).toContain(tr('en', step));
    }
    expect(one('import-step-review')).not.toBeNull();
  });

  it('ac14_d one row per item: collection name + file, indented environment and globals', async () => {
    await review();
    expect(rowKeys()).toEqual(['k-team', 'k-dev', 'k-globals', 'k-auth', 'k-pet', 'k-har']);
    const team = rowByKey('k-team');
    expect(team.dataset.kind).toBe('collection');
    expect(text(one('import-row-name', team))).toBe('Team API');
    expect(text(one('import-row-file', team))).toBe('team.postman_collection.json');
    expect(text(one('import-row-file', rowByKey('k-auth')))).toBe(tr('en', 'import-row-folder', { name: 'auth', count: 12 }));
    expect(text(one('import-row-file', rowByKey('k-auth')))).toBe('auth/ (12 .bru)');
    const dev = rowByKey('k-dev');
    expect(dev.dataset.kind).toBe('environment');
    expect(text(dev)).toContain(tr('en', 'import-row-environment', { name: 'dev', rename: 'Development (2)' }));
    expect(text(dev)).toContain('Environment "dev" → Development (2)');
    expect(text(rowByKey('k-globals'))).toContain('Globals · 5 variables');
    for (const key of ['k-dev', 'k-globals']) {
      expect(rowByKey(key).className, `${key} indented`).not.toBe(team.className);
    }
  });

  it('ac14_e format column uses the artboard labels; requests empty for env and globals', async () => {
    await review();
    const cells = (key: string) => [text(one('import-row-format', rowByKey(key))), text(one('import-row-requests', rowByKey(key)))];
    expect(cells('k-team')).toEqual(['Postman v2.1', '36']);
    expect(cells('k-dev')).toEqual(['Postman env', '']);
    expect(cells('k-globals')).toEqual(['Postman globals', '']);
    expect(cells('k-auth')).toEqual(['Bruno', '12']);
    expect(cells('k-pet')).toEqual(['Swagger 2.0', '19']);
    expect(cells('k-har')).toEqual(['HAR 1.2', '143']);
    const labels: [string, string][] = [
      ['open_api3', 'OpenAPI 3'],
      ['insomnia4', 'Insomnia v4'],
      ['insomnia5', 'Insomnia v5'],
      ['curl', 'cURL'],
    ];
    for (const [format, label] of labels) expect(tr('en', `import-format-${format}`)).toBe(label);
  });

  it('ac14_f include checkbox defaults to included_default; HAR row dimmed and off', async () => {
    await review();
    for (const key of DEFAULT_INCLUDE) expect(isChecked(checkOf(rowByKey(key))), key).toBe(true);
    const har = rowByKey('k-har');
    expect(isChecked(checkOf(har))).toBe(false);
    expect(har.dataset.dim).toBe('true');
    const check = one('import-row-check', har)!;
    const label = checkOf(har).getAttribute('aria-label') ?? check.getAttribute('aria-label');
    expect(label).toBe(tr('en', 'import-row-include', { name: 'Browser session' }));
  });

  it('ac14_g commit button counts requests of the selected rows', async () => {
    await review();
    expect(text(commitButton())).toBe(tr('en', 'import-commit-requests', { count: 67 }));
    expect(text(commitButton())).toBe('Import 67 Requests');
    await toggle('k-har');
    expect(text(commitButton())).toBe('Import 210 Requests');
    for (const key of [...DEFAULT_INCLUDE, 'k-har']) await toggle(key);
    expect(commitButton().disabled).toBe(true);
  });

  it('ac14_h a source error is one row with its code, no checkbox', async () => {
    const broken = source('/x/bad.json', 'bad.json', null, [], { error: { code: 'import.json', message: 'bad', detail: { line: '3', column: '9' } } });
    await review({ import_preview_paths: () => batch([...artboardBatch().sources, broken]) });
    const rows = byTestId('import-row-error');
    expect(rows).toHaveLength(1);
    expect(rows[0].dataset.code).toBe('import.json');
    expect(text(rows[0])).toContain(trCode('en', 'import.json', { line: '3', column: '9' }));
    expect(one('import-row-check', rows[0])).toBeNull();
  });

  it('ac14_i secrets count and names, scripts and examples totals', async () => {
    await review();
    expect(text(await find('import-secrets'))).toContain('4');
    expect(text(await find('import-secret-names'))).toBe('accessToken, clientSecret, apiKey, dbPassword');
    const se = text(await find('import-scripts-examples'));
    expect(se).toContain('14');
    expect(se).toContain('6');
  });

  it('ac14_j warning locations prefixed with the source unless they start with its collection', async () => {
    await review();
    const locations = byTestId('import-warning-location').map(text);
    expect(locations).toContain('Team API / Auth / Login');
    expect(locations).toContain(tr('en', 'import-warning-location', { source: 'auth', location: 'Users / List users' }));
    expect(locations).toContain('auth › Users / List users');
    expect(locations).toContain('dev.postman_environment.json');
    expect(locations).toContain('notes.txt');
    expect(locations).toHaveLength(4);
  });
});

describe('AC-14 adding and picking sources', () => {
  it('ac14_k Add Files… menu: files or folder re-previews the union of paths once; cancel does nothing', async () => {
    await review();
    await addFiles('files', ['/x/new.json', PICKED[2]]);
    await waitFor(() => expect(callCount('import_preview_paths')).toBe(2));
    expect(dialog.open.mock.calls.at(-1)?.[0]).toMatchObject({ multiple: true, directory: false });
    expect(arg(lastCall('import_preview_paths'), 'paths')).toEqual([...PICKED, '/x/new.json']);

    await addFiles('folder', '/x/dir');
    await waitFor(() => expect(callCount('import_preview_paths')).toBe(3));
    expect(dialog.open.mock.calls.at(-1)?.[0]).toMatchObject({ directory: true });
    expect(arg(lastCall('import_preview_paths'), 'paths')).toEqual([...PICKED, '/x/new.json', '/x/dir']);

    await addFiles('files', null);
    await settle(50);
    expect(callCount('import_preview_paths')).toBe(3);
  });

  it('ac14_l checkbox choices survive Add Files… (matched by path, kind and name); new rows default', async () => {
    let calls = 0;
    const fresh = source('/x/new.json', 'new.json', 'postman_collection', [item('k-new-2', 'collection', 'New API', { requests: 2 })]);
    await review({
      import_preview_paths: () => {
        calls += 1;
        if (calls === 1) return artboardBatch();
        const next = artboardBatch('-2');
        return { ...next, inputs: 5, sources: [...next.sources, fresh] };
      },
    });
    await toggle('k-har');
    await toggle('k-team');
    await addFiles('files', ['/x/new.json']);
    await waitFor(() => expect(rowKeys()).toContain('k-new-2'));
    expect(isChecked(checkOf(rowByKey('k-har-2')))).toBe(true);
    expect(isChecked(checkOf(rowByKey('k-team-2')))).toBe(false);
    expect(isChecked(checkOf(rowByKey('k-pet-2')))).toBe(true);
    expect(isChecked(checkOf(rowByKey('k-new-2')))).toBe(true);
  });

  it('ac14_m Source step: Choose Files…, Choose Folder…, pasted text', async () => {
    await bootImport();
    await openImport();
    dialog.open.mockResolvedValueOnce(null);
    await fireEvent.click(await find('import-pick'));
    await waitFor(() => expect(dialog.open).toHaveBeenCalledTimes(1));
    expect(dialog.open.mock.calls[0][0]).toMatchObject({ multiple: true });
    await settle(50);
    expect(callCount('import_preview_paths')).toBe(0);

    dialog.open.mockResolvedValueOnce('/x/dir');
    await fireEvent.click(await find('import-pick-folder'));
    await waitFor(() => expect(callCount('import_preview_paths')).toBe(1));
    expect(dialog.open.mock.calls[1][0]).toMatchObject({ directory: true });
    expect(arg(lastCall('import_preview_paths'), 'paths')).toEqual(['/x/dir']);

    await bootImport();
    await openImport();
    await typeInto(await find('import-text'), "curl https://x.test -H 'a: b'");
    await fireEvent.click(await find('import-preview-text'));
    await waitFor(() => expect(callCount('import_preview_text')).toBe(1));
    expect(arg(lastCall('import_preview_text'), 'text')).toBe("curl https://x.test -H 'a: b'");
  });

  it('ac14_n Import commits the selected keys in row order once', async () => {
    await review();
    await fireEvent.click(commitButton());
    await waitFor(() => expect(callCount('import_commit')).toBe(1));
    const call = lastCall('import_commit');
    expect(arg(call, 'id')).toBe(artboardBatch().id);
    expect(arg(call, 'parent')).toEqual('Workspace');
    expect(arg(call, 'include')).toEqual(DEFAULT_INCLUDE);
    expect(arg(call, 'expected_vars_revision')).toBe(5);
    await settle(50);
    expect(callCount('import_commit')).toBe(1);
  });

  it('ac14_o a batch with no source shows only warnings and cannot commit', async () => {
    await review(
      {
        import_preview_paths: () => batch([], { inputs: 1, warnings: [warning('import.file_skipped', { file: 'a.txt', reason: 'unknown_format' })] }),
      },
      false,
    );
    await waitFor(() => expect(byTestId('import-warning').length).toBeGreaterThan(0));
    expect(importRows()).toHaveLength(0);
    expect(commitButton().disabled).toBe(true);
  });
});

describe('AC-17.c import strings', () => {
  const KEYS = [
    'import-format-bruno',
    'import-format-har',
    'import-format-swagger2',
    'import-title-files',
    'import-caption-dropped',
    'import-pick',
    'import-pick-folder',
    'import-add-files',
    'import-add-files-files',
    'import-add-files-folder',
    'import-row-include',
    'import-row-folder',
    'import-row-environment',
    'import-row-globals',
    'import-scripts-examples-hint',
    'import-warning-location',
    'import-drop-title',
    'import-drop-caption',
  ];

  it('ac17_c new import keys exist in en and vi without an em dash', () => {
    for (const key of KEYS) {
      expect(hasKey('en', key), `en ${key}`).toBe(true);
      expect(hasKey('vi', key), `vi ${key}`).toBe(true);
    }
    for (const [path, src] of Object.entries(localeSources())) {
      if (path.endsWith('/import.ftl')) expect(src.includes('—'), path).toBe(false);
    }
    expect(tr('en', 'import-format-bruno')).toBe('Bruno');
    expect(tr('en', 'import-format-swagger2')).toBe('Swagger 2.0');
    expect(tr('en', 'import-format-har')).toBe('HAR 1.2');
    expect(tr('en', 'import-pick')).toBe('Choose Files…');
  });
});
