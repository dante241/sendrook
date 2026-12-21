// The Update sheet of the main window: what it says, the auto-check box, Skip / Later / Install with
// progress and errors, empty notes, Vietnamese, and the pending update read when main mounts.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  AVAILABLE,
  CURRENT,
  NEW,
  callCount,
  closeAll,
  codeText,
  emitEvent,
  errorInfo,
  find,
  finishInstall,
  inputOf,
  installCall,
  isDisabled,
  one,
  openMain,
  openSheet,
  openWorkspaceWindow,
  progress,
  settingsWrites,
  settle,
  text,
  tr,
  updateInfo,
  updates,
  waitGone,
} from './helpers';

afterEach(closeAll);

const BUTTONS = ['update-skip', 'update-later', 'update-install'];

describe('AC-06.a sheet content', () => {
  it('ac06_a_available_event_opens_the_sheet_with_its_texts', async () => {
    const sheet = await openSheet();
    expect(text(await find('update-title', sheet))).toBe('A new version of Sendrook is available');
    expect(tr('en', 'update-title')).toBe('A new version of Sendrook is available');
    expect(text(await find('update-body', sheet))).toBe(`Sendrook ${NEW} is available. You have ${CURRENT}.`);
    const notes = text(await find('update-notes', sheet));
    expect(notes).toContain('Faster sends.');
    expect(notes).toContain('Fixed a crash on close');
    for (const id of BUTTONS) expect(one(id, sheet), id).not.toBeNull();
    expect(text(one('update-skip', sheet))).toBe('Skip This Version');
    expect(text(one('update-later', sheet))).toBe('Remind Me Later');
    expect(text(one('update-install', sheet))).toBe('Install and Relaunch');
  });
});

describe('AC-06.b auto-check box', () => {
  it('ac06_b_box_reflects_the_setting_on', async () => {
    const sheet = await openSheet({ updates: updates(true) });
    expect(inputOf(await find('update-auto-check', sheet)).checked).toBe(true);
    expect(text(sheet)).toContain('Check for updates automatically');
    expect(tr('en', 'update-auto-check')).toBe('Check for updates automatically');
  });

  it('ac06_b_box_reflects_the_setting_off', async () => {
    const sheet = await openSheet({ updates: updates(false) });
    expect(inputOf(await find('update-auto-check', sheet)).checked).toBe(false);
  });

  it('ac06_b_unticking_writes_check_false', async () => {
    const sheet = await openSheet({ updates: updates(true) });
    await fireEvent.click(inputOf(await find('update-auto-check', sheet)));
    await waitFor(() => expect(callCount('settings_set')).toBe(1));
    expect(settingsWrites()[0].updates.check).toBe(false);
  });
});

describe('AC-06.c skip', () => {
  it('ac06_c_skip_saves_the_version_and_closes', async () => {
    const sheet = await openSheet({ updates: updates(true) });
    await fireEvent.click(await find('update-skip', sheet));
    await waitFor(() => expect(callCount('settings_set')).toBe(1));
    expect(settingsWrites()[0].updates.skipped_version).toBe(NEW);
    expect(settingsWrites()[0].updates.check).toBe(true);
    await waitGone('update-sheet');
    await settle(60);
    expect(callCount('settings_set')).toBe(1);
    expect(callCount('update_install')).toBe(0);
  });
});

describe('AC-06.d later', () => {
  it('ac06_d_later_closes_without_writes_or_install', async () => {
    const sheet = await openSheet();
    await fireEvent.click(await find('update-later', sheet));
    await waitGone('update-sheet');
    await settle(60);
    expect(callCount('settings_set')).toBe(0);
    expect(callCount('update_install')).toBe(0);
  });
});

