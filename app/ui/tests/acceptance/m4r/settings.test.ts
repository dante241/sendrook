// Settings as its own window: `?view=settings` mounts SettingsWindow without App, sections and
// search, changes applied at once (no Save), and the main window opening it through
// `window_open_settings` (AC-24.a UI side, AC-24.b–e).
//
// | Clause  | Tests |
// | AC-24.a | ac24_e_open_settings_and_edit_shortcuts_open_the_window (UI calls window_open_settings) |
// | AC-24.b | ac24_b_view_settings_mounts_the_window_not_the_app, ac24_b_sections_and_search |
// | AC-24.c | ac24_c_search_proxy_keeps_network_only |
// | AC-24.d | ac24_d_theme_change_saves_at_once_without_save_button |
// | AC-24.e | ac24_e_open_settings_and_edit_shortcuts_open_the_window |
//
// The section list ends with Assistant since M12A (AC-27.a).

import { fireEvent, waitFor } from '@testing-library/svelte';
import { mockWindows } from '@tauri-apps/api/mocks';
import { describe, expect, it } from 'vitest';
import { appInfo, boot, byTestId, lastCall, one, press, shown, userSettings, type Json } from '../harness';
import { network } from '../m3b/helpers';
import { bootEntry, bootShop, calledTimes, find, lastArg, load, resetPage, settle, text } from './helpers';

const SECTIONS = ['general', 'appearance', 'language', 'network', 'privacy', 'shortcuts', 'data', 'assistant'];

async function settingsWindow(): Promise<HTMLElement> {
  const { default: SettingsWindow } = await load<{ default: Json }>('SettingsWindow.svelte');
  window.history.replaceState(null, '', '/?view=settings');
  await boot({ label: 'settings', windowKey: 'settings', settings: userSettings({ network: network(), onboarding_seen: true }) }, { app: SettingsWindow });
  return find('settings-window');
}

const visibleSections = () => byTestId('settings-window')[0] && SECTIONS.filter((s) => shown(one(`settings-section-${s}`)));

async function search(q: string) {
  const el = await find('settings-search');
  const input = (el instanceof HTMLInputElement ? el : el.querySelector('input'))!;
  await fireEvent.input(input, { target: { value: q } });
  await settle(60);
}

describe('settings window', () => {
  it('ac24_b_sections_and_search', async () => {
    await settingsWindow();
    const ids = Array.from(document.querySelectorAll('[data-testid^="settings-section-"]')).map((e) => e.getAttribute('data-testid'));
    expect(ids).toEqual(SECTIONS.map((s) => `settings-section-${s}`));
    await search('theme');
    await waitFor(() => expect(visibleSections()).toEqual(['appearance']));
  });

  it('ac24_c_search_proxy_keeps_network_only', async () => {
    await settingsWindow();
    await search('proxy');
    await waitFor(() => expect(visibleSections()).toEqual(['network']));
  });

  it('ac24_d_theme_change_saves_at_once_without_save_button', async () => {
    await settingsWindow();
    await fireEvent.click(await find('settings-section-appearance'));
    const theme = await find('settings-theme');
    const select = theme instanceof HTMLSelectElement ? theme : theme.querySelector('select');
    if (select) {
      select.value = 'Dark';
      await fireEvent.change(select);
    } else {
      const dark = Array.from(theme.querySelectorAll<HTMLElement>('button, input')).find((b) => (b as HTMLInputElement).value === 'Dark' || /Dark/.test(text(b)) || b.dataset.value === 'Dark')!;
      await fireEvent.click(dark);
    }
    await calledTimes('settings_set', 1);
    expect(lastCall('settings_set').settings.theme).toBe('Dark');
    const labels = Array.from(document.querySelectorAll('button')).map((b) => text(b));
    expect(labels).not.toContain('Save');
  });

  it('ac24_e_open_settings_and_edit_shortcuts_open_the_window', async () => {
    await bootShop();
    press(',', { mod: true, code: 'Comma' }, document.body);
    await calledTimes('window_open_settings', 1);
    expect(one('settings-window')).toBeNull();
    expect(one('settings-screen')).toBeNull();
    const { executeCommand } = await load<Json>('lib/commands.ts');
    await executeCommand('edit-shortcuts');
    await calledTimes('window_open_settings', 2);
    expect(lastArg('window_open_settings', 'section')).toBe('shortcuts');
    expect(one('settings-window')).toBeNull();
  });
  it('ac24_b_view_settings_mounts_the_window_not_the_app', async () => {
    await bootEntry('?view=settings', async () => {
      const { mockCommands } = await load<Json>('test/ipc-mock.ts');
      mockWindows('settings');
      mockCommands({
        app_info: () => appInfo(),
        settings_get: () => ({ settings: userSettings({ network: network(), onboarding_seen: true }), revision: 0 }),
      });
    });
    await find('settings-window', document, 5000);
    expect(one('window')).toBeNull();
    expect(one('sidebar-tree')).toBeNull();
    resetPage();
  });

});
