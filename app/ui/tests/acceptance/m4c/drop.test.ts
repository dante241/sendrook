// AC-15 (native drop to import through a fake drop backend) and AC-14.b (the caption of a
// sheet opened from a drop, by platform). The real WebView drop and the Windows HTML5
// coexistence are checked by hand (AC-15.i, AC-15.j).

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ID, appInfo, arg, callCount, ipcLog, lastCall, one, openRequest, row, tr } from '../harness';
import { gone, runFromPalette } from '../m2/helpers';
import { bootEmpty } from '../m4r/helpers';
import { FakeDrop, PICKED, bootImport, find, importRows, openImport, settle, text } from './helpers';
import { formatViolation, source as cssSource, violations } from '../design-css';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

const TEAM = '/Users/ann/team.postman_collection.json';
const DROP = '/Users/ann/Downloads/drop';
const fake = new FakeDrop();

beforeEach(async () => {
  dialog.open.mockReset();
  await fake.install();
});

afterEach(async () => {
  await fake.uninstall();
});

/** Boots a workspace (on `platform`) and waits for the app to listen for drops. */
async function ready(platform = 'linux'): Promise<number> {
  await bootImport({}, { info: appInfo({ platform }) });
  await fake.listening();
  return ipcLog.length;
}

describe('AC-15 drop overlay', () => {
  it('ac15_a enter with one path shows the overlay with the file name', async () => {
    await ready();
    await fake.emit({ type: 'enter', paths: [TEAM] });
    const overlay = await find('drop-overlay');
    expect(overlay.getAttribute('role')).toBe('status');
    expect(text(one('drop-overlay-title', overlay))).toBe('Drop to import');
    expect(text(one('drop-overlay-title', overlay))).toBe(tr('en', 'import-drop-title'));
    expect(text(one('drop-overlay-caption', overlay))).toBe('team.postman_collection.json');
  });

  it('ac15_b enter with three paths: count and first name; dragging over sends no IPC', async () => {
    const before = await ready();
    await fake.emit({ type: 'enter', paths: [TEAM, '/x/b.har', '/x/c.bru'] });
    const caption = text(one('drop-overlay-caption', await find('drop-overlay')));
    expect(caption).toBe('3 files · team.postman_collection.json, …');
    expect(caption).toBe(tr('en', 'import-drop-caption', { count: 3, name: 'team.postman_collection.json' }));
    await fake.emit({ type: 'over' });
    await fake.emit({ type: 'over' });
    expect(ipcLog.length).toBe(before);
  });

  it('ac15_c leave hides the overlay without IPC', async () => {
    const before = await ready();
    await fake.emit({ type: 'enter', paths: [TEAM] });
    await find('drop-overlay');
    await fake.emit({ type: 'leave' });
    await gone('drop-overlay');
    expect(ipcLog.length).toBe(before);
  });

  it('ac15_d drop previews the paths once and opens the sheet at Review', async () => {
    await ready('macos');
    await fake.emit({ type: 'enter', paths: [DROP] });
    await find('drop-overlay');
    await fake.emit({ type: 'drop', paths: [DROP] });
    await gone('drop-overlay');
    await waitFor(() => expect(callCount('import_preview_paths')).toBe(1));
    expect(arg(lastCall('import_preview_paths'), 'paths')).toEqual([DROP]);
    await find('import-dialog');
    await find('import-step-review');
    await waitFor(() => expect(importRows().length).toBeGreaterThan(0));
    expect(text(await find('import-caption'))).toMatch(/^Dropped from Finder/);
    await settle(50);
    expect(callCount('import_preview_paths')).toBe(1);
  });

  it('ac15_e drop while the Import sheet is open adds to its paths, no second sheet', async () => {
    await ready();
    await openImport();
    dialog.open.mockResolvedValueOnce(PICKED);
    await fireEvent.click(await find('import-pick'));
    await waitFor(() => expect(callCount('import_preview_paths')).toBe(1));
    await fake.emit({ type: 'drop', paths: [DROP, PICKED[0]] });
    await waitFor(() => expect(callCount('import_preview_paths')).toBe(2));
    expect(arg(lastCall('import_preview_paths'), 'paths')).toEqual([...PICKED, DROP]);
    expect(document.querySelectorAll('[data-testid="import-dialog"]')).toHaveLength(1);
  });

  it('ac15_f no workspace (Welcome): no overlay, no IPC', async () => {
    await bootEmpty();
    await settle(50);
    const before = ipcLog.length;
    await fake.emit({ type: 'enter', paths: [TEAM] });
    await fake.emit({ type: 'drop', paths: [TEAM] });
    expect(one('drop-overlay')).toBeNull();
    expect(one('import-dialog')).toBeNull();
    expect(ipcLog.length).toBe(before);
  });

  it('ac15_f another sheet open (Code snippet): no overlay, no IPC, no Import sheet', async () => {
    await ready();
    await openRequest(ID.list);
    await runFromPalette('request-code');
    await find('snippet-dialog');
    await settle(50);
    const before = ipcLog.length;
    await fake.emit({ type: 'enter', paths: [TEAM] });
    await fake.emit({ type: 'drop', paths: [TEAM] });
    expect(one('drop-overlay')).toBeNull();
    expect(one('import-dialog')).toBeNull();
    expect(callCount('import_preview_paths')).toBe(0);
    expect(ipcLog.slice(before).filter((cmd) => cmd.startsWith('import_'))).toEqual([]);
  });

  it('ac15_g internal HTML5 drag on the sidebar never shows the overlay', async () => {
    await ready();
    const source = await row(ID.list);
    const target = await row(ID.del);
    await fireEvent.dragStart(source);
    await fireEvent.dragEnter(target);
    await fireEvent.dragOver(target);
    expect(one('drop-overlay')).toBeNull();
    await fireEvent.drop(target);
    await fireEvent.dragEnd(source);
    await settle(30);
    expect(one('drop-overlay')).toBeNull();
    expect(callCount('import_preview_paths')).toBe(0);
  });

  it('ac15_k empty paths are ignored: no overlay, no IPC, no sheet', async () => {
    const before = await ready();
    await fake.emit({ type: 'enter', paths: [] });
    expect(one('drop-overlay')).toBeNull();
    await fake.emit({ type: 'enter', paths: [TEAM] });
    await find('drop-overlay');
    await fake.emit({ type: 'drop', paths: [] });
    await gone('drop-overlay');
    expect(one('import-dialog')).toBeNull();
    expect(ipcLog.length).toBe(before);
  });
});

