// Settings › Network (AC-19.a–c): proxy mode radios with the URL / PAC fields enabled only for their
// mode, NO_PROXY, saving through `settings_set` with the revision, the CA list (file picker add,
// remove), client certificate rows, passphrase / proxy password through `secret_set` (never in
// settings), the stale-revision toast + reload, and en + vi strings. Layout (AC-19.c) is [manual].

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppInfo_Serialize, HostClientCert_Serialize, NetworkSettings_Serialize, UserSettings_Serialize } from '../../bindings';
import { setLang, tCode } from '../../i18n';
import type { CommandName } from '../../ipc';
import { settings } from '../../stores/settings';
import { notify } from '../../stores/notify';
import { calls, mockCommands } from '../../../test/ipc-mock';
import SettingsScreen from './SettingsScreen.svelte';

type Json = any;

const dialog = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: dialog.open, save: vi.fn(async () => null) }));

const ftl = import.meta.glob('../../../../../../locales/*/*.ftl', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;

/** Message ids of `locales/<language>/<file>`; `null` when the file is missing. */
function ids(language: string, file: string): string[] | null {
  const sources = Object.entries(ftl).filter(([path]) => path.split('/').at(-2) === language && path.split('/').at(-1) === file);
  if (sources.length === 0) return null;
  return sources.flatMap(([, text]) => [...text.matchAll(/^([A-Za-z][\w-]*)\s*=/gm)].map((m) => m[1]));
}

const CERTS: HostClientCert_Serialize[] = [
  { host: 'api.corp', cert_path: '/c/a.pem', key_path: '/c/a.key' },
  { host: '*.mtls.corp', cert_path: '/c/b.p12' },
];

function network(patch: Partial<NetworkSettings_Serialize> = {}): NetworkSettings_Serialize {
  return {
    proxy_mode: 'system',
    proxy_url: null,
    no_proxy: '',
    pac_url: null,
    ca_cert_paths: [],
    client_certs: [],
    ...patch,
  } as NetworkSettings_Serialize;
}

function userSettings(net: Partial<NetworkSettings_Serialize> = {}, language = 'en'): UserSettings_Serialize {
  return {
    language,
    theme: 'Light',
    editor_font: null,
    editor_font_size: 12,
    ui_zoom_pct: 100,
    layout: { orientation: 'Horizontal', sidebar_visible: true, sidebar_px: 260, split_ratio: null, request_split_ratio: null },
    defaults: { timeout_ms: 30000 },
    ca_cert_path: null,
    display_limit_bytes: 2 * 1024 * 1024,
    allow_outside_workspace: false,
    recent_workspaces: [],
    onboarding_seen: true,
    show_welcome: true,
    http: { decompress: true },
    file_change: 'ask',
    network: network(net),
    history: { max_days: 30, max_entries: 5000, max_body_bytes: 1_048_576, per_request: 10 },
  };
}

const info: AppInfo_Serialize = {
  version: '0.1.0',
  system_locale: null,
  settings_path: '/data/settings.json',
  data_dir: '/data',
  startup_ms: 400,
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
};

interface World {
  settings: UserSettings_Serialize;
  revision: number;
}

/** Opens the settings screen on `net` and returns the network section plus the mocked engine state. */
async function open(
  net: Partial<NetworkSettings_Serialize> = {},
  opts: { language?: string; extra?: Partial<Record<CommandName, (args: Json, world: World) => unknown>> } = {},
): Promise<{ section: HTMLElement; world: World }> {
  const world: World = { settings: userSettings(net, opts.language ?? 'en'), revision: 0 };
  const extra = opts.extra ?? {};
  mockCommands({
    settings_get: () => ({ settings: world.settings, revision: world.revision }),
    settings_set: (a) => {
      if (extra.settings_set) return extra.settings_set(a, world);
      world.settings = a.settings;
      world.revision += 1;
      return { settings: world.settings, revision: world.revision };
    },
    app_info: () => info,
    app_reveal_data_dir: () => null,
    secret_set: () => null,
  });
  await settings.load(null);
  render(SettingsScreen, {});
  return { section: await reveal('settings-network'), world };
}

/**
 * Finds `[data-testid=id]`; when the screen groups its sections behind tabs or disclosures, clicks each
 * `[role=tab]` / `[aria-controls]` / `[aria-expanded=false]` in turn until it appears.
 */
async function reveal(id: string): Promise<HTMLElement> {
  const find = () => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
  try {
    return await waitFor(() => find() ?? Promise.reject(new Error(`no ${id}`)), { timeout: 1000 });
  } catch {
    const toggles = [...document.querySelectorAll<HTMLElement>('[role="tab"], [aria-controls], [aria-expanded="false"]')].filter(
      (el) => !el.hasAttribute('data-testid'),
    );
    for (const toggle of toggles) {
      if (!toggle.isConnected) continue;
      await fireEvent.click(toggle);
      try {
        return await waitFor(() => find() ?? Promise.reject(new Error(`no ${id}`)), { timeout: 300 });
      } catch {
        // not behind this one
      }
    }
    throw new Error(`${id} is not shown by the settings screen`);
  }
}

function all(testid: string, root: ParentNode = document): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`)];
}

function field(root: ParentNode, testid: string): HTMLInputElement {
  const el = root.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
  if (!el) throw new Error(`no ${testid}`);
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLButtonElement) return el as HTMLInputElement;
  return (el.querySelector('input, textarea, button') ?? el) as HTMLInputElement;
}

function radios(section: HTMLElement): HTMLInputElement[] {
  return all('network-proxy-mode', section).flatMap((el) =>
    el instanceof HTMLInputElement ? [el] : [...el.querySelectorAll<HTMLInputElement>('input[type="radio"]')],
  );
}

async function mode(section: HTMLElement, value: string) {
  const radio = radios(section).find((r) => r.value === value);
  if (!radio) throw new Error(`no proxy mode ${value}`);
  await fireEvent.click(radio);
}

/** Types `value` into a field and leaves it (input, change, blur). */
async function enter(el: HTMLInputElement, value: string) {
  await fireEvent.input(el, { target: { value } });
  await fireEvent.change(el, { target: { value } });
  await fireEvent.blur(el);
}

const settle = (ms = 80) => new Promise((r) => setTimeout(r, ms));
const count = (cmd: CommandName) => calls(cmd).length;
const last = (cmd: CommandName): Json => calls(cmd).at(-1);

/** An auto-saving section already called `settings_set`; otherwise its Save button does. */
async function save(section: HTMLElement, before: number) {
  await settle();
  if (count('settings_set') > before) return;
  const screen = section.closest<HTMLElement>('[data-testid="settings-screen"]') ?? document.body;
  const button =
    document.querySelector<HTMLElement>('[data-testid="settings-save"], [data-testid="network-save"]') ??
    screen.querySelector<HTMLElement>('button[type="submit"]');
  if (!button) throw new Error('nothing saved and no Save button');
  await fireEvent.click(button);
  await waitFor(() => expect(count('settings_set')).toBeGreaterThan(before));
}

function lastNetwork(): Json {
  return last('settings_set')?.settings?.network;
}

/** Every `settings_set` carried the revision current at its time (0, 1, 2, … in the mocked engine). */
function expectRevisionsInOrder() {
  (calls('settings_set') as Json[]).forEach((c, i) => expect(c.expectedRevision ?? c.expected_revision, `settings_set #${i}`).toBe(i));
}

