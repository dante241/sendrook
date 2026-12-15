import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppInfo_Serialize, UserSettings_Serialize, WorkspaceEntry } from '../../bindings';
import { setLang, t, tCode } from '../../i18n';
import { formatSize } from '../../i18n/format';
import { notify } from '../../stores/notify';
import { settings } from '../../stores/settings';
import { calls, mockCommands } from '../../../test/ipc-mock';
import SettingsWindow from '../../../SettingsWindow.svelte';
import WorkspacesWindow from '../../../WorkspacesWindow.svelte';

const dialog = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: dialog.open }));

const DATA_DIR = '/Users/me/Library/Application Support/Sendrook';
const PICKED = '/Users/a/Data';
const REVISION = 3;
const MIB = 1024 * 1024;

function userSettings(patch: Record<string, unknown> = {}): UserSettings_Serialize {
  return {
    language: 'en',
    theme: 'Light',
    editor_font: null,
    editor_font_size: 12,
    ui_zoom_pct: 100,
    layout: {
      orientation: 'Horizontal',
      sidebar_visible: true,
      sidebar_px: 260,
      split_ratio: null,
      request_split_ratio: null,
    },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2 * MIB,
    allow_outside_workspace: false,
    recent_workspaces: [],
    onboarding_seen: true,
    show_welcome: true,
    http: { decompress: true },
    file_change: 'ask',
    network: {
      proxy_mode: 'system',
      proxy_url: null,
      no_proxy: '',
      pac_url: null,
      ca_cert_paths: [],
      client_certs: [],
    },
    history: {
      max_days: 30,
      max_entries: 5000,
      max_body_bytes: 1_048_576,
      per_request: 10,
      keep_me: 'x',
    },
    ...patch,
  } as UserSettings_Serialize;
}

function appInfo(patch: Partial<AppInfo_Serialize> = {}): AppInfo_Serialize {
  return {
    version: '0.1.0',
    system_locale: null,
    settings_path: `${DATA_DIR}/settings.json`,
    data_dir: DATA_DIR,
    startup_ms: 1,
    settings_error: null,
    data_dir_warnings: [],
    history_error: null,
    platform: 'macos',
    appearance: null,
    color_theme: {
      info: { id: 'builtin:sendrook-default', name: 'Sendrook Default', author: null, source: { type: 'builtin' }, light: true, dark: true, swatch: { side: '#e6e6ea', main: '#ffffff' } },
      def: { schema: 'sendrook.theme/1', name: 'Sendrook Default', light: { colors: {} }, dark: { colors: {} } },
      forced: null,
    },
    ...patch,
  };
}

interface Setup {
  info?: Partial<AppInfo_Serialize>;
  settings?: Record<string, unknown>;
  hasMain?: () => boolean;
  handlers?: Record<string, (a: any) => unknown>;
}

/** Mounts the settings window on its Data section over an engine that saves what `settings_set` sends. */
async function openData(setup: Setup = {}) {
  let current = userSettings(setup.settings);
  let revision = REVISION;
  mockCommands({
    app_info: () => appInfo(setup.info),
    settings_get: () => ({ settings: current, revision }),
    settings_set: (a: { settings: UserSettings_Serialize }) => {
      current = a.settings;
      revision += 1;
      return { settings: current, revision };
    },
    window_has_main: () => (setup.hasMain ? setup.hasMain() : true),
    app_reveal_data_dir: () => null,
    app_data_dir_set: (a: { path: string | null }) => ({ target: a.path }),
    app_restart: () => null,
    window_run_command: () => null,
    history_clear: () => 42,
    ...setup.handlers,
  } as never);
  window.history.replaceState(null, '', '/?view=settings&section=data');
  render(SettingsWindow);
  window.history.replaceState(null, '', '/');
  await found('settings-history-days');
}

const byId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

