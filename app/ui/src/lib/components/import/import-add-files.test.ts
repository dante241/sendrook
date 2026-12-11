// Adding files to a batch, the Source step pickers and committing the selected items.
//
// | Clause  | Test |
// |---------|------|
// | AC-14.k | Add Files… menu: Files… / Folder… pickers, re-preview with the union of paths, cancel = no IPC |
// | AC-14.k | `addPaths` (a drop on the open sheet) re-previews with the union once |
// | AC-14.l | rows of earlier sources keep the user's choice, new rows follow included_default |
// | AC-14.m | Source step: Choose Files…, Choose Folder…, pasted text |
// | AC-14.n | Import commits the selected keys in row order once and shows Done; Undo and vars.stale_revision as M4 |
// | AC-14.o | a batch with no sources: empty table, warnings shown, Import disabled |
//
// Spec: steps use the existing Segmented (`aria-pressed` on the current step).
import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';
import { errorInfo } from '../../../../tests/acceptance/harness';
import { setLang, t } from '../../i18n';
import { env } from '../../stores/env';
import { notify } from '../../stores/notify';
import {
  BATCH_ID,
  DEFAULT_INCLUDE,
  FILE_SKIPPED,
  PICKED,
  REVISION,
  artboardBatch,
  batch,
  byId,
  callsOf,
  checkOf,
  commitButton,
  importReport,
  item,
  menus,
  mount,
  mountReview,
  oneId,
  rowKeys,
  rows,
  source,
  textOf,
  toggle,
} from './import-m4c-fixtures';

const picker = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: picker.open,
  save: vi.fn(async () => null),
}));

const NEW = '/Users/ann/Downloads/more/billing.postman_collection.json';

/** The artboard batch plus one new Billing source, as a re-preview answers. */
function grownBatch() {
  const grown = artboardBatch();
  grown.sources.push(
    source(NEW, 'billing.postman_collection.json', 'postman_collection', [
      item('k-billing', 'collection', 'Billing', { requests: 4 }),
    ]),
  );
  return { ...grown, inputs: 5 };
}

beforeEach(() => {
  setLang('en');
  picker.open.mockReset();
});
afterEach(() => cleanup());

// Spec (T10 contract): the native menu goes through openContextMenu with MenuEntry {id, label, action},
// recorded via setMenuBackend.
/** Opens the Add Files… menu and runs the choice `key`. */
async function addFiles(key: 'import-add-files-files' | 'import-add-files-folder') {
  const before = menus.length;
  await fireEvent.click(oneId('import-add-files')!);
  await waitFor(() => expect(menus.length).toBe(before + 1));
  // Whatever the entry shape: the actionable entries, matched by their label.
  const choices = (menus[menus.length - 1] as { label?: string; action?: () => unknown }[]).filter(
    (e) => typeof e.action === 'function',
  );
  expect(choices.map((e) => e.label)).toEqual([t('import-add-files-files'), t('import-add-files-folder')]);
  await choices.find((e) => e.label === t(key))!.action!();
}

describe('AC-14 adding files', () => {
  it('ac14_k Files… and Folder… re-preview the union of paths once; a cancelled picker calls nothing', async () => {
    await mountReview({ import_preview_paths: () => grownBatch() });
    picker.open.mockResolvedValueOnce([NEW, PICKED[2]]);
    await addFiles('import-add-files-files');
    expect(picker.open).toHaveBeenLastCalledWith(expect.objectContaining({ multiple: true, directory: false }));
    await waitFor(() => expect(callsOf('import_preview_paths')).toHaveLength(2));
    expect(callsOf('import_preview_paths')[1].paths).toEqual([...PICKED, NEW]);

    picker.open.mockResolvedValueOnce('/Users/ann/Downloads/more');
    await addFiles('import-add-files-folder');
    expect(picker.open).toHaveBeenLastCalledWith(expect.objectContaining({ directory: true }));
    await waitFor(() => expect(callsOf('import_preview_paths')).toHaveLength(3));
    expect(callsOf('import_preview_paths')[2].paths).toEqual([...PICKED, NEW, '/Users/ann/Downloads/more']);

    picker.open.mockResolvedValueOnce(null);
    await addFiles('import-add-files-files');
    await new Promise((r) => setTimeout(r, 30));
    expect(callsOf('import_preview_paths')).toHaveLength(3);
  });

  it('ac14_k addPaths re-previews with the union of paths once', async () => {
    const { sheet } = await mountReview({
      import_preview_paths: () => grownBatch(),
    });
    await sheet.addPaths([PICKED[0], NEW]);
    await waitFor(() => expect(callsOf('import_preview_paths')).toHaveLength(2));
    expect(callsOf('import_preview_paths')[1].paths).toEqual([...PICKED, NEW]);
  });

  it('ac14_l earlier rows keep the user choice, new rows follow included_default', async () => {
    let answer = artboardBatch();
    await mountReview({ import_preview_paths: () => answer });
    await toggle('k-har');
    await toggle('k-pet');
    // The re-preview gives every item a fresh key; the sheet matches rows by source path, kind and name.
    const grown = grownBatch();
    for (const s of grown.sources) for (const i of s.items) i.key = `${i.key}-2`;
    answer = grown;
    picker.open.mockResolvedValueOnce([NEW]);
    await addFiles('import-add-files-files');
    await waitFor(() => expect(rows()).toHaveLength(7));
    expect(rowKeys().map((k) => [k, checkOf(k).checked])).toEqual([
      ['k-team-2', true],
      ['k-dev-2', true],
      ['k-globals-2', true],
      ['k-auth-2', true],
      ['k-pet-2', false],
      ['k-har-2', true],
      ['k-billing-2', true],
    ]);
  });
});

