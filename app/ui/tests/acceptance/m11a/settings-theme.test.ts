// The Theme row of Settings › Appearance. The old light/dark row is now labelled "Appearance". A second
// card holds the "Theme" pop-up with every catalog theme in order, a caption, and "Manage…" that opens
// the Extensions window. Picking a theme writes `color_theme`, and picking Default writes `null`. A
// theme with only one version disables the Appearance pop-up and shows why. `themes://changed` refreshes
// the list.
//
// | Clause  | Tests |
// | AC-22.a | ac22_a_* |
// | AC-22.b | ac22_b_* |
// | AC-22.c | ac22_c_* |
// | AC-22.d | ac22_d_* |
// | AC-22.e | ac22_e_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { appInfo, boot, lastCall, userSettings } from '../harness';
import {
  DEFAULT_ACTIVE,
  NORD_ACTIVE,
  backend,
  backendHandlers,
  callsOf,
  catalog,
  chooseText,
  closeWindow,
  entry,
  find,
  isDisabled,
  nameOf,
  one,
  optionTexts,
  resetBackend,
  selectOf,
  settle,
  shows,
  text,
  themesChanged,
  withFrost,
  type Json,
} from './helpers';

afterEach(closeWindow);

/** The Settings window on its Appearance section with `active` in use and `settings` stored. */
async function appearance(active: Json = DEFAULT_ACTIVE, settings: Json = userSettings({ onboarding_seen: true })): Promise<HTMLElement> {
  resetBackend({ catalog: catalog(undefined, active), settings });
  const app = await entry('SettingsWindow.svelte');
  window.history.replaceState(null, '', '/?view=settings');
  await boot(
    { label: 'settings', windowKey: 'settings', settings, info: appInfo({ platform: 'macos', color_theme: active }), handlers: backendHandlers() },
    { app },
  );
  const win = await find('settings-window');
  await fireEvent.click(await find('settings-section-appearance'));
  await find('settings-color-theme');
  await waitFor(() => expect(callsOf('theme_list').length).toBeGreaterThan(0));
  return win;
}

/** The `color_theme` of the last `settings_set` (`null` when unset). */
function writtenTheme(): Json {
  const s = lastCall('settings_set')?.settings;
  if (!s) throw new Error('no settings_set');
  return s.color_theme ?? null;
}

describe('AC-22 Settings › Appearance › Theme', () => {
  it('ac22_a_rows_labels_caption_and_catalog_order', async () => {
    const win = await appearance();
    expect(nameOf(selectOf(await find('settings-theme')))).toBe('Appearance');
    const theme = await find('settings-color-theme');
    expect(nameOf(selectOf(theme))).toBe('Theme');
    await shows('Installed from a theme file or plugin', win);
    await waitFor(() => expect(optionTexts(theme)).toEqual(['Sendrook Default', 'Nord']));
    expect(text(selectOf(theme).selectedOptions[0])).toBe('Sendrook Default');
  });

  it('ac22_b_choosing_nord_writes_its_id_and_default_writes_null', async () => {
    await appearance();
    const theme = await find('settings-color-theme');
    await chooseText(theme, 'Nord');
    await waitFor(() => expect(callsOf('settings_set').length).toBe(1));
    expect(writtenTheme()).toBe('builtin:nord');
    await settle(30);
    await chooseText(await find('settings-color-theme'), 'Sendrook Default');
    await waitFor(() => expect(callsOf('settings_set').length).toBe(2));
    expect(writtenTheme()).toBeNull();
  });

  it('ac22_c_manage_opens_the_extensions_window_on_themes', async () => {
    await appearance();
    const manage = await find('settings-color-theme-manage');
    expect(text(manage)).toBe('Manage…');
    await fireEvent.click(manage);
    await waitFor(() => expect(callsOf('window_open_extensions')).toEqual([{ item: 'themes' }]));
  });

  it('ac22_d_a_forced_theme_disables_appearance_keeps_the_stored_mode_and_says_why', async () => {
    await appearance(NORD_ACTIVE, userSettings({ onboarding_seen: true, theme: 'Light', color_theme: 'builtin:nord' }));
    const mode = await find('settings-theme');
    await waitFor(() => expect(isDisabled(mode)).toBe(true));
    expect(selectOf(mode).value).toBe('Light');
    const caption = await find('settings-theme-forced');
    expect(text(caption)).toBe('Nord has only a dark version');
    expect(text(selectOf(await find('settings-color-theme')).selectedOptions[0])).toBe('Nord');
  });

  it('ac22_d_appearance_is_enabled_without_forced_theme', async () => {
    await appearance();
    await settle(50);
    expect(isDisabled(await find('settings-theme'))).toBe(false);
    expect(one('settings-theme-forced')).toBeNull();
  });

  it('ac22_e_themes_changed_while_open_updates_the_pop_up', async () => {
    await appearance();
    const theme = await find('settings-color-theme');
    await waitFor(() => expect(optionTexts(theme)).toEqual(['Sendrook Default', 'Nord']));
    backend.catalog = withFrost();
    await themesChanged(backend.catalog);
    await waitFor(() => expect(optionTexts(selectOf(one('settings-color-theme')!))).toEqual(['Sendrook Default', 'Nord', 'Frost']));
  });
});