async function found(id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = byId(id);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

/** The button carrying the testid, or the first one inside it. */
function button(el: HTMLElement): HTMLButtonElement {
  return (el instanceof HTMLButtonElement ? el : el.querySelector('button'))!;
}

/** The input carrying the testid, or the first one inside it. */
function input(el: HTMLElement): HTMLInputElement {
  return (el instanceof HTMLInputElement ? el : el.querySelector('input'))!;
}

/** Types `value` into the field and leaves it. */
async function enter(id: string, value: string) {
  const field = input(await found(id));
  await fireEvent.focus(field);
  field.value = value;
  await fireEvent.input(field);
  await fireEvent.change(field);
  await fireEvent.blur(field);
}

/** Settings sent by every `settings_set` so far. */
function saved(): Array<{
  settings: UserSettings_Serialize;
  expectedRevision: number;
}> {
  return calls('settings_set') as never;
}

/** Text of the element and of what describes it (title, aria-description, aria-describedby). */
function explained(el: HTMLElement): string {
  const described = (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => text(document.getElementById(id)));
  return [text(el), el.title, el.getAttribute('aria-description') ?? '', ...described].join(' ');
}

beforeEach(() => {
  settings.reset();
  setLang('en');
  notify.clear();
  dialog.open.mockReset();
  dialog.open.mockResolvedValue(PICKED);
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, '', '/');
  document.documentElement.removeAttribute('data-theme');
});

