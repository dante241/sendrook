import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { UserSettings_Serialize, WorkspaceEntry } from '../../bindings';
import { t } from '../../i18n';
import { notify } from '../../stores/notify';
import { calls, mockCommands } from '../../../test/ipc-mock';
import WorkspacesWindow from '../../../WorkspacesWindow.svelte';

const dialog = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

const SHOP = '/Users/dev/Projects/shop';
const PAY = '/Users/dev/Work/Thanh Toán';
const OLD = '/Volumes/Backup/old-api';
const DEV = '01HXUNITENV00000000000DEV0';
const PROD = '01HXUNITENV0000000000PROD0';

const ENTRIES: WorkspaceEntry[] = [
  { path: SHOP, name: 'Shop', missing: false, open: true },
  { path: PAY, name: 'Thanh toán', missing: false, open: false },
  { path: OLD, name: 'Old API', missing: true, open: false },
];

function userSettings(): UserSettings_Serialize {
  return {
    language: 'en',
    theme: 'Light',
    editor_font: null,
    editor_font_size: 12,
    ui_zoom_pct: 100,
    layout: { orientation: 'Horizontal', sidebar_visible: true, sidebar_px: 260, split_ratio: null, request_split_ratio: null },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2 * 1024 * 1024,
    allow_outside_workspace: false,
    recent_workspaces: [],
    onboarding_seen: true,
    show_welcome: true,
    http: { decompress: true },
    file_change: 'ask',
    network: { proxy_mode: 'system', proxy_url: null, no_proxy: '', pac_url: null, ca_cert_paths: [], client_certs: [] },
    history: { max_days: 30, max_entries: 5000, max_body_bytes: 1_048_576, per_request: 10 },
  } as UserSettings_Serialize;
}

function info(path: string, patch: Record<string, unknown> = {}) {
  const e = ENTRIES.find((x) => x.path === path)!;
  return {
    path,
    name: e.name,
    format_version: 2,
    request_count: 1,
    environments: [
      { id: DEV, name: 'Dev', color: null },
      { id: PROD, name: 'Prod', color: 'red' },
    ],
    default_env: null,
    settings: { timeout_ms: 2500, follow_redirects: false, verify_tls: true },
    file_change: null,
    reload_on_change: true,
    open: e.open,
    ...patch,
  };
}

/** Mounts the window on `?view=workspaces[&path=]` over an engine answering from `ENTRIES`. */
async function open(path: string | null, extra: Record<string, (a: any) => unknown> = {}) {
  const ok = () => null;
  const handlers: Record<string, (a: any) => unknown> = {
    app_info: () => ({ version: '0', system_locale: null, settings_path: '/s', data_dir: '/d', data_dir_warnings: [], history_error: null, startup_ms: 1, settings_error: null, platform: 'macos', appearance: null }),
    settings_get: () => ({ settings: userSettings(), revision: 0 }),
    'plugin:window|show': ok,
    workspaces_list: () => ENTRIES,
    workspaces_info: (a) => info(a.path),
    workspaces_rename: (a) => info(a.path, { name: a.name }),
    workspaces_move: (a) => info(a.path),
    workspaces_set_defaults: (a) => info(a.path, { settings: a.settings }),
    workspaces_set_default_env: (a) => info(a.path, { default_env: a.env }),
    workspaces_trash: ok,
    workspaces_forget: ok,
    workspaces_relocate: (a) => ({ path: a.to, name: 'Old API', missing: false, open: false }),
    ...extra,
  };
  mockCommands(handlers as never);
  window.history.replaceState(null, '', path ? `/?view=workspaces&path=${encodeURIComponent(path)}` : '/?view=workspaces');
  render(WorkspacesWindow);
  await waitFor(() => expect(rows()).toHaveLength(ENTRIES.length));
}

const byId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="wss-row"]'));
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

async function found(id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = byId(id);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

beforeEach(() => {
  dialog.open.mockReset();
  notify.clear();
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, '', '/');
});