beforeEach(() => {
  setLang('en');
  notify.clear();
  settings.reset();
  dialog.open.mockReset();
  dialog.open.mockResolvedValue(null);
});

afterEach(() => cleanup());

describe('AC-19.a proxy', () => {
  it('ac19_a_proxy_modes_and_enabled_fields', async () => {
    const { section } = await open();
    expect(
      radios(section)
        .map((r) => r.value)
        .sort(),
    ).toEqual(['manual', 'off', 'pac', 'system']);
    expect(radios(section).find((r) => r.value === 'system')!.checked).toBe(true);
    expect(field(section, 'network-proxy-url').disabled).toBe(true);
    expect(field(section, 'network-pac-url').disabled).toBe(true);
    expect(field(section, 'network-no-proxy').tagName).toBe('TEXTAREA');

    await mode(section, 'manual');
    await waitFor(() => expect(field(section, 'network-proxy-url').disabled).toBe(false));
    expect(field(section, 'network-pac-url').disabled).toBe(true);

    await mode(section, 'pac');
    await waitFor(() => expect(field(section, 'network-pac-url').disabled).toBe(false));
    expect(field(section, 'network-proxy-url').disabled).toBe(true);
  });

  it('ac19_a_manual_proxy_saved_with_revision', async () => {
    const { section } = await open();
    await mode(section, 'manual');
    await waitFor(() => expect(field(section, 'network-proxy-url').disabled).toBe(false));
    await enter(field(section, 'network-proxy-url'), 'http://proxy.corp:3128');
    await enter(field(section, 'network-no-proxy'), 'localhost,.corp');
    await save(section, 0);
    await waitFor(() =>
      expect(lastNetwork()).toMatchObject({ proxy_mode: 'manual', proxy_url: 'http://proxy.corp:3128', no_proxy: 'localhost,.corp' }),
    );
    expect(lastNetwork()).toHaveProperty('pac_url');
    expectRevisionsInOrder();
  });

  it('ac19_a_pac_saved_with_revision', async () => {
    const { section } = await open();
    await mode(section, 'pac');
    await waitFor(() => expect(field(section, 'network-pac-url').disabled).toBe(false));
    await enter(field(section, 'network-pac-url'), 'http://wpad.corp/proxy.pac');
    await save(section, 0);
    await waitFor(() => expect(lastNetwork()).toMatchObject({ proxy_mode: 'pac', pac_url: 'http://wpad.corp/proxy.pac' }));
    expectRevisionsInOrder();
  });

  it('ac19_a_proxy_password_secret_set_not_in_settings', async () => {
    const pass = 'proxy-Pw-7';
    const { section } = await open({ proxy_mode: 'manual', proxy_url: 'http://user@proxy.corp:3128' });
    const input = field(section, 'network-proxy-password');
    expect(input.type).toBe('password');
    await enter(input, pass);
    await waitFor(() => expect(count('secret_set')).toBe(1));
    expect(last('secret_set').scope).toMatchObject({ type: 'proxy' });
    expect(last('secret_set').value).toBe(pass);
    await settle();
    expect(count('secret_set')).toBe(1);
    expect(JSON.stringify(calls('settings_set'))).not.toContain(pass);
  });
});