describe('AC-15.h overlay styling', () => {
  it('ac15_h the overlay styles only through tokens, the icon in --accent', () => {
    const file = 'lib/components/import/DropOverlay.svelte';
    const src = cssSource(file);
    expect(src).toContain('var(--accent)');
    expect(violations(file, src).map(formatViolation)).toEqual([]);
  });
});

describe('AC-14.b caption of a sheet opened from a drop', () => {
  it('ac14_b macos names Finder', async () => {
    await ready('macos');
    await fake.emit({ type: 'drop', paths: [DROP] });
    const caption = text(await find('import-caption'));
    expect(caption).toBe('Dropped from Finder · nothing is written until you click Import');
    expect(caption).toBe(tr('en', 'import-caption-dropped', { platform: 'macos' }));
  });

  it('ac14_b windows and linux do not name Finder', async () => {
    for (const platform of ['windows', 'linux']) {
      await ready(platform);
      await fake.emit({ type: 'drop', paths: [DROP] });
      const caption = text(await find('import-caption'));
      expect(caption, platform).toBe(tr('en', 'import-caption-dropped', { platform }));
      expect(caption, platform).not.toContain('Finder');
      expect(caption, platform).not.toBe(tr('en', 'import-hint'));
      await fake.uninstall();
      await fake.install();
    }
  });
});
