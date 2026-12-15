// Settings window › Privacy trusted workspaces: a two-column table (name + muted mono root in one cell, trusted date),
// row selection, one Revoke Trust button under the table that saves the list without the selected
// entry through `settings_set` with the revision, rows following `settings://changed`, the empty state,
// the stale-revision error card + reload, and en + vi strings.
//
// | Clause  | Tests |
// | AC-31.a | ac31_a_two_columns_one_row_per_entry, ac31_a_nav_named_privacy |
// | AC-31.b | ac31_b_revoke_disabled_until_row_selected, ac31_b_revoke_saves_without_selected |
// | AC-31.c | ac31_c_settings_changed_adds_row |
// | AC-31.d | ac31_d_empty_state, ac31_d_stale_revision_error_and_reload |
// | AC-28.b | ac28_b_trusted_strings_en_vi |

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppInfo_Serialize, TrustedWorkspace, UserSettings_Serialize } from '../../bindings';
import { setLang, tCode } from '../../i18n';
import { notify } from '../../stores/notify';
import { settings } from '../../stores/settings';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import SettingsWindow from '../../../SettingsWindow.svelte';

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));

type Json = any;

const ftl = import.meta.glob('../../../../../../locales/*/settings.ftl', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;

/** `id = value` pairs of `locales/<language>/settings.ftl`. */
function messages(language: string): Map<string, string> {
  const text = Object.entries(ftl).find(([path]) => path.split('/').at(-2) === language)?.[1] ?? '';
  return new Map([...text.matchAll(/^([A-Za-z][\w-]*)\s*=\s*(.*)$/gm)].map((m) => [m[1], m[2]]));
}

const trust = (id: string, root: string, ms: number): TrustedWorkspace => ({ id, root, trusted_unix_ms: ms });
const SHOP = trust('01HXTRUST0000000000000SHOP', '/Users/demo/Projects/storefront', Date.UTC(2025, 2, 14, 12));
const PAY = trust('01HXTRUST00000000000000PAY', '/Users/demo/work/payments-api', Date.UTC(2024, 10, 2, 12));
const DOCS = trust('01HXTRUST0000000000000DOCS', '/srv/repos/docs-site', Date.UTC(2026, 0, 20, 12));

function userSettings(trusted: TrustedWorkspace[], language = 'en'): UserSettings_Serialize {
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
    network: { proxy_mode: 'system', proxy_url: null, no_proxy: '', pac_url: null, ca_cert_paths: [], client_certs: [] },
    history: { max_days: 30, max_entries: 5000, max_body_bytes: 1_048_576, per_request: 10 },
    trusted_workspaces: trusted,
  } as UserSettings_Serialize;
}

const info = {
  version: '0.1.0',
  system_locale: null,
  settings_path: '/d/settings.json',
  data_dir: '/d',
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
} as AppInfo_Serialize;

interface World {
  settings: UserSettings_Serialize;
  revision: number;
}

/** The nav item of the settings window that reads `label`. */
function navItem(label: string): HTMLElement | undefined {
  const items = [...document.querySelectorAll<HTMLElement>('nav a, nav button, nav [role="tab"], nav li')];
  return items.find((el) => el.textContent?.trim() === label);
}

/** Opens the settings window over a mocked engine and goes to the nav item named "Privacy". */
async function open(trusted: TrustedWorkspace[], opts: { set?: (a: Json, w: World) => unknown } = {}) {
  const world: World = { settings: userSettings(trusted), revision: 3 };
  mockCommands({
    settings_get: () => ({ settings: world.settings, revision: world.revision }),
    settings_set: (a) => {
      if (opts.set) return opts.set(a, world);
      world.settings = a.settings;
      world.revision += 1;
      return { settings: world.settings, revision: world.revision };
    },
    app_info: () => info,
    window_has_main: () => true,
  });
  render(SettingsWindow);
  const privacy = await waitFor(() => navItem('Privacy') ?? Promise.reject(new Error('no nav item "Privacy"')));
  await fireEvent.click(privacy);
  return world;
}

