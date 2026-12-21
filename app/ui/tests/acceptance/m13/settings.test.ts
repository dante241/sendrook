// The update switch of Settings > Privacy: on by default, its hint naming the only file called, writing
// `updates.check` while keeping the skipped version, found by search, and Vietnamese.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { callCount, closeAll, find, inputOf, load, openPrivacy, settingsWrites, settle, shown, text, tr, updates, type Json } from './helpers';

afterEach(closeAll);

describe('AC-08.a switch', () => {
  it('ac08_a_switch_is_on_by_default', async () => {
    const sw = await openPrivacy();
    expect(inputOf(sw).checked).toBe(true);
    expect(inputOf(sw).getAttribute('role')).toBe('switch');
  });

  it('ac08_a_switch_follows_the_setting', async () => {
    const sw = await openPrivacy({ updates: updates(false) });
    expect(inputOf(sw).checked).toBe(false);
  });
});

describe('AC-08.b hint', () => {
  it('ac08_b_hint_names_the_release_repository', async () => {
    await openPrivacy();
    const hint = tr('en', 'settings-updates-check-hint');
    expect(hint).toContain('github.com/dante241/sendrook');
    expect(text(document.body)).toContain(hint);
    expect(text(document.body)).toContain(tr('en', 'settings-updates-check'));
  });
});

describe('AC-08.c switching off', () => {
  it('ac08_c_off_writes_check_false_and_keeps_skipped_version', async () => {
    const sw = await openPrivacy({ updates: updates(true, '0.2.0') });
    await fireEvent.click(inputOf(sw));
    await waitFor(() => expect(callCount('settings_set')).toBe(1));
    expect(settingsWrites()[0].updates).toEqual({ check: false, skipped_version: '0.2.0' });
  });
});

describe('AC-08.d search', () => {
  it('ac08_d_privacy_rows_list_the_update_switch', async () => {
    const screen = await load<Json>('lib/components/settings/SettingsScreen.svelte');
    const privacy = screen.SECTIONS.find((s: Json) => s.id === 'privacy');
    expect(privacy.rows).toContain('settings-updates-check');
  });

  it('ac08_d_search_update_keeps_privacy', async () => {
    await openPrivacy();
    const box = await find('settings-search');
    const input = (box.matches('input') ? box : box.querySelector('input')) as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'update' } });
    await settle(60);
    const visible = () =>
      Array.from(document.querySelectorAll<HTMLElement>('[data-testid^="settings-section-"]'))
        .filter((s) => shown(s))
        .map((s) => s.dataset.testid);
    await waitFor(() => expect(visible()).toContain('settings-section-privacy'));
  });
});

describe('AC-08.e Vietnamese', () => {
  it('ac08_e_vi_label_comes_from_vi_settings_ftl', async () => {
    await openPrivacy({ lang: 'vi' });
    for (const key of ['settings-updates-check', 'settings-updates-check-hint']) {
      const vi = tr('vi', key);
      expect(vi, key).not.toBe(tr('en', key));
      expect(text(document.body)).toContain(vi);
    }
  });
});
