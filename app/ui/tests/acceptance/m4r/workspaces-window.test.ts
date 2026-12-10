// Workspaces window: sidebar list with filter and refresh, detail header, General card
// (rename, location, move, format line), Request defaults, Remove from Recent, Move to Trash
// alert, in-use and missing states, errors in this window (AC-31.b–i). AC-31.a lives in
// workspace.test.ts (command) and here (`?view=workspaces` entry).
//
// | Clause  | Tests |
// | AC-31.a | ac31_a_view_workspaces_mounts_the_window_with_path_selected |
// | AC-31.b | ac31_b_rows_marks_and_filter, ac31_b_refresh_on_focus |
// | AC-31.c | ac31_c_header_reveal_and_open |
// | AC-31.d | ac31_d_rename_location_move_format |
// | AC-31.e | ac31_e_rename_blank_or_same_and_cancelled_move_do_nothing |
// | AC-31.f | ac31_f_request_defaults_and_default_env |
// | AC-31.g | ac31_g_forget_without_alert_selects_next |
// | AC-31.h | ac31_h_trash_alert_cancel_escape_confirm |
// | AC-31.i | ac31_i_open_workspace_moves_but_cannot_trash, ac31_i_missing_workspace_locate, ac31_i_error_card_in_window |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { mockWindows } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { appInfo, boot, byTestId, callCount, errorInfo, lastCall, one, tr, typeInto, userSettings, type Json } from '../harness';
import { bootEntry, calledTimes, click, dialogs, find, gone, lastArg, load, optionValues, resetPage, settle, text } from './helpers';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn(), ask: vi.fn(), message: vi.fn(), confirm: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

beforeEach(() => {
  for (const f of Object.values(dialog)) f.mockReset();
});

const SHOP = '/Users/dev/Projects/storefront-api';
const BILLING = '/Users/dev/Projects/billing';
const GONE = '/Users/dev/Old/legacy-api';
const DEV = '01HXACCEPTV0000000000000E1';
const PROD = '01HXACCEPTV0000000000000E2';

type State = { entries: Json[] };

function entries(): Json[] {
  return [
    { path: SHOP, name: 'Storefront API', missing: false, open: true },
    { path: BILLING, name: 'Billing Ổn Định', missing: false, open: false },
    { path: GONE, name: 'Legacy', missing: true, open: false },
  ];
}

function info(path: string, patch: Json = {}): Json {
  const e = entries().find((x) => x.path === path)!;
  return {
    path,
    name: e.name,
    format_version: 1,
    request_count: 12,
    environments: [
      { id: DEV, name: 'Dev', color: null },
      { id: PROD, name: 'Production', color: 'red' },
    ],
    default_env: null,
    settings: { timeout_ms: 30000, follow_redirects: true, verify_tls: true },
    open: e.open,
    ...patch,
  };
}

function handlers(state: State, extra: Json = {}): Json {
  return {
    workspaces_list: () => state.entries,
    workspaces_info: (a: Json) => info(a.path),
    workspaces_rename: (a: Json) => info(a.path, { name: a.name }),
    workspaces_move: (a: Json) => info(a.path, { path: a.to }),
    workspaces_set_default_env: (a: Json) => info(a.path, { default_env: a.env ?? a.id ?? null }),
    workspaces_set_defaults: (a: Json) => info(a.path, { settings: a.settings }),
    workspaces_forget: (a: Json) => {
      state.entries = state.entries.filter((e) => e.path !== a.path);
      return null;
    },
    workspaces_relocate: (a: Json) => info(BILLING, { path: a.to }),
    workspaces_trash: (a: Json) => {
      state.entries = state.entries.filter((e) => e.path !== a.path);
      return null;
    },
    workspaces_reveal: () => null,
    workspaces_open: () => null,
    ...extra,
  };
}

async function open(path: string | null = BILLING, extra: Json = {}): Promise<State> {
  const state: State = { entries: entries() };
  const { default: WorkspacesWindow } = await load<{ default: Json }>('WorkspacesWindow.svelte');
  window.history.replaceState(null, '', path ? `/?view=workspaces&path=${encodeURIComponent(path)}` : '/?view=workspaces');
  await boot({ label: 'workspaces', windowKey: 'workspaces', handlers: handlers(state, extra) }, { app: WorkspacesWindow });
  await find('workspaces-window');
  await waitFor(() => expect(byTestId('wss-row')).toHaveLength(state.entries.length));
  return state;
}

const rowOf = (path: string) => byTestId('wss-row').find((r) => r.dataset.path === path);
const selected = () => byTestId('wss-row').find((r) => r.getAttribute('aria-selected') === 'true' || r.getAttribute('aria-current') === 'true');
const inputOf = (el: HTMLElement) => (el instanceof HTMLInputElement ? el : el.querySelector('input')!) as HTMLInputElement;

