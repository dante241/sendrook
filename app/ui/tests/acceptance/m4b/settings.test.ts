// Settings › Data (data folder, history limits, cookies, clear history), the Workspaces
// window's History card, the data-folder notice of the main window, and the Fluent parity of
// the new UI strings.
//
// | Clause  | Tests |
// | AC-19.a | ac19_a_data_section_rows_and_privacy_without_data_dir |
// | AC-19.b | ac19_b_days_blur_saves_once_with_revision |
// | AC-19.c | ac19_c_zero_days_is_refused_inline |
// | AC-19.d | ac19_d_change_picks_folder_alerts_sets_and_restarts |
// | AC-19.e | ac19_e_cancelled_picker_or_invalid_target_does_not_restart |
// | AC-19.f | ac19_f_reset_only_when_custom_and_sets_null |
// | AC-19.g | ac19_g_reveal_and_cookies_manage, ac19_g_cookies_manage_disabled_without_main_window |
// | AC-19.h | ac19_h_clear_all_history_after_alert |
// | AC-19.i | ac19_i_workspace_history_card_and_clear |
// | AC-19.k | ac19_k_data_dir_warning_shown_only_when_present |
// | AC-19.l | ac19_l_history_unavailable_card_disables_clear |
// | AC-19.m | ac19_m_main_window_shows_the_notice_once |
// | AC-20.b | ac20_b_new_strings_exist_in_en_and_vi_without_dash_or_literals |
// AC-19.j is manual (native folder picker, Finder).