describe('AC-19.b CA and client certificates', () => {
  it('ac19_b_ca_add_via_picker', async () => {
    const { section } = await open({ ca_cert_paths: ['/certs/a.pem'] });
    dialog.open.mockResolvedValue('/certs/corp.pem');
    await fireEvent.click(field(section, 'network-ca-add'));
    await waitFor(() => expect(dialog.open).toHaveBeenCalledTimes(1));
    await save(section, 0);
    await waitFor(() => expect(lastNetwork()?.ca_cert_paths).toEqual(['/certs/a.pem', '/certs/corp.pem']));
    expectRevisionsInOrder();
  });

  it('ac19_b_ca_remove', async () => {
    const { section } = await open({ ca_cert_paths: ['/certs/a.pem', '/certs/b.pem'] });
    const removes = all('network-ca-remove', section);
    expect(removes.length).toBe(2);
    await fireEvent.click(removes[0]);
    await save(section, 0);
    await waitFor(() => expect(lastNetwork()?.ca_cert_paths).toEqual(['/certs/b.pem']));
  });

  it('ac19_b_cert_rows_add_remove', async () => {
    const { section } = await open({ client_certs: CERTS });
    const rows = all('network-cert-row', section);
    expect(rows.length).toBe(2);
    const shown = (row: HTMLElement) =>
      `${row.textContent ?? ''} ${[...row.querySelectorAll<HTMLInputElement>('input, textarea')].map((i) => i.value).join(' ')}`;
    for (const part of ['api.corp', '/c/a.pem', '/c/a.key']) expect(shown(rows[0])).toContain(part);
    expect(shown(rows[1])).toContain('*.mtls.corp');

    await fireEvent.click(field(section, 'network-cert-add'));
    await waitFor(() => expect(all('network-cert-row', section).length).toBe(3));
    expect(all('network-cert-row', section)[2].querySelector('[data-testid="network-cert-host"]')).not.toBeNull();

    const before = count('settings_set');
    await fireEvent.click(all('network-cert-row', section)[0].querySelector<HTMLElement>('[data-testid="network-cert-remove"]')!);
    await save(section, before);
    await waitFor(() => expect((lastNetwork()?.client_certs ?? []).map((c: Json) => c.host)).not.toContain('api.corp'));
    expect((lastNetwork()?.client_certs ?? []).map((c: Json) => c.host)).toContain('*.mtls.corp');
  });

  it('ac19_b_cert_passphrase_secret_set_not_in_settings', async () => {
    const pass = 'pp-Secret-9';
    const { section } = await open({ client_certs: CERTS });
    const input = field(all('network-cert-row', section)[0], 'network-cert-passphrase');
    expect(input.type).toBe('password');
    await enter(input, pass);
    await waitFor(() => expect(count('secret_set')).toBe(1));
    expect(last('secret_set').scope).toEqual({ type: 'client_cert', host: 'api.corp' });
    expect(last('secret_set').value).toBe(pass);
    await settle();
    expect(count('secret_set')).toBe(1);
    expect(JSON.stringify(calls('settings_set'))).not.toContain(pass);
  });
});