describe('workspaces window', () => {
  it('ac31_b_rows_marks_and_filter', async () => {
    await open();
    const shop = rowOf(SHOP)!;
    expect(shop.dataset.open).toBe('true');
    expect(text(shop)).toContain('Storefront API');
    expect(text(shop)).toMatch(/^S|\bS\b/);
    expect(one('wss-row-open', shop)).not.toBeNull();
    expect(text(one('wss-row-open', shop))).toBe('Open');
    expect(rowOf(GONE)!.dataset.missing).toBe('true');
    expect(text(rowOf(GONE)!)).toContain('Folder not found');
    expect(one('wss-row-open', rowOf(BILLING)!)).toBeNull();
    await typeInto(inputOf(await find('wss-filter')), 'on dinh');
    await waitFor(() => expect(byTestId('wss-row').map((r) => r.dataset.path)).toEqual([BILLING]));
    await typeInto(inputOf(await find('wss-filter')), 'Projects');
    await waitFor(() => expect(byTestId('wss-row').map((r) => r.dataset.path)).toEqual([SHOP, BILLING]));
  });

  it('ac31_b_refresh_on_focus', async () => {
    await open();
    const before = callCount('workspaces_list');
    window.dispatchEvent(new Event('focus'));
    await waitFor(() => expect(callCount('workspaces_list')).toBeGreaterThan(before));
  });

  it('ac31_c_header_reveal_and_open', async () => {
    await open(BILLING);
    await waitFor(() => expect(text(one('wss-title'))).toBe('Billing Ổn Định'));
    expect(text(await find('wss-path'))).toContain('billing');
    await click('wss-reveal');
    await calledTimes('workspaces_reveal', 1);
    expect(lastArg('workspaces_reveal', 'path')).toBe(BILLING);
    expect(text(one('wss-open'))).toBe('Open');
    await click('wss-open');
    await calledTimes('workspaces_open', 1);
    expect(lastArg('workspaces_open', 'path')).toBe(BILLING);

    await fireEvent.click(rowOf(SHOP)!);
    await waitFor(() => expect(text(one('wss-open'))).toBe('Go to Window'));
  });

  it('ac31_d_rename_location_move_format', async () => {
    await open(BILLING);
    const name = inputOf(await find('wss-name'));
    await waitFor(() => expect(name.value).toBe('Billing Ổn Định'));
    await typeInto(name, '  Billing v2  ');
    await fireEvent.keyDown(name, { key: 'Enter' });
    await fireEvent.blur(name);
    await calledTimes('workspaces_rename', 1);
    expect(lastCall('workspaces_rename')).toMatchObject({ path: BILLING, name: 'Billing v2' });
    await settle(50);
    expect(callCount('workspaces_rename')).toBe(1);

    const location = await find('wss-location');
    expect(text(location)).toContain(BILLING);
    expect(location.classList.contains('mono') || location.querySelector('.mono') !== null).toBe(true);

    dialog.open.mockResolvedValue('/Volumes/Work');
    await click('wss-move');
    await calledTimes('workspaces_move', 1);
    expect(dialog.open.mock.calls[0][0]).toMatchObject({ directory: true });
    expect(lastArg('workspaces_move', 'path')).toBe(BILLING);
    expect(lastArg('workspaces_move', 'to')).toBe('/Volumes/Work/billing');

    expect(text(await find('wss-format'))).toBe(tr('en', 'workspaces-format', { format: 1, requests: 12, envs: 2 }));
    expect(text(one('wss-format'))).toContain('sendrook.yaml');
  });

  it('ac31_e_rename_blank_or_same_and_cancelled_move_do_nothing', async () => {
    await open(BILLING);
    const name = inputOf(await find('wss-name'));
    await waitFor(() => expect(name.value).toBe('Billing Ổn Định'));
    await typeInto(name, '   ');
    await fireEvent.keyDown(name, { key: 'Enter' });
    await fireEvent.blur(name);
    await waitFor(() => expect(name.value).toBe('Billing Ổn Định'));
    await typeInto(name, 'Billing Ổn Định');
    await fireEvent.blur(name);
    await settle(50);
    expect(callCount('workspaces_rename')).toBe(0);

    dialog.open.mockResolvedValue(null);
    await click('wss-move');
    await waitFor(() => expect(dialog.open).toHaveBeenCalledTimes(1));
    await settle(50);
    expect(callCount('workspaces_move')).toBe(0);
  });

  it('ac31_f_request_defaults_and_default_env', async () => {
    await open(BILLING);
    const timeout = inputOf(await find('wss-timeout'));
    await waitFor(() => expect(timeout.value).toBe('30000'));
    await typeInto(timeout, '5000');
    await fireEvent.blur(timeout);
    await calledTimes('workspaces_set_defaults', 1);
    expect(lastCall('workspaces_set_defaults').path).toBe(BILLING);
    expect(lastCall('workspaces_set_defaults').settings).toMatchObject({ timeout_ms: 5000, follow_redirects: true, verify_tls: true });

    const tls = await find('wss-verify-tls');
    await fireEvent.click(tls.querySelector('input') ?? tls);
    await calledTimes('workspaces_set_defaults', 2);
    expect(lastCall('workspaces_set_defaults').settings).toMatchObject({ verify_tls: false, follow_redirects: true });
    expect(one('wss-follow-redirects')).not.toBeNull();

    const env = await find('wss-default-env');
    expect(optionValues(env)).toEqual(['', DEV, PROD]);
    const select = (env instanceof HTMLSelectElement ? env : env.querySelector('select'))!;
    expect(select.options[0].textContent?.trim()).toBe('No Environment');
    select.value = PROD;
    await fireEvent.change(select);
    await calledTimes('workspaces_set_default_env', 1);
    expect(lastArg('workspaces_set_default_env', 'path')).toBe(BILLING);
    const args = lastCall('workspaces_set_default_env');
    expect(args.env ?? args.id ?? args.default_env).toBe(PROD);
    expect(Array.from(document.querySelectorAll('button')).map((b) => text(b))).not.toContain('Save');
  });

  it('ac31_g_forget_without_alert_selects_next', async () => {
    await open(SHOP);
    await click('wss-forget');
    await calledTimes('workspaces_forget', 1);
    expect(lastArg('workspaces_forget', 'path')).toBe(SHOP);
    expect(dialogs('alertdialog')).toHaveLength(0);
    await waitFor(() => expect(rowOf(SHOP)).toBeUndefined());
    await waitFor(() => expect(selected()?.dataset.path).toBe(BILLING));
  });

  it('ac31_h_trash_alert_cancel_escape_confirm', async () => {
    await open(BILLING);
    const trash = await find('wss-trash');
    expect(trash.classList.contains('btn') && trash.classList.contains('danger')).toBe(true);
    await fireEvent.click(trash);
    let alert = await find('wss-trash-alert');
    expect(alert.getAttribute('role')).toBe('alertdialog');
    expect(text(alert)).toContain('billing');
    expect(text(alert)).toMatch(/secret/i);
    expect(text(alert)).toMatch(/cookie/i);
    await click('wss-trash-cancel', alert);
    await gone('wss-trash-alert');
    await fireEvent.click(trash);
    alert = await find('wss-trash-alert');
    await fireEvent.keyDown(document.activeElement ?? alert, { key: 'Escape' });
    await gone('wss-trash-alert');
    expect(callCount('workspaces_trash')).toBe(0);
    await fireEvent.click(trash);
    await click('wss-trash-confirm', await find('wss-trash-alert'));
    await calledTimes('workspaces_trash', 1);
    expect(lastArg('workspaces_trash', 'path')).toBe(BILLING);
    await waitFor(() => expect(rowOf(BILLING)).toBeUndefined());
  });

  it('ac31_i_open_workspace_moves_but_cannot_trash', async () => {
    await open(SHOP);
    await waitFor(() => expect(one('wss-trash')!.hasAttribute('disabled')).toBe(true));
    expect(one('wss-move')!.hasAttribute('disabled')).toBe(false);
    expect(one('wss-in-use-help')).not.toBeNull();
  });

  it('ac31_i_missing_workspace_locate', async () => {
    await open(GONE);
    const banner = await find('wss-missing');
    expect(text(banner)).toContain(GONE);
    expect(one('wss-name')).toBeNull();
    expect(one('wss-timeout')).toBeNull();
    expect(one('wss-forget')).not.toBeNull();
    dialog.open.mockResolvedValue('/Users/dev/New/legacy-api');
    await click('wss-locate', banner);
    await calledTimes('workspaces_relocate', 1);
    expect(lastArg('workspaces_relocate', 'path')).toBe(GONE);
    expect(lastArg('workspaces_relocate', 'to')).toBe('/Users/dev/New/legacy-api');
  });

  it('ac31_i_error_card_in_window', async () => {
    await open(BILLING, {
      workspaces_move: () => {
        throw errorInfo('workspace.move_target_exists');
      },
    });
    dialog.open.mockResolvedValue('/Volumes/Work');
    await click('wss-move');
    await calledTimes('workspaces_move', 1);
    const card = await find('error-card');
    expect(text(one('error-card-code', card))).toContain('workspace.move_target_exists');
    expect(byTestId('wss-row').map((r) => r.dataset.path)).toEqual([SHOP, BILLING, GONE]);
  });

  it('ac31_a_view_workspaces_mounts_the_window_with_path_selected', async () => {
    await bootEntry(`?view=workspaces&path=${encodeURIComponent(BILLING)}`, async () => {
      const { mockCommands } = await load<Json>('test/ipc-mock.ts');
      mockWindows('workspaces');
      const state: State = { entries: entries() };
      mockCommands({
        app_info: () => appInfo(),
        settings_get: () => ({ settings: userSettings({ onboarding_seen: true }), revision: 0 }),
        ...handlers(state),
      });
    });
    await find('workspaces-window', document, 5000);
    expect(one('window')).toBeNull();
    await waitFor(() => expect(text(one('wss-title'))).toBe('Billing Ổn Định'));
    resetPage();
  });
});
