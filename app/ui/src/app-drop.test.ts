// Files dropped on the main window open the Import sheet on the review of the dropped paths.
//
// Clause → test:
//   AC-15.c  leave hides the overlay and sends nothing
//   AC-15.d  drop hides the overlay, previews the paths once and opens the sheet on Review, "Dropped…"
//   AC-15.e  a drop while the Import sheet is open previews the old and new paths in the same sheet
//   AC-15.f  without a workspace, or with another sheet open, nothing shows and nothing is sent
//   AC-15.g  HTML5 drag events inside the page do not show the overlay
//   AC-15.k  enter/drop without paths are ignored (a shown overlay hides on that drop)

import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { executeCommand } from './lib/commands';
import { setLang } from './lib/i18n';
import { artboardBatch } from './lib/components/import/import-m4c-batches';
import { allId, emit, installDrop, mountApp, oneId, previews, textOf, uninstallDrop } from './lib/import/drop-test-app';

const DROP = '/Users/ann/Downloads/drop';
const MORE = '/Users/ann/Downloads/extra.har';

beforeEach(() => {
  setLang('en');
  installDrop();
});

afterEach(() => {
  cleanup();
  uninstallDrop();
});

async function reviewOpen() {
  await waitFor(() => expect(oneId('import-step-review')?.getAttribute('aria-pressed')).toBe('true'));
}

/** Row keys of the batch `mountApp`'s `import_preview_paths` answers: one Import row per item, in source order. */
const BATCH_KEYS = (artboardBatch().sources as Array<{ items: Array<{ key: string }> }>).flatMap((s) =>
  s.items.map((i) => i.key),
);

describe('drop to import', () => {
  it('ac15_c leave hides the overlay and sends nothing', async () => {
    await mountApp();
    await emit({ type: 'enter', paths: [DROP] });
    expect(oneId('drop-overlay')).not.toBeNull();
    await emit({ type: 'leave' });
    expect(oneId('drop-overlay')).toBeNull();
    expect(previews()).toHaveLength(0);
  });

  it('ac15_d drop previews the paths once and opens the sheet on Review', async () => {
    await mountApp();
    await emit({ type: 'enter', paths: [DROP] });
    await emit({ type: 'drop', paths: [DROP] });
    expect(oneId('drop-overlay')).toBeNull();
    await reviewOpen();
    expect(previews()).toEqual([{ paths: [DROP] }]);
    expect(allId('import-dialog')).toHaveLength(1);
    expect(textOf(oneId('import-caption'))).toMatch(/^Dropped/);
    const rows = allId('import-row');
    expect(rows).toHaveLength(BATCH_KEYS.length);
    expect(rows.map((r) => r.dataset.key)).toEqual(BATCH_KEYS);
  });

  it('ac15_e a drop while the sheet is open adds to the same batch', async () => {
    await mountApp();
    await emit({ type: 'drop', paths: [DROP] });
    await reviewOpen();
    await emit({ type: 'enter', paths: [MORE] });
    await emit({ type: 'drop', paths: [MORE] });
    await waitFor(() => expect(previews()).toHaveLength(2));
    expect(previews()[1]).toEqual({ paths: [DROP, MORE] });
    expect(allId('import-dialog')).toHaveLength(1);
  });
});

describe('when a drop is not taken', () => {
  it('ac15_f without a workspace nothing shows and nothing is sent', async () => {
    await mountApp({ workspace: false });
    await emit({ type: 'enter', paths: [DROP] });
    expect(oneId('drop-overlay')).toBeNull();
    await emit({ type: 'drop', paths: [DROP] });
    expect(previews()).toHaveLength(0);
    expect(oneId('import-dialog')).toBeNull();
  });

  it('ac15_f with another sheet open nothing shows and nothing is sent', async () => {
    await mountApp();
    await executeCommand('cheatsheet');
    await waitFor(() => expect(oneId('cheatsheet')).not.toBeNull());
    await emit({ type: 'enter', paths: [DROP] });
    expect(oneId('drop-overlay')).toBeNull();
    await emit({ type: 'drop', paths: [DROP] });
    expect(previews()).toHaveLength(0);
    expect(oneId('import-dialog')).toBeNull();
  });

  it('ac15_g HTML5 drag events inside the page do not show the overlay', async () => {
    await mountApp();
    const target = document.body;
    await fireEvent.dragStart(target);
    await fireEvent.dragEnter(target);
    await fireEvent.dragOver(target);
    expect(oneId('drop-overlay')).toBeNull();
    await fireEvent.drop(target);
    expect(oneId('drop-overlay')).toBeNull();
    expect(previews()).toHaveLength(0);
  });

  it('ac15_k enter without paths shows nothing and sends nothing', async () => {
    await mountApp();
    await emit({ type: 'enter', paths: [] });
    expect(oneId('drop-overlay')).toBeNull();
    expect(previews()).toHaveLength(0);
  });

  it('ac15_k drop without paths hides the overlay, sends nothing and opens no sheet', async () => {
    await mountApp();
    await emit({ type: 'enter', paths: [DROP] });
    expect(oneId('drop-overlay')).not.toBeNull();
    await emit({ type: 'drop', paths: [] });
    expect(oneId('drop-overlay')).toBeNull();
    expect(previews()).toHaveLength(0);
    expect(oneId('import-dialog')).toBeNull();
  });
});