import { fireEvent, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { appInfo, boot, byTestId, callCount, errorInfo, lastCall, localeSources, one, tr, userSettings, type Json } from '../harness';
import { bootShop, calledTimes, click, find, lastArg, load, settle, text, uiSources } from '../m4r/helpers';
import { bootSettings, confirmAlert, dataSection, historyHandlers, inputOf, openWarnings, store } from './helpers';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn(), ask: vi.fn(), message: vi.fn(), confirm: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

beforeEach(() => {
  for (const f of Object.values(dialog)) f.mockReset();
});

const HISTORY = { max_days: 30, max_entries: 5000, max_body_bytes: 1048576, per_request: 10 };
const PICKED = '/Users/a/Data';
const REV = 5;

function settings(patch: Json = {}): Json {
  return userSettings({ onboarding_seen: true, history: HISTORY, data_dir: null, pending_data_dir: null, ...patch });
}

async function data(patch: Json = {}) {
  await bootSettings({
    settings: settings(patch.settings),
    revision: REV,
    info: appInfo({ data_dir_warnings: [], history_error: null, ...patch.info }),
    handlers: patch.handlers ?? {},
  });
  await dataSection();
}

const ROWS = [
  'settings-data-dir',
  'settings-history-days',
  'settings-history-entries',
  'settings-history-per-request',
  'settings-history-body-kb',
  'settings-cookies-manage',
  'settings-history-clear',
];

describe('settings data section', () => {
  it('ac19_a_data_section_rows_and_privacy_without_data_dir', async () => {
    await bootSettings({ settings: settings() });
    await fireEvent.click(await find('settings-section-privacy'));
    await settle();
    expect(one('settings-data-dir')).toBeNull();
    await dataSection();
    for (const id of ROWS) await find(id);
  });

  it('ac19_b_days_blur_saves_once_with_revision', async () => {
    await data();
    const input = inputOf(await find('settings-history-days'));
    await fireEvent.input(input, { target: { value: '7' } });
    await fireEvent.blur(input);
    await calledTimes('settings_set', 1);
    expect(lastCall('settings_set').settings.history.max_days).toBe(7);
    expect(lastArg('settings_set', 'expected_revision')).toBe(REV);
  });

  it('ac19_c_zero_days_is_refused_inline', async () => {
    await data();
    const row = await find('settings-history-days');
    const input = inputOf(row);
    await fireEvent.input(input, { target: { value: '0' } });
    await fireEvent.blur(input);
    await settle(100);
    expect(callCount('settings_set')).toBe(0);
    await waitFor(() => expect(input.getAttribute('aria-invalid')).toBe('true'));
    expect(text(document.body)).toMatch(/\b1\b[\s\S]*\b365\b/);
  });

  it('ac19_d_change_picks_folder_alerts_sets_and_restarts', async () => {
    dialog.open.mockResolvedValue(PICKED);
    await data({ handlers: { app_data_dir_set: (a: Json) => ({ target: a.path }), app_restart: () => null } });
    await click('settings-data-dir-change');
    await waitFor(() => expect(dialog.open).toHaveBeenCalledTimes(1));
    expect(dialog.open.mock.calls[0][0]).toMatchObject({ directory: true });
    const alert = await find('data-dir-alert');
    expect(text(alert)).toMatch(/restart/i);
    await click('data-dir-confirm');
    await calledTimes('app_data_dir_set', 1);
    expect(lastArg('app_data_dir_set', 'path')).toBe(PICKED);
    expect(lastArg('app_data_dir_set', 'expected_revision')).toBe(REV);
    await calledTimes('app_restart', 1);
  });

  it('ac19_e_cancelled_picker_or_invalid_target_does_not_restart', async () => {
    dialog.open.mockResolvedValue(null);
    await data({ handlers: { app_restart: () => null } });
    await click('settings-data-dir-change');
    await waitFor(() => expect(dialog.open).toHaveBeenCalledTimes(1));
    await settle(100);
    expect(callCount('app_data_dir_set')).toBe(0);
    expect(one('data-dir-alert')).toBeNull();

    dialog.open.mockResolvedValue(PICKED);
    await data({
      handlers: {
        app_data_dir_set: () => {
          throw errorInfo('settings.invalid_data_dir', { path: PICKED, reason: 'not_empty' });
        },
        app_restart: () => null,
      },
    });
    await click('settings-data-dir-change');
    await find('data-dir-alert');
    await click('data-dir-confirm');
    await calledTimes('app_data_dir_set', 1);
    await waitFor(() => expect(text(document.body)).toContain('settings.invalid_data_dir'));
    expect(callCount('app_restart')).toBe(0);
  });

  it('ac19_f_reset_only_when_custom_and_sets_null', async () => {
    await data();
    await find('settings-data-dir');
    expect(one('settings-data-dir-reset')).toBeNull();

    await data({
      settings: { data_dir: PICKED },
      info: { data_dir: PICKED },
      handlers: { app_data_dir_set: (a: Json) => ({ target: a.path ?? '/data' }), app_restart: () => null },
    });
    await click('settings-data-dir-reset');
    if (one('data-dir-confirm')) await click('data-dir-confirm');
    await calledTimes('app_data_dir_set', 1);
    expect(lastArg('app_data_dir_set', 'path')).toBeNull();
    expect(lastArg('app_data_dir_set', 'expected_revision')).toBe(REV);
  });

  it('ac19_g_reveal_and_cookies_manage', async () => {
    await data();
    await click('settings-data-dir-reveal');
    await calledTimes('app_reveal_data_dir', 1);
    await click('settings-cookies-manage');
    await calledTimes('window_run_command', 1);
    expect(lastArg('window_run_command', 'command')).toBe('cookies-open');
  });

  it('ac19_g_cookies_manage_disabled_without_main_window', async () => {
    await data({ handlers: { window_has_main: () => false } });
    const manage = await find('settings-cookies-manage');
    const button = (manage instanceof HTMLButtonElement ? manage : manage.querySelector('button')) as HTMLButtonElement;
    await waitFor(() => expect(button.disabled || button.getAttribute('aria-disabled') === 'true').toBe(true));
    expect(text(document.body) + ' ' + (button.title ?? '')).toContain(tr('en', 'settings-cookies-no-window'));
    await fireEvent.click(button);
    await settle(50);
    expect(callCount('window_run_command')).toBe(0);
  });

  it('ac19_h_clear_all_history_after_alert', async () => {
    await data();
    await click('settings-history-clear');
    await find('history-clear-alert');
    await click('history-clear-confirm');
    await calledTimes('history_clear', 1);
    expect(lastArg('history_clear', 'scope')).toEqual({ scope: 'all' });
    const msg = await find('status-message');
    expect(text(msg)).toContain(tr('en', 'settings-history-cleared', { count: store().entries.length }));
  });

  it('ac19_k_data_dir_warning_shown_only_when_present', async () => {
    const warning = { code: 'settings.data_dir_unavailable', args: { path: '/gone/away' }, message: 'unavailable' };
    await data({ info: { data_dir_warnings: [warning] } });
    const card = await find('settings-data-dir-warning');
    expect(text(card)).toContain(tr('en', 'settings-data_dir_unavailable', { path: '/gone/away' }));

    await data();
    await find('settings-data-dir');
    expect(one('settings-data-dir-warning')).toBeNull();
  });

  it('ac19_l_history_unavailable_card_disables_clear', async () => {
    await data({ info: { history_error: errorInfo('history.too_new', { found: '99', known: '1' }) } });
    const card = await find('settings-history-unavailable');
    expect(text(card)).toContain('history.too_new');
    const clear = await find('settings-history-clear');
    const button = (clear instanceof HTMLButtonElement ? clear : clear.querySelector('button')) as HTMLButtonElement;
    expect(button.disabled || button.getAttribute('aria-disabled') === 'true').toBe(true);
  });
});

// ---------------------------------------------------------------- workspaces window

const PATH = '/Users/dev/Projects/storefront-api';

function wsInfo(): Json {
  return {
    path: PATH,
    name: 'Storefront API',
    format_version: 1,
    request_count: 12,
    environments: [],
    default_env: null,
    settings: { timeout_ms: 30000, follow_redirects: true, verify_tls: true },
    open: false,
    history: { entries: 1204, bytes: 18_000_000 },
  };
}

describe('workspace history card', () => {
  it('ac19_i_workspace_history_card_and_clear', async () => {
    const { default: WorkspacesWindow } = await load<{ default: Json }>('WorkspacesWindow.svelte');
    window.history.replaceState(null, '', `/?view=workspaces&path=${encodeURIComponent(PATH)}`);
    await boot(
      {
        label: 'workspaces',
        windowKey: 'workspaces',
        settings: settings(),
        handlers: {
          workspaces_list: () => [{ path: PATH, name: 'Storefront API', missing: false, open: false }],
          workspaces_info: () => wsInfo(),
          workspaces_history_clear: () => 1204,
        },
      },
      { app: WorkspacesWindow },
    );
    const card = await find('ws-history', document, 5000);
    await waitFor(() => expect(text(card)).toContain('1,204'));
    expect(text(card)).toMatch(/1[78](\.\d)? MB/);
    expect(text(card)).toContain('30');
    await click('ws-history-clear');
    await confirmAlert();
    await calledTimes('workspaces_history_clear', 1);
    expect(lastArg('workspaces_history_clear', 'path')).toBe(PATH);
  });
});

// ---------------------------------------------------------------- notice

describe('data folder notice', () => {
  it('ac19_m_main_window_shows_the_notice_once', async () => {
    const cleanup = { code: 'settings.data_dir_cleanup_failed', args: { path: '/old' }, message: 'cleanup' };
    const moved = { moved: { from: '/data', to: PICKED, warnings: [cleanup] }, warnings: [] };
    await bootShop({ handlers: { ...historyHandlers(store()), app_data_dir_notice: () => moved } });
    await calledTimes('app_data_dir_notice', 1);
    const msg = await find('status-message');
    expect(text(msg)).toContain(tr('en', 'app-data-dir-moved', { path: PICKED }));
    await openWarnings();

    const unavailable = { code: 'settings.data_dir_unavailable', args: { path: '/gone' }, message: 'gone' };
    await bootShop({ handlers: { ...historyHandlers(store()), app_data_dir_notice: () => ({ moved: null, warnings: [unavailable] }) } });
    await calledTimes('app_data_dir_notice', 1);
    expect(text(await find('status-message'))).toContain(tr('en', 'app-data-dir-warning', { count: 1 }));
    await openWarnings();

    await bootShop({ handlers: { ...historyHandlers(store()), app_data_dir_notice: () => null } });
    await calledTimes('app_data_dir_notice', 1);
    await settle(100);
    expect(byTestId('status-message')).toHaveLength(0);
  });
});

// ---------------------------------------------------------------- strings

const NEW_KEYS = [
  'history-footer',
  'history-subtitle',
  'settings-history-cleared',
  'workspaces-history-summary',
  'app-data-dir-moved',
  'app-data-dir-warning',
  'settings-cookies-no-window',
  'palette-cmd-toggle-history',
];

function messages(lang: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const [path, src] of Object.entries(localeSources())) {
    if (!path.includes(`/locales/${lang}/`) || path.endsWith('/errors.ftl')) continue;
    for (const line of src.split('\n')) {
      const m = /^([a-z][a-z0-9_-]*)\s*=\s*(.*)$/i.exec(line);
      if (m) out.set(m[1], m[2]);
    }
  }
  return out;
}

