// App shell: split layout, sidebar toggle, status bar, shortcuts + cheat sheet,
// theme/font/zoom, language, error toasts, Settings screen, workspace switch,
// and the static no-hard-coded-text rule (AC-13, AC-14, AC-16.c, AC-17.a–b,
// AC-18.c, AC-20.a/f/h).

import { fireEvent, screen, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import SettingsScreen from '../../src/lib/components/settings/SettingsScreen.svelte';
import {
  ID,
  appInfo,
  arg,
  boot,
  bootWorkspace,
  callCount,
  errorInfo,
  lastCall,
  one,
  openRequest,
  press,
  reveal,
  shown,
  toast,
  tr,
  typeInto,
  userSettings,
  type Json,
} from './harness';

const SHORTCUT_IDS = [
  'send',
  'save',
  'new-request',
  'close-tab',
  'focus-url',
  'cancel',
  'cheatsheet',
  'toggle-orientation',
  'toggle-sidebar',
  ...Array.from({ length: 9 }, (_, i) => `tab-${i + 1}`),
];

function lastSettings(): Json {
  const a = lastCall('settings_set');
  return a?.settings ?? a?.s ?? (a ? Object.values(a)[0] : undefined);
}

function pane(): HTMLElement {
  const p = one('split-pane');
  if (!p) throw new Error('split-pane missing');
  return p;
}

function fakeRect(el: HTMLElement, size = 1000) {
  el.getBoundingClientRect = () =>
    ({ x: 0, y: 0, left: 0, top: 0, right: size, bottom: size, width: size, height: size, toJSON() {} }) as DOMRect;
}

async function dragSplitter(to: number) {
  fakeRect(pane());
  const splitter = (await screen.findByTestId('splitter')) as HTMLElement;
  const at = { clientX: to, clientY: to, pointerId: 1, bubbles: true, buttons: 1 };
  await fireEvent.pointerDown(splitter, { clientX: 500, clientY: 500, pointerId: 1, buttons: 1 });
  await fireEvent.mouseDown(splitter, { clientX: 500, clientY: 500, buttons: 1 });
  for (const target of [splitter, window as never, document as never]) {
    await fireEvent.pointerMove(target, at);
    await fireEvent.mouseMove(target, at);
  }
  for (const target of [splitter, window as never, document as never]) {
    await fireEvent.pointerUp(target, at);
    await fireEvent.mouseUp(target, at);
  }
}

function cssVar(name: string): string {
  return document.documentElement.style.getPropertyValue(name).trim();
}

const realPlatform = Object.getOwnPropertyDescriptor(Navigator.prototype, 'platform');

function setPlatform(value: string) {
  Object.defineProperty(navigator, 'platform', { value, configurable: true });
}

afterEach(() => {
  delete (navigator as Json).platform;
  if (realPlatform) Object.defineProperty(Navigator.prototype, 'platform', realPlatform);
});

describe('layout', () => {
  it('ac13_a_mod_alt_l_toggles_orientation', async () => {
    await bootWorkspace();
    expect(pane().dataset.orientation).toBe('vertical');
    press('l', { mod: true, alt: true, code: 'KeyL' }, document.body);
    await waitFor(() => expect(pane().dataset.orientation).toBe('horizontal'));
    press('l', { mod: true, alt: true, code: 'KeyL' }, document.body);
    await waitFor(() => expect(pane().dataset.orientation).toBe('vertical'));
  });

  it('ac13_b_splitter_drag_saves_ratio', async () => {
    await bootWorkspace();
    await dragSplitter(300);
    await waitFor(() => expect(lastSettings()?.layout?.split_ratio).toBeCloseTo(0.3, 2));
  });

  it('ac13_c_mod_b_toggles_sidebar', async () => {
    await bootWorkspace();
    expect(shown(one('sidebar'))).toBe(true);
    press('b', { mod: true, code: 'KeyB' }, document.body);
    await waitFor(() => expect(shown(one('sidebar'))).toBe(false));
    press('b', { mod: true, code: 'KeyB' }, document.body);
    await waitFor(() => expect(shown(one('sidebar'))).toBe(true));
  });

  it('ac13_d_status_bar_workspace_env_proxy', async () => {
    await bootWorkspace({ settings: userSettings({ network: { proxy_mode: 'manual', proxy_url: 'http://proxy.local:3128' } }) });
    expect((await screen.findByTestId('status-workspace')).textContent).toContain('Demo WS');
    expect((await screen.findByTestId('status-env')).querySelector('.face')?.textContent?.trim()).toBe(tr('en', 'status-env-none'));
    await waitFor(() => expect(shown(one('status-proxy'))).toBe(true));
    expect(one('status-proxy')!.textContent?.trim()).toBe(tr('en', 'status-proxy-host', { host: 'proxy.local:3128' }));
  });

  it('ac13_e_ratio_clamped_and_system_proxy_by_default', async () => {
    await bootWorkspace();
    await waitFor(() => expect(one('status-proxy')!.textContent?.trim()).toBe(tr('en', 'status-proxy-system')));
    await dragSplitter(10);
    await waitFor(() => expect(lastSettings()?.layout?.split_ratio).toBeCloseTo(0.15, 5));
    await dragSplitter(990);
    await waitFor(() => expect(lastSettings()?.layout?.split_ratio).toBeCloseTo(0.85, 5));
  });

  it('ac13_f_window_resize_keeps_ratio', async () => {
    await bootWorkspace({ settings: userSettings({ layout: { orientation: 'Vertical', sidebar_visible: true, sidebar_px: 260, split_ratio: 0.3 } }) });
    const before = pane().outerHTML;
    const saves = callCount('settings_set');
    window.innerWidth = 640;
    window.innerHeight = 480;
    window.dispatchEvent(new Event('resize'));
    await new Promise((r) => setTimeout(r, 50));
    expect(pane().outerHTML).toBe(before);
    const after = callCount('settings_set') > saves ? lastSettings()?.layout?.split_ratio : 0.3;
    expect(after).toBeCloseTo(0.3, 5);
  });
});

describe('shortcuts', () => {
  it('ac14_a_send_save_new', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    press('Enter', { mod: true }, document.body);
    await waitFor(() => expect(callCount('request_send')).toBe(1));
    expect(arg(lastCall('request_send'), 'id')).toBe(ID.list);
    press('s', { mod: true, code: 'KeyS' }, document.body);
    await waitFor(() => expect(lastCall('request_save')).toEqual({ id: ID.list }));
    press('n', { mod: true, code: 'KeyN' }, document.body);
    await waitFor(() => expect(callCount('item_create')).toBe(1));
    expect(lastCall('item_create')).toMatchObject({ kind: 'Request', index: null });
  });

  it('ac14_c_mod_l_focuses_url', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    (document.activeElement as HTMLElement | null)?.blur();
    press('l', { mod: true, code: 'KeyL' }, document.body);
    await waitFor(() => expect(document.activeElement).toBe(one('url-input')));
  });

  it('ac14_e_cheatsheet_lists_every_shortcut', async () => {
    await bootWorkspace();
    press('?', { shift: true }, document.body);
    const sheet = await screen.findByTestId('cheatsheet');
    // A row shared by several commands (Go to tab 1 to 9) names each of them.
    const ids = Array.from(sheet.querySelectorAll<HTMLElement>('[data-shortcut-id]')).flatMap((e) => (e.dataset.shortcutId ?? '').split(' '));
    for (const id of SHORTCUT_IDS) expect(ids).toContain(id);
    press('Escape', {}, sheet);
    await waitFor(() => expect(one('cheatsheet')).toBeNull());

    press('/', { mod: true, code: 'Slash' }, document.body);
    await screen.findByTestId('cheatsheet');
  });

  it('ac14_f_theme_font_zoom', async () => {
    await boot({ settings: userSettings({ theme: 'Dark', editor_font: 'JetBrains Mono', editor_font_size: 15, ui_zoom_pct: 110 }) });
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('dark'));
    await waitFor(() => expect(cssVar('--editor-font')).toContain('JetBrains Mono'));
    expect(cssVar('--editor-font-size')).toContain('15');
    expect(cssVar('--ui-zoom')).toMatch(/1\.1|110/);

    await boot({ settings: userSettings({ theme: 'Light' }) });
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('light'));

    await boot({ settings: userSettings({ theme: 'System' }) }, { darkScheme: true });
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('dark'));
    await boot({ settings: userSettings({ theme: 'System' }) }, { darkScheme: false });
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('light'));
  });

  it('ac14_g_modal_open_only_escape_works', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    press('?', { shift: true }, document.body);
    const sheet = await screen.findByTestId('cheatsheet');
    press('s', { mod: true, code: 'KeyS' }, sheet);
    press('Enter', { mod: true }, sheet);
    press('n', { mod: true, code: 'KeyN' }, sheet);
    press('b', { mod: true, code: 'KeyB' }, sheet);
    await new Promise((r) => setTimeout(r, 50));
    expect(callCount('request_save')).toBe(0);
    expect(callCount('request_send')).toBe(0);
    expect(callCount('item_create')).toBe(0);
    expect(shown(one('sidebar'))).toBe(true);
    press('Escape', {}, sheet);
    await waitFor(() => expect(one('cheatsheet')).toBeNull());
  });

  it('ac14_h_mac_uses_meta_others_ctrl', async () => {
    setPlatform('MacIntel');
    await bootWorkspace();
    await openRequest(ID.list, true);
    press('s', { mod: true, mac: false, code: 'KeyS' }, document.body);
    await new Promise((r) => setTimeout(r, 50));
    expect(callCount('request_save')).toBe(0);
    press('s', { mod: true, mac: true, code: 'KeyS' }, document.body);
    await waitFor(() => expect(callCount('request_save')).toBe(1));

    setPlatform('Linux x86_64');
    await bootWorkspace();
    await openRequest(ID.list, true);
    press('s', { mod: true, mac: true, code: 'KeyS' }, document.body);
    await new Promise((r) => setTimeout(r, 50));
    expect(callCount('request_save')).toBe(0);
    press('s', { mod: true, mac: false, code: 'KeyS' }, document.body);
    await waitFor(() => expect(callCount('request_save')).toBe(1));
  });
});

