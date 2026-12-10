// First-run panel: shown once over an active request tab, the send binding sends once and marks
// it seen, Skip/Esc mark it seen without sending, hidden when seen / no request tab / other
// windows, custom send binding (AC-32.b–f).
//
// | Clause  | Tests |
// | AC-32.b | ac32_b_panel_with_send_keys_hints_and_skip |
// | AC-32.c | ac32_c_send_binding_sends_once_and_marks_seen |
// | AC-32.d | ac32_d_skip_or_escape_marks_seen_without_send |
// | AC-32.e | ac32_e_hidden_when_seen, ac32_e_hidden_without_request_tab, ac32_e_never_in_settings_or_workspaces_window |
// | AC-32.f | ac32_f_custom_send_binding |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { MAC, boot, callCount, lastCall, one, openRequest, userSettings, type Json } from '../harness';
import { ID, bootEmpty, bootShop, calledTimes, click, find, gone, load, settle, text } from './helpers';

async function firstRun(patch: Json = {}) {
  await bootShop({ settings: userSettings({ onboarding_seen: false, ...patch }) });
  await openRequest(ID.list, true);
  return find('onboarding');
}

function seenWrites(): number {
  return callCount('settings_set');
}

describe('onboarding', () => {
  it('ac32_b_panel_with_send_keys_hints_and_skip', async () => {
    const panel = await firstRun();
    expect(panel.getAttribute('role')).toBe('dialog');
    expect(panel.querySelector('h1, h2, h3, [role="heading"], .ttl, .title')).not.toBeNull();
    const keys = await find('onboarding-send-keys', panel);
    expect(text(keys).replace(/\s+/g, '')).toBe(MAC ? '⌘↵' : 'Ctrl+↵');
    expect(text(panel)).toContain(MAC ? '⌘K' : 'Ctrl+K');
    expect(text(panel)).toContain(MAC ? '⌘/' : 'Ctrl+/');
    expect(one('onboarding-skip', panel)).not.toBeNull();
    expect(panel.contains(document.activeElement)).toBe(true);
  });

  it('ac32_c_send_binding_sends_once_and_marks_seen', async () => {
    const panel = await firstRun();
    const target = (document.activeElement as HTMLElement) ?? panel;
    await fireEvent.keyDown(target, { key: 'Enter', metaKey: MAC, ctrlKey: !MAC, bubbles: true });
    await gone('onboarding');
    await calledTimes('request_send', 1);
    await calledTimes('settings_set', 1);
    expect(lastCall('settings_set').settings.onboarding_seen).toBe(true);
    await settle(80);
    expect(callCount('request_send')).toBe(1);
  });

  it('ac32_d_skip_or_escape_marks_seen_without_send', async () => {
    await firstRun();
    await click('onboarding-skip');
    await gone('onboarding');
    await calledTimes('settings_set', 1);
    expect(lastCall('settings_set').settings.onboarding_seen).toBe(true);
    expect(callCount('request_send')).toBe(0);

    const panel = await firstRun();
    await fireEvent.keyDown(document.activeElement ?? panel, { key: 'Escape' });
    await gone('onboarding');
    await calledTimes('settings_set', 1);
    expect(lastCall('settings_set').settings.onboarding_seen).toBe(true);
    expect(callCount('request_send')).toBe(0);
  });

  it('ac32_e_hidden_when_seen', async () => {
    await bootShop({ settings: userSettings({ onboarding_seen: true }) });
    await openRequest(ID.list, true);
    await settle(150);
    expect(one('onboarding')).toBeNull();
  });

  it('ac32_e_hidden_without_request_tab', async () => {
    await bootEmpty({ settings: userSettings({ onboarding_seen: false, recent_workspaces: [] }) });
    await settle(150);
    expect(one('onboarding')).toBeNull();
    expect(seenWrites()).toBe(0);
  });

  it('ac32_e_hidden_in_an_open_workspace_until_a_request_tab_is_active', async () => {
    await bootShop({ settings: userSettings({ onboarding_seen: false }) });
    await find('sidebar');
    await settle(150);
    expect(one('onboarding')).toBeNull();
    expect(seenWrites()).toBe(0);
    await openRequest(ID.list, true);
    await find('onboarding');
  });

  it('ac32_e_never_in_settings_or_workspaces_window', async () => {
    for (const [file, view] of [
      ['SettingsWindow.svelte', 'settings'],
      ['WorkspacesWindow.svelte', 'workspaces'],
    ] as const) {
      const { default: app } = await load<{ default: Json }>(file);
      window.history.replaceState(null, '', `/?view=${view}`);
      await boot({ label: view, windowKey: view, settings: userSettings({ onboarding_seen: false }), handlers: { workspaces_list: () => [] } }, { app });
      await settle(150);
      expect(one('onboarding'), view).toBeNull();
      expect(seenWrites(), view).toBe(0);
    }
    window.history.replaceState(null, '', '/');
  });

  it('ac32_f_custom_send_binding', async () => {
    const custom = { key: 'Enter', code: 'Enter', mod_key: true, alt: false, shift: true };
    const panel = await firstRun({ shortcuts: { send: [custom] } });
    const keys = await find('onboarding-send-keys', panel);
    expect(text(keys).replace(/\s+/g, '')).toBe(MAC ? '⇧⌘↵' : 'Ctrl+Shift+↵');
    await fireEvent.keyDown(document.activeElement ?? panel, { key: 'Enter', code: 'Enter', metaKey: MAC, ctrlKey: !MAC, shiftKey: true, bubbles: true });
    await calledTimes('request_send', 1);
    await settle(80);
    expect(callCount('request_send')).toBe(1);
  });
});