describe('new UI strings', () => {
  it('ac20_b_new_strings_exist_in_en_and_vi_without_dash_or_literals', () => {
    const [en, vi] = [messages('en'), messages('vi')];
    for (const key of NEW_KEYS) {
      expect(en.has(key), `en lacks ${key}`).toBe(true);
      expect(vi.has(key), `vi lacks ${key}`).toBe(true);
    }
    expect(
      [...en.keys()].filter((k) => !vi.has(k)),
      'en keys missing in vi',
    ).toEqual([]);
    expect(
      [...vi.keys()].filter((k) => !en.has(k)),
      'vi keys missing in en',
    ).toEqual([]);
    for (const key of [...en.keys()].filter((k) => /history|data-dir|data_dir/.test(k))) {
      expect(en.get(key), `en ${key}`).not.toContain('—');
      expect(vi.get(key), `vi ${key}`).not.toContain('—');
    }
    const files = uiSources('src/lib/components/history', /\.svelte$/);
    expect(files.length).toBeGreaterThan(0);
    for (const [path, src] of files) {
      const markup = src.replace(/<script[\s\S]*?<\/script>/g, '').replace(/<style[\s\S]*?<\/style>/g, '');
      const literals = [...markup.matchAll(/>\s*([A-Za-z][A-Za-z ,.'!?]{2,})\s*</g)].map((m) => m[1]);
      expect(literals, `${path} shows literal text`).toEqual([]);
    }
  });
});