describe('startup workspace', () => {
  it('with Welcome off the main window opens the workspace the bootstrap names', async () => {
    await boot({ settings: userSettings({ show_welcome: false, recent_workspaces: ['/w', '/other'] }) });
    await waitFor(() => expect(callCount('workspace_open')).toBe(1));
    expect(arg(lastCall('workspace_open'), 'path')).toBe('/w');
  });

  it('with Welcome on the main window opens no workspace despite recent ones', async () => {
    await boot({ settings: userSettings({ show_welcome: true, recent_workspaces: ['/w', '/other'] }) });
    await waitFor(() => expect(callCount('window_bootstrap')).toBe(1));
    await new Promise((r) => setTimeout(r, 50));
    expect(callCount('workspace_open')).toBe(0);
  });
});

describe('workspace switch', () => {
  it('ac16_c_dirty_drafts_prompt_before_open', async () => {
    await bootWorkspace({
      dirty: [ID.list],
      settings: userSettings({ recent_workspaces: ['/w', '/other'] }),
    });
    // The sidebar shows the tree on its own; wait for the startup open of the last workspace.
    await waitFor(() => expect(callCount('workspace_open')).toBeGreaterThan(0));
    const opens = callCount('workspace_open');
    await fireEvent.click(await reveal('ws-button'));
    const item = await reveal('ws-recent-item');
    const other = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="ws-recent-item"]')).find(
      (e) => e.dataset.path === '/other',
    ) ?? item;
    await fireEvent.click(other);
    await screen.findByTestId('confirm-dialog');
    expect(callCount('workspace_open')).toBe(opens);
    await fireEvent.click(await screen.findByTestId('confirm-cancel'));
    await waitFor(() => expect(one('confirm-dialog')).toBeNull());
    expect(callCount('workspace_open')).toBe(opens);
  });
});