describe('settings data section', () => {
  it('lists the data section with its rows, and privacy no longer shows the data folder', async () => {
    await openData();
    expect(byId('settings-section-data')).not.toBeNull();
    expect(byId('settings-section-data')!.getAttribute('aria-current')).toBe('page');
    for (const id of [
      'settings-data-dir',
      'settings-history-days',
      'settings-history-entries',
      'settings-history-per-request',
      'settings-history-body-kb',
      'settings-cookies-manage',
      'settings-history-clear',
    ]) {
      expect(byId(id), id).not.toBeNull();
    }
    const dir = byId('settings-data-dir')!;
    await waitFor(() =>
      expect(text(dir) + (dir instanceof HTMLInputElement ? dir.value : (dir.querySelector('input')?.value ?? ''))).toContain(
        DATA_DIR,
      ),
    );

    await fireEvent.click(byId('settings-section-privacy')!);
    await found('settings-allow-outside');
    expect(byId('settings-data-dir')).toBeNull();
  });

  it('saves the history days on leaving the field, keeping the other history settings', async () => {
    await openData();
    expect(input(byId('settings-history-days')!).value).toBe('30');
    expect(input(byId('settings-history-entries')!).value).toBe('5000');
    await enter('settings-history-days', '7');
    await waitFor(() => expect(saved()).toHaveLength(1));
    const [call] = saved();
    expect(call.expectedRevision).toBe(REVISION);
    expect(call.settings.history).toEqual({
      max_days: 7,
      max_entries: 5000,
      max_body_bytes: 1_048_576,
      per_request: 10,
      keep_me: 'x',
    });
  });

  it('saves entries, responses per request and the body size in KB', async () => {
    await openData();
    await enter('settings-history-entries', '200');
    await waitFor(() => expect(saved()).toHaveLength(1));
    expect(saved()[0].settings.history.max_entries).toBe(200);

    await enter('settings-history-per-request', '5');
    await waitFor(() => expect(saved()).toHaveLength(2));
    expect(saved()[1].settings.history.per_request).toBe(5);

    expect(input(byId('settings-history-body-kb')!).value).toBe('1024');
    await enter('settings-history-body-kb', '512');
    await waitFor(() => expect(saved()).toHaveLength(3));
    expect(saved()[2].settings.history).toMatchObject({
      max_body_bytes: 512 * 1024,
      max_entries: 200,
      per_request: 5,
      keep_me: 'x',
    });
  });

  it('a days value out of range is not saved and the field says why', async () => {
    await openData();
    await enter('settings-history-days', '0');
    const field = input(byId('settings-history-days')!);
    // The message names the field its own way; the rest of it states the allowed range.
    const range = t('settings-invalid_history_limit', {
      field: '\u0000',
      min: 1,
      max: 365,
    })
      .split('\u0000')
      .sort((a, b) => b.length - a.length)[0];
    await waitFor(() => expect(document.body.textContent).toContain(range.trim()));
    expect(field.getAttribute('aria-invalid')).toBe('true');
    await new Promise((r) => setTimeout(r, 20));
    expect(saved()).toHaveLength(0);
  });

  it('Change… picks a folder, confirms the move at restart, sets it and restarts once', async () => {
    await openData();
    await fireEvent.click(button(await found('settings-data-dir-change')));
    await waitFor(() => expect(dialog.open).toHaveBeenCalledTimes(1));
    expect(dialog.open.mock.calls[0][0]).toMatchObject({ directory: true });
    await found('data-dir-alert');
    expect(calls('app_data_dir_set')).toEqual([]);

    await fireEvent.click(button(await found('data-dir-confirm')));
    await waitFor(() => expect(calls('app_restart')).toHaveLength(1));
    expect(calls('app_data_dir_set')).toEqual([{ path: PICKED, expectedRevision: REVISION }]);
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('app_restart')).toHaveLength(1);
  });

  it('cancelling the folder picker sets nothing', async () => {
    await openData();
    dialog.open.mockResolvedValue(null);
    await fireEvent.click(button(await found('settings-data-dir-change')));
    await waitFor(() => expect(dialog.open).toHaveBeenCalledTimes(1));
    await new Promise((r) => setTimeout(r, 20));
    expect(byId('data-dir-alert')).toBeNull();
    expect(calls('app_data_dir_set')).toEqual([]);
    expect(calls('app_restart')).toEqual([]);
  });

  it('a refused folder shows the error with its code and does not restart', async () => {
    await openData({
      handlers: {
        app_data_dir_set: () => {
          throw {
            code: 'settings.invalid_data_dir',
            message: 'not writable',
            detail: { path: PICKED, reason: 'not writable' },
          };
        },
      },
    });
    await fireEvent.click(button(await found('settings-data-dir-change')));
    await fireEvent.click(button(await found('data-dir-confirm')));
    await waitFor(() => expect(calls('app_data_dir_set')).toHaveLength(1));
    await waitFor(() => expect(document.body.textContent).toContain('settings.invalid_data_dir'));
    expect(calls('app_restart')).toEqual([]);
  });

  it('Reset to default shows only with a chosen folder and sets the default back', async () => {
    await openData();
    expect(byId('settings-data-dir-reset')).toBeNull();
    cleanup();
    settings.reset();

    await openData({
      settings: { data_dir: '/Users/a/Custom' },
      info: { data_dir: '/Users/a/Custom' },
    });
    await fireEvent.click(button(await found('settings-data-dir-reset')));
    if (byId('data-dir-alert')) await fireEvent.click(button(byId('data-dir-confirm')!));
    await waitFor(() => expect(calls('app_data_dir_set')).toEqual([{ path: null, expectedRevision: REVISION }]));
  });

  it('Show in Finder reveals the data folder and Cookies Manage… asks the main window to open cookies', async () => {
    await openData();
    await fireEvent.click(button(await found('settings-data-dir-reveal')));
    await waitFor(() => expect(calls('app_reveal_data_dir')).toHaveLength(1));

    const manage = button(await found('settings-cookies-manage'));
    await waitFor(() => expect(manage.disabled).toBe(false));
    await fireEvent.click(manage);
    await waitFor(() => expect(calls('window_run_command')).toEqual([{ command: 'cookies-open' }]));
  });

  it('without a main window Manage… is disabled with the reason, and comes back when the window regains focus', async () => {
    let hasMain = false;
    await openData({ hasMain: () => hasMain });
    await waitFor(() => expect(calls('window_has_main').length).toBeGreaterThan(0));
    const manage = button(await found('settings-cookies-manage'));
    await waitFor(() => expect(manage.disabled).toBe(true));
    const reason = t('settings-cookies-no-window');
    const row = manage.closest('.frow') ?? manage.parentElement!;
    expect(explained(manage) + ' ' + text(row)).toContain(reason);
    await fireEvent.click(manage);
    expect(calls('window_run_command')).toEqual([]);

    hasMain = true;
    const before = calls('window_has_main').length;
    window.dispatchEvent(new FocusEvent('focus'));
    await waitFor(() => expect(calls('window_has_main').length).toBeGreaterThan(before));
    await waitFor(() => expect(button(byId('settings-cookies-manage')!).disabled).toBe(false));
  });

  it('Clear… asks first, then clears all history and reports how many entries went', async () => {
    await openData();
    await fireEvent.click(button(await found('settings-history-clear')));
    await found('history-clear-alert');
    expect(calls('history_clear')).toEqual([]);
    await fireEvent.click(button(await found('history-clear-confirm')));
    await waitFor(() => expect(calls('history_clear')).toEqual([{ scope: { scope: 'all' } }]));
    await waitFor(() =>
      expect(get(notify.current)).toMatchObject({
        key: 'settings-history-cleared',
        args: { count: 42 },
      }),
    );
  });

  it('a start-up warning about the data folder shows its message, and none shows without one', async () => {
    await openData();
    expect(byId('settings-data-dir-warning')).toBeNull();
    cleanup();
    settings.reset();

    const args = { path: '/Volumes/Gone/Sendrook' };
    await openData({
      info: {
        data_dir_warnings: [
          {
            code: 'settings.data_dir_unavailable',
            args,
            message: 'unavailable',
          },
        ],
      },
    });
    const warning = await found('settings-data-dir-warning');
    expect(text(warning)).toContain(tCode('settings.data_dir_unavailable', args));
  });

  it('history that cannot open shows its code and disables Clear…', async () => {
    const error = {
      code: 'history.too_new',
      message: 'too new',
      detail: { found: '9', known: '1' },
    };
    await openData({ info: { history_error: error } });
    const card = await found('settings-history-unavailable');
    const shown = text(card);
    expect(shown.includes('history.too_new') || shown.includes(tCode('history.too_new', error.detail))).toBe(true);
    expect(button(byId('settings-history-clear')!).disabled).toBe(true);
  });

  it('shows the data section in Vietnamese when that is the language', async () => {
    const english = [t('settings-section-data'), t('settings-cookies-no-window')];
    await openData({ settings: { language: 'vi' }, hasMain: () => false });
    await waitFor(() => expect(t('settings-section-data')).not.toBe(english[0]));
    const vietnamese = [t('settings-section-data'), t('settings-cookies-no-window')];
    vietnamese.forEach((s, i) => {
      expect(s).not.toBe(english[i]);
      expect(s).not.toMatch(/^settings-/);
    });
    await waitFor(() => expect(text(byId('settings-section-data'))).toContain(vietnamese[0]));
    expect(text(byId('settings-section-data'))).not.toContain(english[0]);
    const manage = button(await found('settings-cookies-manage'));
    await waitFor(() => expect(manage.disabled).toBe(true));
    const row = manage.closest('.frow') ?? manage.parentElement!;
    expect(explained(manage) + ' ' + text(row)).toContain(vietnamese[1]);
  });
});

