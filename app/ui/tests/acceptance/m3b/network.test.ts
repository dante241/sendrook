// Settings › Network (AC-19.a–c): proxy mode radios with the URL / PAC fields enabled only for their
// mode, NO_PROXY, saving through `settings_set` with the revision, the CA list (file picker add,
// remove), client certificate rows with the passphrase stored through `secret_set` (never in
// settings), and the stale-revision toast + reload. Layout (AC-19.c) is [manual]. The settings
// window's Network pane is rendered beside the booted app, which shares its settings store.

import { fireEvent, render, waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import SettingsScreen from '../../../src/lib/components/settings/SettingsScreen.svelte';
import { arg, byTestId, callCount, calls, commit, errorInfo, lastCall, one, reveal, toast, typeInto, type Json } from '../harness';
import { settle, trCode } from '../m2/helpers';
import { primaryButton, setValue } from '../m3/helpers';
import { bootM3b, expectEnKeysInVi, ftlIds, settingsWithNetwork, visibleText, type M3bState } from './helpers';

const picker = vi.hoisted(() => ({
  open: vi.fn(async (_opts?: unknown): Promise<string | string[] | null> => null),
}));
vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: picker.open,
  save: vi.fn(async () => null),
}));

async function networkSection(net: Json = {}, extra: Json = {}): Promise<{ section: HTMLElement; state: M3bState }> {
  picker.open.mockReset();
  picker.open.mockResolvedValue(null);
  const state = await bootM3b({
    world: { settings: settingsWithNetwork(net) },
    extra,
  });
  render(SettingsScreen, { section: 'network' });
  const section = await reveal('settings-network');
  return { section, state };
}

function radios(section: HTMLElement): HTMLInputElement[] {
  return byTestId('network-proxy-mode', section) as HTMLInputElement[];
}

async function mode(section: HTMLElement, value: string): Promise<void> {
  const radio = radios(section).find((r) => r.value === value);
  if (!radio) throw new Error(`no proxy mode ${value}`);
  await fireEvent.click(radio);
}

function field(section: HTMLElement, testid: string): HTMLInputElement {
  const el = one(testid, section);
  if (!el) throw new Error(`no ${testid}`);
  return el as HTMLInputElement;
}

/** Saves: an auto-saving section already called `settings_set`; otherwise its Save button does. */
async function save(section: HTMLElement, before: number): Promise<void> {
  await settle(80);
  if (callCount('settings_set') > before) return;
  const button =
    one('settings-save') ?? one('network-save', section) ?? primaryButton(section.closest('[data-testid="settings-screen"]') ?? section);
  await fireEvent.click(button);
  await waitFor(() => expect(callCount('settings_set')).toBeGreaterThan(before));
}

function lastNetwork(): Json {
  return lastCall('settings_set')?.settings?.network;
}

/** Every `settings_set` carried the revision current at its time (0, 1, 2, … in the mocked world). */
function expectRevisionsInOrder(): void {
  (calls('settings_set' as never) as Json[]).forEach((c, i) => expect(arg(c, 'expected_revision'), `settings_set #${i}`).toBe(i));
}

describe('AC-19.a proxy', () => {
  it('ac19_a_proxy_modes_and_enabled_fields', async () => {
    const { section } = await networkSection();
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
    const { section } = await networkSection();
    await mode(section, 'manual');
    await waitFor(() => expect(field(section, 'network-proxy-url').disabled).toBe(false));
    await setValue(field(section, 'network-proxy-url'), 'http://proxy.corp:3128');
    await fireEvent.blur(field(section, 'network-proxy-url'));
    const noProxy = field(section, 'network-no-proxy');
    await typeInto(noProxy, 'localhost,.corp');
    await fireEvent.blur(noProxy);
    await save(section, 0);
    await waitFor(() =>
      expect(lastNetwork()).toMatchObject({
        proxy_mode: 'manual',
        proxy_url: 'http://proxy.corp:3128',
        no_proxy: 'localhost,.corp',
      }),
    );
    expect(lastNetwork()).toHaveProperty('pac_url');
    expectRevisionsInOrder();
  });

  it('ac19_a_pac_saved', async () => {
    const { section } = await networkSection();
    await mode(section, 'pac');
    await waitFor(() => expect(field(section, 'network-pac-url').disabled).toBe(false));
    await setValue(field(section, 'network-pac-url'), 'http://wpad.corp/proxy.pac');
    await fireEvent.blur(field(section, 'network-pac-url'));
    await save(section, 0);
    await waitFor(() =>
      expect(lastNetwork()).toMatchObject({
        proxy_mode: 'pac',
        pac_url: 'http://wpad.corp/proxy.pac',
      }),
    );
    expectRevisionsInOrder();
  });

  it('ac19_a_proxy_password_only_for_user_without_password', async () => {
    for (const url of ['http://proxy.corp:3128', 'http://u:inline@proxy.corp:3128', 'http://@proxy.corp:3128']) {
      const { section } = await networkSection({ proxy_mode: 'manual', proxy_url: url });
      expect(field(section, 'network-proxy-password').disabled, url).toBe(true);
    }
    const { section } = await networkSection({ proxy_mode: 'manual', proxy_url: 'http://u@Proxy.Corp:3128/path' });
    const password = field(section, 'network-proxy-password');
    expect(password.disabled).toBe(false);
    await setValue(password, 'pw');
    await waitFor(() => expect(callCount('secret_set')).toBe(1));
    expect(lastCall('secret_set').scope).toEqual({ type: 'proxy', host: 'proxy.corp' });
  });
});