describe('language', () => {
  it('ac17_a_system_locale_vi', async () => {
    await bootWorkspace({ settings: userSettings({ language: null }), info: appInfo({ system_locale: 'vi-VN' }) });
    await waitFor(async () =>
      expect((await screen.findByTestId('status-env')).querySelector('.face')?.textContent?.trim()).toBe(tr('vi', 'status-env-none')),
    );
    expect(tr('vi', 'status-env-none')).not.toBe(tr('en', 'status-env-none'));
  });

  it('ac17_b_switch_to_english_without_reload', async () => {
    let reloads = 0;
    const realLocation = window.location;
    Object.defineProperty(window, 'location', {
      value: { ...realLocation, reload: () => reloads++ },
      configurable: true,
    });
    try {
      await bootWorkspace({ settings: userSettings({ language: 'vi' }) });
      await waitFor(async () =>
        expect((await screen.findByTestId('status-env')).querySelector('.face')?.textContent?.trim()).toBe(tr('vi', 'status-env-none')),
      );
      const select = (await reveal('settings-language', SettingsScreen)) as HTMLSelectElement;
      await fireEvent.change(select, { target: { value: 'en' } });
      await waitFor(() => expect(lastSettings()?.language).toBe('en'));
      await waitFor(() => expect(one('status-env')!.querySelector('.face')?.textContent?.trim()).toBe(tr('en', 'status-env-none')));
      expect(reloads).toBe(0);
    } finally {
      Object.defineProperty(window, 'location', { value: realLocation, configurable: true });
    }
  });
});