describe('AC-19.c stale revision and strings', () => {
  it('ac19_c_stale_revision_toast_and_reload', async () => {
    const fresh = userSettings({ proxy_mode: 'manual', proxy_url: 'http://fresh.corp:8080' });
    const { section } = await open(
      {},
      {
        extra: {
          settings_set: (_a, world) => {
            world.settings = fresh;
            world.revision = 7;
            throw { code: 'settings.stale_revision', message: 'stale', detail: {} };
          },
        },
      },
    );
    const gets = count('settings_get');
    await mode(section, 'off');
    await settle();
    if (count('settings_set') === 0) await save(section, 0).catch(() => undefined);
    await waitFor(() => expect(get(notify.errors).some((t) => t.error.code === 'settings.stale_revision')).toBe(true));
    expect(tCode('settings.stale_revision')).not.toBe('settings.stale_revision');
    await waitFor(() => expect(count('settings_get')).toBeGreaterThan(gets));
    const now = await reveal('settings-network');
    await waitFor(() => expect(field(now, 'network-proxy-url').value).toBe('http://fresh.corp:8080'));
  });

  it('ac19_c_network_strings_en_vi', async () => {
    const en = ids('en', 'settings.ftl');
    const vi = ids('vi', 'settings.ftl');
    expect(en).not.toBeNull();
    expect(vi).not.toBeNull();
    expect(en!.filter((id) => !vi!.includes(id))).toEqual([]);

    setLang('vi');
    const { section } = await open({ client_certs: CERTS, ca_cert_paths: ['/certs/a.pem'] }, { language: 'vi' });
    // `t()` falls back to the message id, so an id on screen is a missing string.
    const known = new Set([...en!, ...vi!]);
    const attrs = [...section.querySelectorAll<HTMLElement>('[placeholder], [aria-label], [title]')].flatMap((el) =>
      ['placeholder', 'aria-label', 'title'].map((a) => el.getAttribute(a) ?? ''),
    );
    const words = `${section.textContent ?? ''} ${attrs.join(' ')}`.split(/\s+/);
    expect(words.filter((w) => known.has(w) || /^(settings|network)-[a-z]+-[a-z-]+$/.test(w))).toEqual([]);
    expect(section.textContent?.trim()).toBeTruthy();
  });
});