describe('AC-14 source step and commit', () => {
  it('ac14_m Choose Files…, Choose Folder… and pasted text preview a batch', async () => {
    mount();
    expect(textOf(oneId('import-pick'))).toBe('Choose Files…');
    picker.open.mockResolvedValueOnce([PICKED[2]]);
    await fireEvent.click(oneId('import-pick')!);
    expect(picker.open).toHaveBeenLastCalledWith(expect.objectContaining({ multiple: true }));
    await waitFor(() => expect(callsOf('import_preview_paths')).toEqual([{ paths: [PICKED[2]] }]));
    cleanup();

    mount();
    picker.open.mockResolvedValueOnce(PICKED[1]);
    await fireEvent.click(oneId('import-pick-folder')!);
    expect(picker.open).toHaveBeenLastCalledWith(expect.objectContaining({ directory: true }));
    await waitFor(() => expect(callsOf('import_preview_paths')).toEqual([{ paths: [PICKED[1]] }]));
    cleanup();

    mount();
    await fireEvent.input(oneId('import-text')!, {
      target: { value: 'curl https://x.test' },
    });
    await fireEvent.click(oneId('import-preview-text')!);
    await waitFor(() => expect(callsOf('import_preview_text')).toEqual([{ text: 'curl https://x.test' }]));
  });

  it('ac14_n Import commits the selected keys in row order once and shows Done', async () => {
    await mountReview();
    await fireEvent.click(commitButton());
    await waitFor(() => expect(callsOf('import_commit')).toHaveLength(1));
    expect(callsOf('import_commit')[0]).toEqual({
      id: BATCH_ID,
      parent: 'Workspace',
      include: DEFAULT_INCLUDE,
      expectedVarsRevision: REVISION,
    });
    await waitFor(() => expect(oneId('import-step-done')?.getAttribute('aria-pressed')).toBe('true'));
  });

  it('ac14_n Undo of the import deletes exactly the created ids (as M4)', async () => {
    await mountReview({
      item_delete: () => ({ tree: importReport().tree, undo: 1, warnings: [] }),
    });
    await fireEvent.click(commitButton());
    await waitFor(() => expect(notify.canUndo()).toBe(true));
    expect(callsOf('item_delete')).toEqual([]);
    notify.undoLatest();
    await waitFor(() => expect(callsOf('item_delete')).toEqual([{ ids: importReport().created }]));
  });

  // Spec (T10 contract): "như M4" = Undo deletes via item_delete; vars.stale_revision → notify.error + env_list reload.
  it('ac14_n a stale vars revision reloads the environments and reports it without recommitting (as M4)', async () => {
    await mountReview({
      import_commit: () => {
        throw errorInfo('vars.stale_revision');
      },
    });
    await env.load(); // a loaded snapshot: the commit itself needs no load first
    const loadsBefore = callsOf('env_list').length;
    await fireEvent.click(commitButton());
    await waitFor(() => expect(callsOf('env_list').length).toBeGreaterThan(loadsBefore));
    expect(get(notify.errors).at(-1)?.error.code).toBe('vars.stale_revision');
    expect(callsOf('import_commit')).toHaveLength(1);
  });

  it('ac14_o a batch with no sources shows an empty table, its warnings and a disabled Import', async () => {
    mount({
      paths: ['/Users/ann/Downloads/notes.txt'],
      handlers: {
        import_preview_paths: () => batch([], { inputs: 1, warnings: [FILE_SKIPPED] }),
      },
    });
    await waitFor(() => expect(byId('import-warning')).toHaveLength(1));
    expect(rows()).toHaveLength(0);
    expect(commitButton().disabled).toBe(true);
    await fireEvent.click(commitButton());
    expect(callsOf('import_commit')).toHaveLength(0);
  });
});