describe('settings screen and errors', () => {
  async function settingsScreen() {
    await bootWorkspace();
    await reveal('settings-language', SettingsScreen);
  }

  async function set(testid: string, value: string | boolean) {
    const el = (await screen.findByTestId(testid)) as HTMLInputElement;
    if (typeof value === 'boolean') {
      if (el.checked !== value) await fireEvent.click(el);
    } else if (el.tagName === 'SELECT') {
      await fireEvent.change(el, { target: { value } });
    } else {
      await typeInto(el, value);
      await fireEvent.blur(el);
    }
  }

  it('ac20_a_settings_screen_saves_values', async () => {
    await settingsScreen();
    await set('settings-proxy', 'http://127.0.0.1:3128');
    await waitFor(() => expect(JSON.stringify(lastSettings()?.defaults?.proxy)).toContain('127.0.0.1:3128'));
    await set('settings-timeout', '200');
    await waitFor(() => expect(lastSettings()?.defaults?.timeout_ms).toBe(200));
    await set('settings-ca', '/certs/ca.pem');
    await waitFor(() => expect(lastSettings()?.ca_cert_path).toBe('/certs/ca.pem'));
    await set('settings-theme', 'Dark');
    await waitFor(() => expect(String(lastSettings()?.theme).toLowerCase()).toBe('dark'));
    await set('settings-font', 'Fira Code');
    await waitFor(() => expect(lastSettings()?.editor_font).toBe('Fira Code'));
    await set('settings-font-size', '14');
    await waitFor(() => expect(lastSettings()?.editor_font_size).toBe(14));
    // Zoom is picked from the offered percentages.
    await set('settings-zoom', '125');
    await waitFor(() => expect(lastSettings()?.ui_zoom_pct).toBe(125));
    await set('settings-allow-outside', true);
    await waitFor(() => expect(lastSettings()?.allow_outside_workspace).toBe(true));
    await set('settings-language', 'vi');
    await waitFor(() => expect(lastSettings()?.language).toBe('vi'));
    await set('settings-language', 'system');
    await waitFor(() => expect(lastSettings()?.language ?? null).toBeNull());
    // Display limit is entered in MB or bytes; either way 1 MB must be stored.
    const limit = (await screen.findByTestId('settings-display-limit')) as HTMLInputElement;
    await set('settings-display-limit', /mb/i.test(limit.closest('label')?.textContent ?? '') || Number(limit.value) < 1024 ? '1' : '1048576');
    await waitFor(() => expect(lastSettings()?.display_limit_bytes).toBe(1048576));
  });

  it('ac20_f_error_toast_has_code_and_details', async () => {
    await bootWorkspace({
      handlers: {
        request_save: () => {
          throw errorInfo('workspace.io', { path: '/w/x.req.yaml', os_error: 'EROFS-30' }, 'disk said no');
        },
      },
    });
    await openRequest(ID.list, true);
    press('s', { mod: true, code: 'KeyS' }, document.body);
    const t = await toast('workspace.io');
    expect(t.textContent).toContain('workspace.io');
    // The sentence may quote message and path; the detail list only shows after Details.
    const times = (text: string, part: string) => text.split(part).length - 1;
    const before = t.textContent ?? '';
    expect(before).not.toContain('EROFS-30');
    await fireEvent.click(t.querySelector('[data-testid="error-card-details"]') ?? (await screen.findByTestId('error-card-details')));
    await waitFor(() => {
      const after = t.textContent ?? '';
      expect(after).toContain('EROFS-30');
      expect(times(after, 'disk said no')).toBe(times(before, 'disk said no') + 1);
      expect(times(after, '/w/x.req.yaml')).toBe(times(before, '/w/x.req.yaml') + 1);
    });
  });

  it('ac20_g_unreadable_settings_file_toasts_code_and_details_at_boot', async () => {
    const path = '/data/settings.json';
    await boot({
      info: appInfo({
        settings_error: errorInfo('engine.settings_parse', { path, line: '1', column: '3' }, 'expected value at line 1'),
      }),
    });
    const t = await toast('engine.settings_parse');
    expect(t.textContent).toContain('engine.settings_parse');
    await fireEvent.click(t.querySelector('[data-testid="error-card-details"]') ?? (await screen.findByTestId('error-card-details')));
    await waitFor(() => {
      const text = document.body.textContent ?? '';
      expect(text).toContain('expected value at line 1');
      expect(text).toContain(path);
    });
  });

  it('ac20_h_data_dir_readonly_with_open_button', async () => {
    await settingsScreen();
    const dir = (await screen.findByTestId('settings-data-dir')) as HTMLInputElement;
    expect(`${dir.value ?? ''}${dir.textContent ?? ''}`).toContain('/data');
    expect(dir.tagName !== 'INPUT' || dir.readOnly || dir.disabled).toBe(true);
    await fireEvent.click(await screen.findByTestId('settings-data-dir-reveal'));
    await waitFor(() => expect(callCount('app_reveal_data_dir')).toBe(1));
  });
});

