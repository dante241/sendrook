// "Check for Updates…": the catalog command and its palette row, the run from the app menu even with the
// switch off, the up-to-date notice, the sheet for a found (even skipped) version, the coded error, and the
// command listed but disabled outside main.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { activate, openPalette, option, paletteInput, query } from '../m2/helpers';
import {
  CURRENT,
  NEW,
  callCount,
  closeAll,
  codeText,
  emitEvent,
  errorInfo,
  find,
  isDisabled,
  load,
  one,
  openMain,
  openWorkspaceWindow,
  settle,
  text,
  tr,
  updateInfo,
  updates,
  type Json,
} from './helpers';

afterEach(closeAll);

const runFromMenu = () => emitEvent('menu://command', { command: 'update-check' }, 'main');

describe('AC-07.a catalog and palette', () => {
  it('ac07_a_update_check_is_a_catalog_command', async () => {
    const commands = await load<Json>('lib/commands.ts');
    expect(commands.COMMAND_IDS).toContain('update-check');
  });

  it('ac07_a_label_has_en_and_vi', () => {
    for (const key of ['palette-cmd-update-check', 'shortcuts-cmd-update-check']) {
      const en = tr('en', key);
      expect(en, key).not.toBe(key);
      expect(tr('vi', key), key).not.toBe(en);
    }
  });

  it('ac07_a_palette_lists_and_runs_update_check', async () => {
    await openMain({ check: null });
    await openPalette();
    await query('>Check for Updates');
    const row = await waitFor(() => {
      const o = option('update-check');
      if (!o) throw new Error('no update-check row');
      return o;
    });
    expect(text(row)).toContain(tr('en', 'palette-cmd-update-check'));
    await activate(row);
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    await waitFor(() => expect(callCount('update_check')).toBe(1));
  });
});

describe('AC-07.c runs even when switched off', () => {
  it('ac07_c_menu_command_checks_once_with_switch_off', async () => {
    await openMain({ updates: updates(false), check: null });
    await runFromMenu();
    await waitFor(() => expect(callCount('update_check')).toBe(1));
    await settle(60);
    expect(callCount('update_check')).toBe(1);
  });
});

describe('AC-07.d up to date', () => {
  it('ac07_d_null_shows_the_latest_version_notice', async () => {
    await openMain({ check: null });
    await runFromMenu();
    const note = await find('update-up-to-date');
    expect(text(note)).toContain(`Sendrook ${CURRENT} is the latest version.`);
    expect(tr('en', 'update-up-to-date', { version: CURRENT })).toBe(`Sendrook ${CURRENT} is the latest version.`);
    expect(one('update-sheet')).toBeNull();
  });
});

describe('AC-07.e update found', () => {
  it('ac07_e_found_version_opens_the_sheet', async () => {
    await openMain({ check: updateInfo() });
    await runFromMenu();
    const sheet = await find('update-sheet');
    expect(text(await find('update-body', sheet))).toBe(`Sendrook ${NEW} is available. You have ${CURRENT}.`);
  });

  it('ac07_e_skipped_version_still_opens_the_sheet', async () => {
    await openMain({ updates: updates(true, NEW), check: updateInfo() });
    await runFromMenu();
    await find('update-sheet');
  });
});

describe('AC-07.f check error', () => {
  it('ac07_f_check_failed_shows_its_message', async () => {
    await openMain({ check: { error: errorInfo('update.check_failed', { reason: 'connection refused' }) } });
    await runFromMenu();
    const shown = await find('update-error');
    const want = codeText('en', 'update.check_failed', { reason: 'connection refused' });
    expect(want).not.toBe('update-check_failed');
    expect(text(shown)).toContain(want);
  });
});

describe('AC-07.h outside main', () => {
  it('ac07_h_workspace_window_lists_update_check_disabled', async () => {
    await openWorkspaceWindow({ check: null });
    await openPalette();
    await query('>Check for Updates');
    const row = await waitFor(() => {
      const o = option('update-check');
      if (!o) throw new Error('no update-check row');
      return o;
    });
    expect(isDisabled(row)).toBe(true);
  });
});