describe('workspaces window', () => {
  it('opens on the first row without a path and marks open and missing rows', async () => {
    await open(null);
    await waitFor(() => expect(text(byId('wss-title'))).toBe('Shop'));
    const [shop, pay, old] = rows();
    expect(shop.getAttribute('aria-current')).toBe('true');
    expect(text(shop.querySelector('.ws-ico'))).toBe('SH');
    expect(text(shop)).toContain('~/Projects/shop');
    expect(shop.querySelector('[data-testid="wss-row-open"]')).not.toBeNull();
    expect(pay.dataset.open).toBe('false');
    expect(text(pay.querySelector('.ws-ico'))).toBe('TH');
    expect(old.dataset.missing).toBe('true');
    expect(text(old)).toContain(t('workspaces-row-missing'));
    expect(text(byId('wss-open'))).toBe('Go to Window');
  });

  it('filters by name or folder ignoring accents and says when nothing matches', async () => {
    await open(SHOP);
    const filter = byId('wss-filter') as HTMLInputElement;
    await fireEvent.input(filter, { target: { value: 'THANH TOAN' } });
    expect(rows().map((r) => r.dataset.path)).toEqual([PAY]);
    await fireEvent.input(filter, { target: { value: 'backup' } });
    expect(rows().map((r) => r.dataset.path)).toEqual([OLD]);
    await fireEvent.input(filter, { target: { value: 'nothing here' } });
    expect(rows()).toHaveLength(0);
    expect(document.body.textContent).toContain(t('workspaces-no-match'));
  });

  it('renames once on Enter then blur, and puts back the old name when left blank', async () => {
    await open(PAY);
    const name = (await found('wss-name')) as HTMLInputElement;
    await waitFor(() => expect(name.value).toBe('Thanh toán'));
    await fireEvent.input(name, { target: { value: '  Payments  ' } });
    await fireEvent.keyDown(name, { key: 'Enter' });
    await fireEvent.blur(name);
    await waitFor(() => expect(calls('workspaces_rename')).toEqual([{ path: PAY, name: 'Payments' }]));

    await fireEvent.input(name, { target: { value: '   ' } });
    await fireEvent.blur(name);
    expect(name.value).toBe('Thanh toán');
    expect(calls('workspaces_rename')).toHaveLength(1);
  });

  it('sends the request settings with only the changed field, clearing the timeout and refusing a negative one', async () => {
    await open(PAY);
    const timeout = (await found('wss-timeout')) as HTMLInputElement;
    expect(timeout.value).toBe('2500');
    timeout.value = '-5';
    await fireEvent.change(timeout);
    expect(calls('workspaces_set_defaults')).toHaveLength(0);
    expect(timeout.value).toBe('2500');

    timeout.value = '';
    await fireEvent.change(timeout);
    await waitFor(() => expect(calls('workspaces_set_defaults')).toHaveLength(1));
    expect(calls('workspaces_set_defaults')[0]).toEqual({
      path: PAY,
      settings: { timeout_ms: null, follow_redirects: false, verify_tls: true },
    });

    await fireEvent.click(byId('wss-follow-redirects')!);
    await waitFor(() => expect(calls('workspaces_set_defaults')).toHaveLength(2));
    expect((calls('workspaces_set_defaults')[1] as any).settings).toEqual({ timeout_ms: 2500, follow_redirects: true, verify_tls: true });
  });

  it('picks the default environment, showing its colour, and clears it with No Environment', async () => {
    await open(PAY, { workspaces_info: (a) => info(a.path, { default_env: PROD }) });
    const select = (await found('wss-default-env')) as HTMLSelectElement;
    await waitFor(() => expect(select.value).toBe(PROD));
    expect(document.querySelector('.dotc.env-red')).not.toBeNull();
    select.value = '';
    await fireEvent.change(select);
    await waitFor(() => expect(calls('workspaces_set_default_env')).toEqual([{ path: PAY, env: null }]));
  });

  it('moves into the chosen parent under the same folder name, and not at all when the picker is cancelled', async () => {
    await open(PAY);
    dialog.open.mockResolvedValueOnce(null);
    await fireEvent.click(await found('wss-move'));
    await waitFor(() => expect(dialog.open).toHaveBeenCalledTimes(1));
    expect(calls('workspaces_move')).toHaveLength(0);

    dialog.open.mockResolvedValueOnce('/Volumes/Work/');
    await fireEvent.click(byId('wss-move')!);
    await waitFor(() => expect(calls('workspaces_move')).toEqual([{ path: PAY, to: '/Volumes/Work/Thanh Toán' }]));
    expect(dialog.open.mock.calls[1][0]).toMatchObject({ directory: true });
  });

  it('shows the file format line with singular counts', async () => {
    await open(PAY, { workspaces_info: (a) => info(a.path, { environments: [{ id: DEV, name: 'Dev', color: null }] }) });
    await waitFor(() => expect(text(byId('wss-format'))).toBe('sendrook.yaml · format 2 · 1 request · 1 environment'));
  });

  it('asks before moving to the Trash, naming the folder, and trashes on confirm', async () => {
    await open(PAY);
    await fireEvent.click(await found('wss-trash'));
    const alert = await found('wss-trash-alert');
    expect(text(alert)).toContain('Thanh Toán');
    await fireEvent.click(byId('wss-trash-confirm')!);
    await waitFor(() => expect(calls('workspaces_trash')).toEqual([{ path: PAY }]));
    expect(byId('wss-trash-alert')).toBeNull();
  });

  it('moves a workspace shown in a window but disables Trash for it and says why', async () => {
    dialog.open.mockResolvedValue('/Volumes/Work');
    await open(SHOP);
    const trash = await found('wss-trash');
    const help = byId('wss-in-use-help')!;
    expect(trash.hasAttribute('disabled')).toBe(true);
    expect(trash.getAttribute('aria-describedby')).toBe(help.id);
    expect(text(help)).toBe(t('workspaces-in-use'));
    const move = byId('wss-move')!;
    expect(move.hasAttribute('disabled')).toBe(false);
    await fireEvent.click(move);
    await waitFor(() => expect(calls('workspaces_move')).toHaveLength(1));
    expect(calls('workspaces_move')[0]).toMatchObject({ path: SHOP });
  });

  it('stores the Files and Git choices of the checkout', async () => {
    await open(SHOP, {
      workspaces_set_reload: (a) => info(a.path, { reload_on_change: a.reload }),
      workspaces_set_file_change: (a) => info(a.path, { file_change: a.policy }),
    });
    const reload = (await found('wss-reload')).querySelector('input') ?? byId('wss-reload')!;
    expect((reload as HTMLInputElement).checked).toBe(true);
    await fireEvent.click(reload);
    await waitFor(() => expect(calls('workspaces_set_reload')).toEqual([{ path: SHOP, reload: false }]));
    const policy = (byId('wss-file-change')!.querySelector('select') ?? byId('wss-file-change')) as HTMLSelectElement;
    expect(policy.value).toBe('');
    await fireEvent.change(policy, { target: { value: 'keep_mine' } });
    await waitFor(() => expect(calls('workspaces_set_file_change')).toEqual([{ path: SHOP, policy: 'keep_mine' }]));
    await fireEvent.change(policy, { target: { value: '' } });
    await waitFor(() => expect(calls('workspaces_set_file_change')).toHaveLength(2));
    expect(calls('workspaces_set_file_change')[1]).toEqual({ path: SHOP, policy: null });
  });

  it('offers Locate… and Remove for a missing folder and selects it where it was found', async () => {
    await open(OLD);
    const banner = await found('wss-missing');
    expect(text(banner)).toContain(OLD);
    expect(byId('wss-reveal')).toBeNull();
    expect(byId('wss-open')).toBeNull();
    dialog.open.mockResolvedValueOnce('/Users/dev/old-api');
    await fireEvent.click(byId('wss-locate')!);
    await waitFor(() => expect(calls('workspaces_relocate')).toEqual([{ path: OLD, to: '/Users/dev/old-api' }]));
  });

  it('shows a failed command as an error card with its code', async () => {
    await open(PAY, {
      workspaces_rename: () => {
        throw { code: 'workspace.io', message: 'read-only volume', detail: {} };
      },
    });
    const name = (await found('wss-name')) as HTMLInputElement;
    await waitFor(() => expect(name.value).toBe('Thanh toán'));
    await fireEvent.input(name, { target: { value: 'Pay' } });
    await fireEvent.change(name);
    const card = await found('error-card');
    expect(text(card.querySelector('[data-testid="error-card-code"]'))).toBe('workspace.io');
    await waitFor(() => expect(name.value).toBe('Thanh toán'));
  });
});