// ---------------------------------------------------------------- static rule

const svelteSources = import.meta.glob('../../src/**/*.svelte', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

/** Replaces every `{…}` expression (nested braces, strings) with a placeholder. */
function stripExpressions(markup: string): string {
  let out = '';
  let depth = 0;
  let quote: string | null = null;
  for (const ch of markup) {
    if (depth === 0) {
      if (ch === '{') depth = 1;
      else out += ch;
      continue;
    }
    if (quote) {
      if (ch === quote) quote = null;
    } else if (ch === '"' || ch === "'" || ch === '`') {
      quote = ch;
    } else if (ch === '{') {
      depth++;
    } else if (ch === '}' && --depth === 0) {
      out += '\u0001';
    }
  }
  return out;
}

/** Literal human text in markup: text nodes or translatable attributes with letters. */
function hardcoded(source: string): string[] {
  const markup = stripExpressions(
    source
      .replace(/<script[\s\S]*?<\/script>/g, '')
      .replace(/<style[\s\S]*?<\/style>/g, '')
      .replace(/<!--[\s\S]*?-->/g, ''),
  );
  const found: string[] = [];
  const attr = /\s(title|placeholder|aria-label|alt|label)\s*=\s*(["'])([^"']*)\2/g;
  for (const m of markup.matchAll(attr)) {
    if (/\p{L}/u.test(m[3])) found.push(`${m[1]}="${m[3]}"`);
  }
  for (const chunk of markup.replace(/<[^>]*>/g, '\u0000').split('\u0000')) {
    const text = chunk.replace(/\u0001/g, '').trim();
    if (/\p{L}/u.test(text)) found.push(text);
  }
  return found;
}

describe('no hard-coded text', () => {
  it('ac18_c_no_hardcoded_svelte', () => {
    const files = Object.keys(svelteSources);
    expect(files.length).toBeGreaterThan(0);
    const violations = Object.entries(svelteSources).flatMap(([file, src]) =>
      hardcoded(src).map((v) => `${file}: ${v}`),
    );
    expect(violations).toEqual([]);
  });
});