describe('workspace settings history', () => {
  const SHOP = '/Users/dev/Projects/shop';
  const ENTRIES: WorkspaceEntry[] = [{ path: SHOP, name: 'Shop', missing: false, open: true }];
  const info = (path: string) => ({
    path,
    name: 'Shop',
    format_version: 2,
    request_count: 1,
    environments: [],
    default_env: null,
    settings: {},
    file_change: null,
    reload_on_change: true,
    open: true,
    history: { entries: 1204, bytes: 18 * MIB },
  });

  async function openWorkspace() {
    mockCommands({
      app_info: () => appInfo(),
      settings_get: () => ({ settings: userSettings(), revision: REVISION }),
      'plugin:window|show': () => null,
      workspaces_list: () => ENTRIES,
      workspaces_info: (a: { path: string }) => info(a.path),
      workspaces_history_clear: () => 1204,
    } as never);
    window.history.replaceState(null, '', `/?view=workspaces&path=${encodeURIComponent(SHOP)}`);
    render(WorkspacesWindow);
  }

  it('shows sends, size and days kept, and clears this workspace history after confirming', async () => {
    await openWorkspace();
    const row = await found('ws-history');
    await waitFor(() => {
      const shown = text(row);
      expect(shown).toContain('1,204');
      expect(shown).toContain(formatSize(18 * MIB));
      expect(shown).toContain('30');
    });

    await fireEvent.click(button(await found('ws-history-clear')));
    const alert = await waitFor(() => {
      const el = document.querySelector<HTMLElement>('[role="alertdialog"]');
      if (!el) throw new Error('no alert');
      return el;
    });
    expect(calls('workspaces_history_clear')).toEqual([]);
    const buttons = [...alert.querySelectorAll<HTMLButtonElement>('button')];
    const confirm = buttons.find((b) => b.dataset.testid?.endsWith('confirm')) ?? buttons[buttons.length - 1];
    await fireEvent.click(confirm);
    await waitFor(() => expect(calls('workspaces_history_clear')).toEqual([{ path: SHOP }]));
  });
});