describe('AC-06.e install', () => {
  it('ac06_e_install_calls_once_and_shows_progress_with_buttons_locked', async () => {
    const sheet = await openSheet();
    await fireEvent.click(await find('update-install', sheet));
    await installCall();
    expect(callCount('update_install')).toBe(1);
    await progress(150_000, 300_000);
    const bar = await find('update-progress');
    expect(bar.getAttribute('role')).toBe('progressbar');
    await waitFor(() => expect(bar.getAttribute('aria-valuenow')).toBe('50'));
    for (const id of BUTTONS) expect(isDisabled(one(id)!), `${id} enabled while downloading`).toBe(true);
    await fireEvent.click(one('update-install')!);
    await settle();
    expect(callCount('update_install')).toBe(1);
  });

  it('ac06_e_progress_rounds_down', async () => {
    const sheet = await openSheet();
    await fireEvent.click(await find('update-install', sheet));
    await progress(299_999, 300_000);
    await waitFor(() => expect((one('update-progress') as HTMLElement).getAttribute('aria-valuenow')).toBe('99'));
  });

  it('ac06_e_unknown_total_has_no_value', async () => {
    const sheet = await openSheet();
    await fireEvent.click(await find('update-install', sheet));
    await progress(1_000, null);
    const bar = await find('update-progress');
    expect(bar.getAttribute('role')).toBe('progressbar');
    expect(bar.hasAttribute('aria-valuenow')).toBe(false);
  });
});

describe('AC-06.f install error', () => {
  it('ac06_f_signature_error_is_shown_and_install_reenabled', async () => {
    const sheet = await openSheet();
    await fireEvent.click(await find('update-install', sheet));
    await finishInstall(errorInfo('update.signature_invalid'));
    const shown = await find('update-error');
    const want = codeText('en', 'update.signature_invalid');
    expect(want).not.toBe('update-signature_invalid');
    expect(text(shown)).toContain(want);
    expect(one('update-sheet')).not.toBeNull();
    await waitFor(() => expect(isDisabled(one('update-install')!)).toBe(false));
  });
});

describe('AC-06.g empty notes', () => {
  it('ac06_g_empty_notes_hide_the_notes_box', async () => {
    await openSheet({}, updateInfo({ notes: '' }));
    expect(one('update-notes')).toBeNull();
  });

  it('ac06_g_null_notes_hide_the_notes_box', async () => {
    await openSheet({}, updateInfo({ notes: null }));
    expect(one('update-notes')).toBeNull();
  });
});

describe('AC-06.h Vietnamese', () => {
  it('ac06_h_vi_texts_come_from_vi_update_ftl', async () => {
    const sheet = await openSheet({ lang: 'vi' });
    for (const [id, key] of [
      ['update-title', 'update-title'],
      ['update-skip', 'update-skip'],
      ['update-later', 'update-later'],
      ['update-install', 'update-install'],
    ]) {
      const vi = tr('vi', key);
      expect(vi, key).not.toBe(tr('en', key));
      expect(text(await find(id, sheet)), id).toBe(vi);
    }
    expect(text(await find('update-body', sheet))).toBe(tr('vi', 'update-body', { version: NEW, current: CURRENT }));
  });
});

describe('AC-06.i pending update at mount', () => {
  it('ac06_i_pending_update_opens_the_sheet_without_event', async () => {
    await openMain({ pending: updateInfo() });
    expect(callCount('update_pending')).toBe(1);
    const sheet = await find('update-sheet');
    expect(text(await find('update-body', sheet))).toBe(`Sendrook ${NEW} is available. You have ${CURRENT}.`);
  });

  it('ac06_i_no_pending_update_no_sheet', async () => {
    await openMain({ pending: null });
    await settle(100);
    expect(one('update-sheet')).toBeNull();
  });

  it('ac06_i_sheet_never_mounts_outside_main', async () => {
    await openWorkspaceWindow({ pending: updateInfo() });
    await emitEvent(AVAILABLE, updateInfo());
    await settle(100);
    expect(one('update-sheet')).toBeNull();
  });
});