describe('AC-19.b CA and client certificates', () => {
  it('ac19_b_ca_add_via_picker', async () => {
    const { section } = await networkSection({
      ca_cert_paths: ['/certs/a.pem'],
    });
    picker.open.mockResolvedValue('/certs/corp.pem');
    await fireEvent.click(field(section, 'network-ca-add'));
    await waitFor(() => expect(picker.open).toHaveBeenCalledTimes(1));
    await save(section, 0);
    await waitFor(() => expect(lastNetwork()?.ca_cert_paths).toEqual(['/certs/a.pem', '/certs/corp.pem']));
  });

  it('ac19_b_ca_remove', async () => {
    const { section } = await networkSection({
      ca_cert_paths: ['/certs/a.pem', '/certs/b.pem'],
    });
    const removes = byTestId('network-ca-remove', section);
    expect(removes.length).toBe(2);
    await fireEvent.click(removes[0]);
    await save(section, 0);
    await waitFor(() => expect(lastNetwork()?.ca_cert_paths).toEqual(['/certs/b.pem']));
  });

  const CERTS = [
    { host: 'api.corp', cert_path: '/c/a.pem', key_path: '/c/a.key' },
    { host: '*.mtls.corp', cert_path: '/c/b.p12', key_path: null },
  ];

  it('ac19_b_cert_rows_add_remove', async () => {
    const { section } = await networkSection({ client_certs: CERTS });
    const rows = byTestId('network-cert-row', section);
    expect(rows.length).toBe(2);
    for (const part of ['api.corp', '/c/a.pem', '/c/a.key']) expect(visibleText(rows[0])).toContain(part);
    expect(visibleText(rows[1])).toContain('*.mtls.corp');

    await fireEvent.click(field(section, 'network-cert-add'));
    await waitFor(() => expect(byTestId('network-cert-row', section).length).toBe(3));
    const fresh = byTestId('network-cert-row', section)[2];
    expect(one('network-cert-host', fresh)).not.toBeNull();

    const before = callCount('settings_set');
    await fireEvent.click(one('network-cert-remove', byTestId('network-cert-row', section)[0])!);
    await save(section, before);
    await waitFor(() => expect((lastNetwork()?.client_certs ?? []).map((c: Json) => c.host)).not.toContain('api.corp'));
    expect((lastNetwork()?.client_certs ?? []).map((c: Json) => c.host)).toContain('*.mtls.corp');
  });

  it('ac19_b_cert_passphrase_secret_set', async () => {
    const pass = 'pp-Secret-9';
    const { section } = await networkSection({ client_certs: CERTS });
    const input = one('network-cert-passphrase', byTestId('network-cert-row', section)[0]) as HTMLInputElement;
    expect(input).not.toBeNull();
    expect(input.type).toBe('password');
    await commit(input, pass);
    await waitFor(() => expect(callCount('secret_set')).toBe(1));
    const call = lastCall('secret_set');
    expect(call.scope).toEqual({ type: 'client_cert', host: 'api.corp' });
    expect(call.value).toBe(pass);
    await settle(80);
    expect(callCount('secret_set')).toBe(1);
    expect(JSON.stringify(calls('settings_set' as never))).not.toContain(pass);
  });
});

describe('AC-19.c stale revision and strings', () => {
  it('ac19_c_stale_revision_toast_reload', async () => {
    const ref: { state?: M3bState } = {};
    const fresh = settingsWithNetwork({
      proxy_mode: 'manual',
      proxy_url: 'http://fresh.corp:8080',
    });
    const { section, state } = await networkSection(
      {},
      {
        settings_set: () => {
          ref.state!.world.settings = fresh;
          ref.state!.world.revision = 7;
          throw errorInfo('settings.stale_revision');
        },
      },
    );
    ref.state = state;
    const gets = callCount('settings_get');
    await mode(section, 'off');
    await settle(80);
    if (callCount('settings_set') === 0) await save(section, 0).catch(() => undefined);
    const t = await toast('settings.stale_revision');
    expect(trCode('en', 'settings.stale_revision')).not.toBe('settings.stale_revision');
    expect(t.textContent).toContain(trCode('en', 'settings.stale_revision'));
    await waitFor(() => expect(callCount('settings_get')).toBeGreaterThan(gets));
    const now = await reveal('settings-network');
    await waitFor(() => expect(field(now, 'network-proxy-url').value).toBe('http://fresh.corp:8080'));
  });

  it('ac19_c_network_strings_en_vi', () => {
    expectEnKeysInVi('settings.ftl');
    expect((ftlIds('en', 'settings.ftl') ?? []).some((id) => id.includes('network'))).toBe(true);
  });
});