const all = (id: string, root: ParentNode = document) => [...root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
const table = () => waitFor(() => all('settings-trusted-table')[0] ?? Promise.reject(new Error('no settings-trusted-table')));
const rows = () => all('settings-trusted-row');
const rowOf = (w: TrustedWorkspace) => rows().find((r) => r.textContent?.includes(w.root));
const revoke = () => all('settings-trusted-revoke')[0] as HTMLButtonElement;
const cells = (row: HTMLElement) => [...row.querySelectorAll<HTMLElement>('td, [role="cell"], [role="gridcell"]')];
const headers = (el: HTMLElement) => [...el.querySelectorAll<HTMLElement>('th, [role="columnheader"]')].map((h) => h.textContent?.trim());

beforeEach(() => {
  setLang('en');
  notify.clear();
  settings.reset();
});

afterEach(() => cleanup());

describe('AC-31.a table', () => {
  it('ac31_a_two_columns_one_row_per_entry', async () => {
    await open([SHOP, PAY]);
    const el = await table();
    expect(headers(el)).toEqual(['Trusted workspaces (scripts may run)', 'Trusted']);
    await waitFor(() => expect(rows().length).toBe(2));
    const expected = [
      [SHOP, 'storefront', '2025'],
      [PAY, 'payments-api', '2024'],
    ] as const;
    for (const [w, name, year] of expected) {
      const row = rowOf(w)!;
      expect(row).toBeDefined();
      const [first, second] = cells(row);
      expect(cells(row).length).toBe(2);
      expect(first.textContent).toContain(name);
      const root = [...first.querySelectorAll<HTMLElement>('*')].find((el) => el.textContent?.trim() === w.root);
      expect(root, `root of ${name} in its own element`).toBeDefined();
      expect(root!.classList.contains('mono'), 'root is monospace').toBe(true);
      expect(root!.classList.contains('dim'), 'root is muted').toBe(true);
      expect(second.textContent).toContain(year);
      expect(row.textContent).not.toContain(String(w.trusted_unix_ms));
    }
  });

  it('ac31_a_nav_named_privacy', async () => {
    await open([SHOP]);
    await table();
    expect(navItem('Privacy')).toBeDefined();
  });
});

describe('AC-31.b revoke', () => {
  it('ac31_b_revoke_disabled_until_row_selected', async () => {
    await open([SHOP, PAY]);
    await table();
    expect(all('settings-trusted-revoke').length).toBe(1);
    for (const row of rows()) expect(all('settings-trusted-revoke', row)).toEqual([]);
    expect(revoke().disabled).toBe(true);
    for (const row of rows()) expect(row.getAttribute('aria-selected')).not.toBe('true');
    await fireEvent.click(rowOf(PAY)!);
    await waitFor(() => expect(rowOf(PAY)!.getAttribute('aria-selected')).toBe('true'));
    expect(rowOf(SHOP)!.getAttribute('aria-selected')).not.toBe('true');
    expect(revoke().disabled).toBe(false);
  });

  it('ac31_b_revoke_saves_without_selected', async () => {
    await open([SHOP, PAY, DOCS]);
    await table();
    await fireEvent.click(rowOf(PAY)!);
    await waitFor(() => expect(revoke().disabled).toBe(false));
    await fireEvent.click(revoke());
    await waitFor(() => expect(calls('settings_set').length).toBe(1));
    const sent = calls('settings_set')[0] as Json;
    expect(sent.expectedRevision).toBe(3);
    expect(sent.settings.trusted_workspaces).toEqual([SHOP, DOCS]);
    await waitFor(() => expect(rows().length).toBe(2));
    expect(rowOf(PAY)).toBeUndefined();
  });
});

describe('AC-31.c settings changed', () => {
  it('ac31_c_settings_changed_adds_row', async () => {
    await open([SHOP]);
    await table();
    await waitFor(() => expect(rows().length).toBe(1));
    await emitEvent('settings://changed', { settings: userSettings([SHOP, DOCS]), revision: 9 });
    await waitFor(() => expect(rows().length).toBe(2));
    expect(rowOf(DOCS)!.textContent).toContain('docs-site');
  });
});

describe('AC-31.d edges', () => {
  it('ac31_d_empty_state', async () => {
    await open([]);
    await waitFor(() => expect(all('settings-trusted-empty').length).toBe(1));
    expect(rows()).toEqual([]);
    expect(all('settings-trusted-empty')[0].textContent?.trim()).toBeTruthy();
  });

  it('ac31_d_stale_revision_error_and_reload', async () => {
    await open([SHOP, PAY], {
      set: (_a, w) => {
        w.settings = userSettings([SHOP, PAY, DOCS]);
        w.revision = 7;
        throw { code: 'settings.stale_revision', message: 'stale', detail: {} };
      },
    });
    await table();
    const gets = calls('settings_get').length;
    await fireEvent.click(rowOf(SHOP)!);
    await waitFor(() => expect(revoke().disabled).toBe(false));
    await fireEvent.click(revoke());
    const message = tCode('settings.stale_revision');
    expect(message).not.toBe('settings.stale_revision');
    const card = await waitFor(
      () =>
        [...document.querySelectorAll<HTMLElement>('[role="alert"]')].find((el) => el.textContent?.includes(message)) ??
        Promise.reject(new Error('no error card')),
    );
    expect(card.isConnected).toBe(true);
    await waitFor(() => expect(calls('settings_get').length).toBeGreaterThan(gets));
    await waitFor(() => expect(rows().length).toBe(3));
    expect(rowOf(DOCS)).toBeDefined();
  });
});

describe('AC-28.b strings', () => {
  it('ac28_b_trusted_strings_en_vi', async () => {
    const en = messages('en');
    const vi = messages('vi');
    const keys = [...en.keys()].filter((k) => k.startsWith('settings-trusted-'));
    expect(keys.length).toBeGreaterThan(0);
    expect(keys.filter((k) => !vi.has(k))).toEqual([]);
    expect([...vi.keys()].filter((k) => k.startsWith('settings-trusted-') && !en.has(k))).toEqual([]);
    for (const k of keys) expect(`${en.get(k)} ${vi.get(k)}`).not.toContain('—');

    await open([SHOP]);
    await table();
    await emitEvent('settings://changed', { settings: userSettings([SHOP], 'vi'), revision: 20 });
    await waitFor(() => {
      const shown = headers(all('settings-trusted-table')[0]);
      expect(shown.length).toBe(2);
      expect(shown).not.toEqual(['Trusted workspaces (scripts may run)', 'Trusted']);
    });
    const words = `${document.body.textContent ?? ''} ${revoke().getAttribute('aria-label') ?? ''}`.split(/\s+/);
    expect(words.filter((w) => /^settings-trusted-[a-z-]+$/.test(w))).toEqual([]);
  });
});
