import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { FluentBundle, FluentResource } from '@fluent/bundle';
import { mockWindows } from '@tauri-apps/api/mocks';
import { compile } from 'svelte/compiler';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from '../App.svelte';
import { calls, emitEvent, mockCommands } from '../test/ipc-mock';
import { lang, setLang, t } from './i18n';
import { fold } from './i18n/fold';
import { formatDate, formatDuration, formatSize } from './i18n/format';
import type { ResponseEvent } from './bindings';
import { IpcError, ipc, type CommandName } from './ipc';
import { responses } from './stores/responses';
import { settings } from './stores/settings';
import { tabs } from './stores/tabs';
import { notify } from './stores/notify';

type Fs = { readFileSync(path: string, encoding: 'utf8'): string };
// Vitest blanks CSS imports (even `?raw`), so the base sheet is read from disk.
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(
  'node:fs',
) as Fs;
const here = decodeURIComponent(new URL(import.meta.url).pathname).replace(/^\/([A-Za-z]:)/, '$1');
const baseCss = fs.readFileSync(here.replace(/[^/]+$/, 'styles/base.css'), 'utf8');
const componentsCss = fs.readFileSync(here.replace(/[^/]+$/, 'styles/components.css'), 'utf8');

/** The main window's `show` (Tauri window plugin), mocked like a command. */
const SHOW = 'plugin:window|show' as CommandName;

// ---------------------------------------------------------------- Fluent reference

const sources = import.meta.glob('../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

function tr(language: string, id: string, args: Record<string, string | number> = {}): string {
  for (const l of [language, 'en']) {
    const bundle = new FluentBundle(l, { useIsolating: false });
    for (const [path, text] of Object.entries(sources)) {
      if (path.includes(`/locales/${l}/`)) bundle.addResource(new FluentResource(text));
    }
    const msg = bundle.getMessage(id);
    if (msg?.value) return bundle.formatPattern(msg.value, args);
  }
  return id;
}

// ---------------------------------------------------------------- mocked world

const WS = '01HXFOUNDC0000000000000C1';
const REQ = '01HXFOUNDR0000000000000R1';

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

function userSettings(patch: Record<string, unknown> = {}): any {
  return {
    language: 'en',
    theme: 'Light',
    editor_font: null,
    editor_font_size: 13,
    ui_zoom_pct: 100,
    layout: { orientation: 'Vertical', sidebar_visible: true, sidebar_px: 260, split_ratio: 0.5 },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2097152,
    allow_outside_workspace: false,
    recent_workspaces: ['/w'],
    ...patch,
  };
}

function world(opts: { settings?: any; info?: any; dirty?: boolean; handlers?: Handlers } = {}): Handlers {
  let current = opts.settings ?? userSettings();
  let revision = 0;
  const request = {
    id: REQ,
    name: 'List users',
    method: 'GET',
    url: 'https://api.x/users',
    params: [],
    path_params: [],
    headers: [],
    disabled_auto_headers: [],
    body: { type: 'none' },
    auth: { type: 'inherit' },
    settings: {},
  };
  const tree = {
    root: '/w',
    name: 'Demo WS',
    read_only: false,
    nodes: [
      { id: WS, kind: 'Collection', name: 'Users', method: null, url: null, children: [
        { id: REQ, kind: 'Request', name: 'List users', method: 'GET', url: 'https://api.x/users', children: [] },
      ] },
    ],
  };
  const draft = () => ({ request, dirty: Boolean(opts.dirty), conflict: null });
  const explain = {
    effective: { timeout_ms: 0, follow_redirects: true, max_redirects: 10, verify_tls: true, proxy: null, client_cert: null, spill_bytes: 10485760 },
    sources: { timeout_ms: 'Default', follow_redirects: 'Default', max_redirects: 'Default', verify_tls: 'Default', proxy: 'Default', client_cert: 'Default', spill_bytes: 'Default' },
    levels: [],
  };
  return {
    app_info: () => ({ version: '0.1.0', system_locale: 'en-US', settings_path: '/data/settings.json', data_dir: '/data', startup_ms: 1, platform: 'linux', appearance: null, ...opts.info }),
    app_data_dir_notice: () => null,
    app_reveal_data_dir: () => null,
    settings_get: () => ({ settings: current, revision }),
    settings_set: (a) => {
      current = a.settings;
      revision += 1;
      return { settings: current, revision };
    },
    window_bootstrap: () => ({
      label: 'main',
      window_key: 'main',
      workspace: null,
      startup_workspace: current.recent_workspaces?.[0] ?? null,
      tabs: [],
      active_tab: null,
      secondary_tab: null,
      settings: { settings: current, revision },
    }),
    workspace_open: () => ({ tree, warnings: [] }),
    workspace_create: () => ({ tree, warnings: [] }),
    workspace_tree: () => tree,
    workspace_recent: () => current.recent_workspaces,
    workspace_local_get: () => ({ tabs: [], active_tab: null, secondary_tab: null, focused_pane: 'primary' }),
    workspace_local_set: () => null,
    workspace_dirty: () => (opts.dirty ? [REQ] : []),
    template_list: () => ({ workspace: null, items: [], warnings: [] }),
    plugin_list: () => ({ plugins: [], auth_types: [], functions: [], limits: { timeout_ms: 5000, memory_bytes: 67108864 }, warnings: [] }),
    env_list: () => ({ environments: [], globals: [], active: null, revision: 0 }),
    workspace_relative_path: (a) => a.path,
    item_create: () => [REQ, tree],
    item_rename: () => tree,
    item_delete: () => ({ undo: 1, tree }),
    item_restore: () => tree,
    item_duplicate: () => [REQ, tree],
    item_move: () => tree,
    item_path: () => '/w/users/list-users.req.yaml',
    item_reveal: () => null,
    settings_explain: () => explain,
    settings_set_level: () => explain,
    request_get: () => draft(),
    request_edit: () => draft(),
    request_save: () => draft(),
    request_discard: () => draft(),
    request_resolve_conflict: () => draft(),
    request_auto_headers: () => [],
    request_bulk_to_text: () => '',
    request_bulk_from_text: () => [],
    request_format_body: (a) => a.text,
    request_import_curl: () => [draft(), []],
    request_export_snippet: () => ({ text: "curl 'https://api.x/users'", warnings: [] }),
    request_send: () => null,
    request_cancel: () => true,
    response_text: () => ({ start: 0, lines: [], total_lines: 0 }),
    response_bytes: () => '',
    response_search: () => [],
    response_save: () => 0,
    response_close: () => null,
    [SHOW]: () => null,
    ...opts.handlers,
  };
}

async function boot(opts: Parameters<typeof world>[0] = {}) {
  cleanup();
  resetRoot();
  mockCommands(world(opts));
  mockWindows('main');
  // Tabs and settings are module state: each boot starts with none, like a fresh page.
  tabs.restore([], null);
  settings.reset();
  const result = render(App);
  await waitFor(() => expect(calls('settings_get').length).toBeGreaterThan(0));
  if ((opts.settings ?? userSettings()).recent_workspaces.length > 0) {
    await waitFor(() => expect(calls('workspace_local_get').length).toBeGreaterThan(0));
  }
  return result;
}

/** What the app writes on `<html>` (theme, platform class, inline tokens, readiness) is cleared between boots. */
function resetRoot() {
  for (const attr of ['class', 'style', 'data-theme', 'data-theme-ready']) document.documentElement.removeAttribute(attr);
}

// ---------------------------------------------------------------- DOM helpers

function arg(a: any, snake: string): any {
  const camel = snake.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
  return a?.[snake] ?? a?.[camel];
}

function last(cmd: CommandName): any {
  const all = calls(cmd) as any[];
  return all[all.length - 1];
}

function one(id: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

/** Hidden = detached, `hidden`, `aria-hidden`, or not rendered (`display: none` / `visibility: hidden`). */
function shown(el: HTMLElement | null): boolean {
  if (!el || !el.isConnected) return false;
  for (let e: HTMLElement | null = el; e; e = e.parentElement) {
    if (e.hidden || e.getAttribute('aria-hidden') === 'true') return false;
    const style = getComputedStyle(e);
    if (style.display === 'none' || style.visibility === 'hidden') return false;
  }
  return true;
}

let mac = false;

function press(
  key: string,
  mods: { mod?: boolean; alt?: boolean; shift?: boolean; code?: string; meta?: boolean; ctrl?: boolean } = {},
) {
  fireEvent.keyDown(document.activeElement ?? document.body, {
    key,
    code: mods.code,
    metaKey: mods.meta ?? (Boolean(mods.mod) && mac),
    ctrlKey: mods.ctrl ?? (Boolean(mods.mod) && !mac),
    altKey: Boolean(mods.alt),
    shiftKey: Boolean(mods.shift),
    bubbles: true,
  });
}

const USER_AGENTS: Record<string, string> = {
  MacIntel: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)',
  Win32: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko)',
};

function setPlatform(platform: 'MacIntel' | 'Win32') {
  Object.defineProperty(navigator, 'platform', { value: platform, configurable: true });
  Object.defineProperty(navigator, 'userAgent', { value: USER_AGENTS[platform], configurable: true });
  mac = platform === 'MacIntel';
}

/** Open modal dialogs, recognised by their standard semantics. */
function openModals(): HTMLElement[] {
  return Array.from(
    document.querySelectorAll<HTMLElement>('dialog[open], [role="dialog"], [role="alertdialog"], [aria-modal="true"]'),
  ).filter(shown);
}

function stubColorScheme(dark: boolean) {
  window.matchMedia = ((query: string) => ({
    matches: query.includes('dark') ? dark : false,
    media: query,
    onchange: null,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {},
    dispatchEvent: () => false,
  })) as never;
}

async function openTab() {
  tabs.openPinned(REQ);
  await waitFor(() => expect(one('split-pane')).not.toBeNull());
}

afterEach(() => {
  vi.restoreAllMocks();
  delete (navigator as any).platform;
  delete (navigator as any).userAgent;
  mac = false;
});

// ---------------------------------------------------------------- contract units

describe('ipc', () => {
  it('call resolves with the command result', async () => {
    mockCommands({ workspace_recent: () => ['/a', '/b'] });
    await expect(ipc.call('workspace_recent', {})).resolves.toEqual(['/a', '/b']);
  });

  it('call throws IpcError carrying code, message and detail', async () => {
    mockCommands({
      workspace_open: () => {
        throw { code: 'workspace.not_found', message: 'nope', detail: { path: '/nope' } };
      },
    });
    const err = await ipc.call('workspace_open', { path: '/nope' }).catch((e: unknown) => e);
    expect(err).toBeInstanceOf(IpcError);
    expect(err).toMatchObject({ code: 'workspace.not_found', message: 'nope', detail: { path: '/nope' } });
  });

  it('listen delivers events until unlistened', async () => {
    mockCommands({});
    const got: unknown[] = [];
    const unlisten = await ipc.listen('response://t1', (e: unknown) => got.push(e));
    await emitEvent('response://t1', 'marker-1');
    await waitFor(() => expect(got).toHaveLength(1));
    expect(JSON.stringify(got[0])).toContain('marker-1');
    unlisten();
    await emitEvent('response://t1', 'marker-2');
    await new Promise((r) => setTimeout(r, 20));
    expect(got).toHaveLength(1);
  });
});

describe('i18n runtime', () => {
  afterEach(() => setLang('en'));

  it('t renders Fluent messages of the current language with args, without bidi isolation', () => {
    setLang('en');
    expect(t('http-timeout', { ms: '5000' })).toBe(tr('en', 'http-timeout', { ms: '5000' }));
    setLang('vi');
    expect(get(lang)).toBe('vi');
    expect(t('http-timeout', { ms: '5000' })).toBe(tr('vi', 'http-timeout', { ms: '5000' }));
    expect(t('http-timeout', { ms: '5000' })).not.toMatch(/[\u2068\u2069]/);
  });

  it('a key missing in vi falls back to en (AC-17.d)', () => {
    const realGet = FluentBundle.prototype.getMessage;
    const realHas = FluentBundle.prototype.hasMessage;
    const missing = (b: FluentBundle, id: string) => b.locales[0].startsWith('vi') && id === 'status-env-none';
    vi.spyOn(FluentBundle.prototype, 'getMessage').mockImplementation(function (this: FluentBundle, id: string) {
      return missing(this, id) ? undefined : realGet.call(this, id);
    });
    vi.spyOn(FluentBundle.prototype, 'hasMessage').mockImplementation(function (this: FluentBundle, id: string) {
      return missing(this, id) ? false : realHas.call(this, id);
    });
    setLang('vi');
    expect(t('status-env-none')).toBe(tr('en', 'status-env-none'));
    expect(t('status-env-none')).not.toBe('');
  });

  it('a key missing everywhere renders the key itself, never empty (AC-17.d)', () => {
    setLang('vi');
    expect(t('no-such-key-anywhere')).toBe('no-such-key-anywhere');
    setLang('en');
    expect(t('no-such-key-anywhere')).toBe('no-such-key-anywhere');
  });
});

describe('format via Intl (AC-17.e)', () => {
  afterEach(() => setLang('en'));

  it('size follows the selected language', () => {
    setLang('en');
    expect(formatSize(1536)).toBe('1.5 KB');
    setLang('vi');
    expect(formatSize(1536)).toBe('1,5 KB');
  });

  it('duration is in milliseconds', () => {
    setLang('en');
    expect(formatDuration(120)).toBe('120 ms');
  });

  it('date follows the selected language', () => {
    setLang('en');
    const en = formatDate(1700000000);
    setLang('vi');
    const vi = formatDate(1700000000);
    expect(en).not.toBe('');
    expect(vi).not.toBe('');
    expect(vi).not.toBe(en);
  });
});

describe('fold', () => {
  it('strips diacritics and lowercases', () => {
    expect(fold('Đăng nhập')).toBe('dang nhap');
  });

  it('filter Đ matches names starting with d or D (AC-03.g)', () => {
    const q = fold('Đ');
    expect(fold('Delete').startsWith(q)).toBe(true);
    expect(fold('dang').startsWith(q)).toBe(true);
    expect(fold('Đăng nhập').startsWith(q)).toBe(true);
    expect(fold('List users').startsWith(q)).toBe(false);
  });
});

// ---------------------------------------------------------------- app shell

describe('startup', () => {
  it('the main window bootstraps and opens recent[0] (then its tabs) while app_info → settings_get load the theme', async () => {
    const order: string[] = [];
    const base = world();
    const traced: Handlers = {};
    for (const [name, fn] of Object.entries(base) as [CommandName, (a: any) => unknown][]) {
      traced[name] = (a: any) => {
        order.push(name);
        return fn(a);
      };
    }
    cleanup();
    tabs.restore([], null);
    settings.reset();
    mockCommands(traced);
    mockWindows('main');
    render(App);
    await waitFor(() => expect(order).toContain('workspace_local_get'));
    const at = (c: string) => order.indexOf(c);
    expect(at('app_info')).toBeLessThan(at('settings_get'));
    expect(at('window_bootstrap')).toBeGreaterThanOrEqual(0);
    expect(at('window_bootstrap')).toBeLessThan(at('workspace_open'));
    expect(at('workspace_open')).toBeLessThan(at('workspace_local_get'));
    expect(arg(calls('workspace_open')[0], 'path')).toBe('/w');
  });

  it('does not open a workspace when there is no recent one', async () => {
    await boot({ settings: userSettings({ recent_workspaces: [] }) });
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('workspace_open')).toHaveLength(0);
  });
});

describe('language (AC-17.a, AC-17.b)', () => {
  afterEach(() => setLang('en'));

  it('system locale vi-VN with language None renders Vietnamese', async () => {
    expect(tr('vi', 'status-env-none')).not.toBe(tr('en', 'status-env-none'));
    await boot({ settings: userSettings({ language: null }), info: { system_locale: 'vi-VN' } });
    await waitFor(() => expect(one('status-env')?.querySelector('.face')?.textContent?.trim()).toBe(tr('vi', 'status-env-none')));
    expect(get(lang)).toBe('vi');
  });

  it('switching to English in settings re-renders at once without reloading', async () => {
    await boot({ settings: userSettings({ language: 'vi' }) });
    await waitFor(() => expect(one('status-env')?.querySelector('.face')?.textContent?.trim()).toBe(tr('vi', 'status-env-none')));
    const bootCalls = calls('app_info').length;
    await settings.update(() => userSettings({ language: 'en' }));
    await waitFor(() => expect(one('status-env')?.querySelector('.face')?.textContent?.trim()).toBe(tr('en', 'status-env-none')));
    expect(arg(last('settings_set'), 'settings').language).toBe('en');
    expect(calls('app_info')).toHaveLength(bootCalls);
  });
});

describe('theme, font, zoom (AC-14.f)', () => {
  it('Light / Dark set data-theme on <html>', async () => {
    await boot({ settings: userSettings({ theme: 'Dark' }) });
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('dark'));
    await boot({ settings: userSettings({ theme: 'Light' }) });
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('light'));
  });

  it('System follows prefers-color-scheme', async () => {
    stubColorScheme(true);
    await boot({ settings: userSettings({ theme: 'System' }) });
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('dark'));
    stubColorScheme(false);
    await boot({ settings: userSettings({ theme: 'System' }) });
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('light'));
  });

  it('font, font size and zoom set CSS variables', async () => {
    const vars = ['--editor-font', '--editor-font-size', '--ui-zoom'];
    const style = document.documentElement.style;
    await boot({ settings: userSettings({ editor_font: 'Fira Code', editor_font_size: 13, ui_zoom_pct: 100 }) });
    await waitFor(() => expect(style.getPropertyValue('--editor-font')).toContain('Fira Code'));
    const before = vars.map((v) => style.getPropertyValue(v));
    for (const value of before) expect(value.trim()).not.toBe('');
    await boot({ settings: userSettings({ editor_font: 'JetBrains Mono', editor_font_size: 15, ui_zoom_pct: 125 }) });
    await waitFor(() => expect(style.getPropertyValue('--editor-font')).toContain('JetBrains Mono'));
    const after = vars.map((v) => style.getPropertyValue(v));
    vars.forEach((_, i) => expect(after[i]).not.toBe(before[i]));
  });
});

describe('shortcuts (AC-14.a, AC-14.c, AC-14.d, AC-14.g, AC-14.h)', () => {
  it('Mod+Enter sends, Mod+S saves, Mod+N creates a request', async () => {
    await boot();
    await openTab();
    press('Enter', { mod: true });
    await waitFor(() => expect(calls('request_send').length).toBeGreaterThan(0));
    expect(arg(last('request_send'), 'id')).toBe(REQ);
    press('s', { mod: true, code: 'KeyS' });
    await waitFor(() => expect(calls('request_save').length).toBeGreaterThan(0));
    expect(arg(last('request_save'), 'id')).toBe(REQ);
    press('n', { mod: true, code: 'KeyN' });
    await waitFor(() => expect(calls('item_create').length).toBeGreaterThan(0));
  });

  it('Mod+L focuses the URL bar', async () => {
    await boot();
    await openTab();
    (document.activeElement as HTMLElement | null)?.blur();
    press('l', { mod: true, code: 'KeyL' });
    await waitFor(() => {
      const el = document.activeElement as HTMLElement | null;
      expect(el && el !== document.body).toBe(true);
      const editable = el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el?.isContentEditable;
      expect(editable).toBe(true);
      const text = el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement ? el.value : el?.textContent;
      expect(text).toContain('https://api.x/users');
    });
  });

  it('Esc while sending cancels; the tab response becomes Cancelled without an error card', async () => {
    await boot();
    await openTab();
    press('Enter', { mod: true });
    await waitFor(() => expect(calls('request_send').length).toBeGreaterThan(0));
    const tab = arg(last('request_send'), 'tab_id');
    const started: ResponseEvent = 'Started';
    const cancelled: ResponseEvent = 'Cancelled';
    await emitEvent(`response://${tab}`, started);
    await new Promise((r) => setTimeout(r, 10));
    const sending = JSON.stringify(get(responses));
    press('Escape');
    await waitFor(() => expect(calls('request_cancel').length).toBeGreaterThan(0));
    expect(arg(last('request_cancel'), 'tab_id')).toBe(tab);
    await emitEvent(`response://${tab}`, cancelled);
    await waitFor(() => {
      const now = JSON.stringify(get(responses));
      expect(now).not.toBe(sending);
      expect(now).toMatch(/cancel/i);
    });
    expect(document.querySelectorAll('[data-testid="error-card"]')).toHaveLength(0);
  });

  it('while a modal is open only Esc acts', async () => {
    await boot();
    await openTab();
    press('?', { code: 'Slash', shift: true });
    await waitFor(() => expect(openModals().length).toBeGreaterThan(0));
    const orientation = one('split-pane')?.dataset.orientation;
    press('Enter', { mod: true });
    press('b', { mod: true, code: 'KeyB' });
    press('l', { mod: true, alt: true, code: 'KeyL' });
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('request_send')).toHaveLength(0);
    expect(shown(one('sidebar'))).toBe(true);
    expect(one('split-pane')?.dataset.orientation).toBe(orientation);
    press('Escape');
    await waitFor(() => expect(openModals()).toHaveLength(0));
  });

  it('on mac Mod is Cmd (metaKey), not Ctrl', async () => {
    setPlatform('MacIntel');
    await boot();
    await openTab();
    press('Enter', { ctrl: true, meta: false });
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('request_send')).toHaveLength(0);
    press('Enter', { ctrl: false, meta: true });
    await waitFor(() => expect(calls('request_send').length).toBeGreaterThan(0));
  });

  it('elsewhere Mod is Ctrl, not Cmd', async () => {
    setPlatform('Win32');
    await boot();
    await openTab();
    press('Enter', { ctrl: false, meta: true });
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('request_send')).toHaveLength(0);
    press('Enter', { ctrl: true, meta: false });
    await waitFor(() => expect(calls('request_send').length).toBeGreaterThan(0));
  });
});

describe('error card (AC-17.c)', () => {
  afterEach(() => setLang('en'));

  async function timeoutToast(language: string) {
    await boot({ settings: userSettings({ language }) });
    // Errors are translated by `code` + args; `ErrorInfo.detail` holds the message arguments.
    const error = { code: 'http.timeout', message: 'timed out', detail: { ms: '5000' } };
    notify.error(error);
    const toast = await waitFor(() => {
      const all = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="error-card"][data-code="http.timeout"]'));
      if (all.length === 0) throw new Error('error card http.timeout not shown');
      return all[all.length - 1];
    });
    expect(toast.textContent).toContain(tr(language, 'http-timeout', error.detail));
    expect(toast.textContent).toContain(t('http-timeout', error.detail));
    const details = toast.querySelector<HTMLElement>('[data-testid="error-card-details"]');
    expect(details).not.toBeNull();
    await fireEvent.click(details!);
    await waitFor(() => expect(toast.textContent).toContain('http.timeout'));
  }

  it('shows the en sentence with args and the code in details', async () => {
    await timeoutToast('en');
  });

  it('shows the vi sentence with args and the code in details', async () => {
    await timeoutToast('vi');
  });
});

// ---------------------------------------------------------------- native shell

const root = () => document.documentElement;
const inlineVar = (name: string) => root().style.getPropertyValue(name).trim();
const rgba = (r: number, g: number, b: number, a = 1) => ({ r, g, b, a });

function macInfo(accent = rgba(255, 45, 85), focus_ring = rgba(10, 132, 255)) {
  return { platform: 'macos', appearance: { accent, focus_ring } };
}

const pause = (ms = 30) => new Promise((r) => setTimeout(r, ms));

interface ShowSnapshot {
  theme: string | undefined;
  classes: string[];
  accent: string;
  ready: boolean;
}

/** A `show` handler recording the state of `<html>` at the moment the window is shown. */
function recordShows(): { shows: ShowSnapshot[]; handlers: Handlers } {
  const shows: ShowSnapshot[] = [];
  const show = () => {
    shows.push({
      theme: root().dataset.theme,
      classes: Array.from(root().classList),
      accent: inlineVar('--accent'),
      ready: root().hasAttribute('data-theme-ready'),
    });
    return null;
  };
  return { shows, handlers: { [SHOW]: show } as Handlers };
}

// Vitest drops component CSS, so every component's stylesheet (plus base.css) is compiled here and
// matched against the live DOM the way the browser cascade applies it. A scoped stylesheet is tied to
// the mounted scope class whose elements it matches best, so no test assumes which file styles what.

const COMPONENT_SOURCES = import.meta.glob('/src/**/*.svelte', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const SCOPE = 'svelte-cascadescope';

interface CssRule {
  selector: string;
  decls: [string, string][];
}

function cssRules(css: string): CssRule[] {
  const rules: CssRule[] = [];
  for (const m of css.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const decls = m[2]
      .split(';')
      .map((d) => d.split(/:(.*)/s))
      .filter((p) => p.length > 1)
      .map(([p, v]) => [p.trim().toLowerCase(), v.trim()] as [string, string]);
    rules.push({ selector: m[1].trim(), decls });
  }
  return rules;
}

let sheetsCache: { global: CssRule[]; scoped: CssRule[][] } | null = null;

/** Unscoped rules (base.css and `:global`) and each component's scoped rules, with a placeholder scope. */
function sheets(): { global: CssRule[]; scoped: CssRule[][] } {
  if (sheetsCache) return sheetsCache;
  const global = cssRules(baseCss);
  const scoped: CssRule[][] = [];
  for (const [file, src] of Object.entries(COMPONENT_SOURCES)) {
    const css = compile(src, { filename: file.split('/').pop(), css: 'external', cssHash: () => SCOPE }).css?.code ?? '';
    const rules = cssRules(css);
    global.push(...rules.filter((r) => !r.selector.includes(SCOPE)));
    scoped.push(rules.filter((r) => r.selector.includes(SCOPE)));
  }
  sheetsCache = { global, scoped };
  return sheetsCache;
}

function matchesSelector(el: Element, selector: string): boolean {
  try {
    return el.matches(selector);
  } catch {
    return false;
  }
}

/** Backgrounds the component layer (`components.css`) gives `el`. */
function kitBackground(el: Element): string[] {
  return cssRules(componentsCss)
    .filter((r) => matchesSelector(el, r.selector))
    .flatMap((r) => r.decls)
    .filter(([p]) => p === 'background' || p === 'background-color')
    .map(([, v]) => v);
}

/** Reads the cascade of the DOM as it is now (scope ownership is memoised per reader). */
function cascade() {
  const owners = new Map<string, CssRule[]>();

  function rulesOf(scope: string): CssRule[] {
    let found = owners.get(scope);
    if (found) return found;
    const marked = Array.from(document.getElementsByClassName(scope));
    let best = 0;
    found = [];
    for (const rules of sheets().scoped) {
      const local = rules.map((r) => ({ selector: r.selector.replaceAll(SCOPE, scope), decls: r.decls }));
      const hits = marked.filter((el) => local.some((r) => matchesSelector(el, r.selector))).length;
      if (hits > best) {
        best = hits;
        found = local;
      }
    }
    owners.set(scope, found);
    return found;
  }

  /** Declarations the app's stylesheets and the inline style apply to `el`. */
  function declsOn(el: Element): [string, string][] {
    const rules = [
      ...sheets().global,
      ...Array.from(el.classList)
        .filter((c) => c.startsWith('svelte-'))
        .flatMap(rulesOf),
    ];
    const out = rules.filter((r) => matchesSelector(el, r.selector)).flatMap((r) => r.decls);
    const inline = el.getAttribute('style');
    if (inline) out.push(...cssRules(`x{${inline}}`)[0].decls);
    return out;
  }

  function backgroundOf(el: Element): string[] {
    return declsOn(el)
      .filter(([p]) => p === 'background' || p === 'background-color')
      .map(([, v]) => v);
  }

  /** The background painted behind `el`: its own, or the closest ancestor's. */
  function paintedBehind(el: Element | null): string {
    for (let e = el; e; e = e.parentElement) {
      const bg = backgroundOf(e);
      if (bg.length > 0) return bg.join(' ');
    }
    return '';
  }

  return { declsOn, backgroundOf, paintedBehind };
}

describe('editor font, size and zoom on <html>', () => {
  it('writes the exact size, zoom and font family', async () => {
    await boot({ settings: userSettings({ editor_font: 'JetBrains Mono', editor_font_size: 15, ui_zoom_pct: 110 }) });
    await waitFor(() => expect(inlineVar('--editor-font-size')).toBe('15px'));
    expect(inlineVar('--ui-zoom')).toBe('1.1');
    expect(inlineVar('--editor-font').startsWith('"JetBrains Mono"')).toBe(true);
  });

  it('without a chosen font uses the mono token, with one falls back to it', async () => {
    await boot({ settings: userSettings({ editor_font: null }) });
    await waitFor(() => expect(inlineVar('--editor-font-size')).not.toBe(''));
    expect(inlineVar('--editor-font')).toBe('var(--mono)');
    await boot({ settings: userSettings({ editor_font: 'JetBrains Mono' }) });
    await waitFor(() => expect(inlineVar('--editor-font')).toContain('JetBrains Mono'));
    expect(inlineVar('--editor-font')).toBe('"JetBrains Mono", var(--mono)');
  });
});

describe('platform and system accent on <html>', () => {
  it('on macOS <html> gets platform-macos', async () => {
    await boot({ info: macInfo() });
    await waitFor(() => expect(root().classList.contains('platform-macos')).toBe(true));
  });

  it('the system accent becomes the inline accent and, at 3:1 on the background, the focus ring at the theme ring opacity', async () => {
    await boot({ info: macInfo(rgba(255, 45, 85), rgba(10, 132, 255)) });
    await waitFor(() => expect(inlineVar('--accent')).toBe('rgb(255 45 85 / 1)'));
    expect(inlineVar('--focus')).toBe('rgba(255, 45, 85, 0.38)');
  });

  it('an accent change event updates the tokens without reloading', async () => {
    await boot({ info: macInfo() });
    await waitFor(() => expect(inlineVar('--accent')).toBe('rgb(255 45 85 / 1)'));
    const chrome = one('window');
    expect(chrome).not.toBeNull();
    const infoCalls = calls('app_info').length;
    await emitEvent('appearance://changed', { accent: rgba(52, 199, 89), focus_ring: rgba(0, 122, 255, 0.5) });
    await waitFor(() => expect(inlineVar('--accent')).toBe('rgb(52 199 89 / 1)'));
    // The green accent falls below 3:1 on the light background, so the theme focus ring stays.
    expect(inlineVar('--focus')).toBe('');
    expect(calls('app_info')).toHaveLength(infoCalls);
    expect(chrome!.isConnected).toBe(true);
  });

  it('Windows without appearance keeps the token defaults', async () => {
    await boot({ info: { platform: 'windows', appearance: null } });
    await waitFor(() => expect(root().classList.contains('platform-windows')).toBe(true));
    expect(root().classList.contains('platform-macos')).toBe(false);
    expect(inlineVar('--accent')).toBe('');
    expect(inlineVar('--focus')).toBe('');
  });

  it('app_info without a platform never turns on the macOS look', async () => {
    await boot({ info: { platform: undefined, appearance: undefined } });
    await waitFor(() => expect(one('window')).not.toBeNull());
    expect(root().classList.contains('platform-macos')).toBe(false);
  });
});

describe('macOS overlay title bar and drag region', () => {
  it('on macOS the toolbar and the sidebar head are the window drag region, with no titlebar strip', async () => {
    await boot({ info: macInfo() });
    const bar = await waitFor(() => {
      const el = one('toolbar');
      if (!el) throw new Error('no toolbar');
      return el;
    });
    expect(bar.hasAttribute('data-tauri-drag-region')).toBe(true);
    expect(one('sidebar-toggle')!.closest('.side-top')!.hasAttribute('data-tauri-drag-region')).toBe(true);
    expect(one('titlebar')).toBeNull();
  });

  it('no control carries the drag region itself', async () => {
    await boot({ info: macInfo() });
    await openTab();
    await waitFor(() => expect(document.querySelectorAll('[data-tauri-drag-region]').length).toBeGreaterThan(0));
    const controls = Array.from(
      document.querySelectorAll<HTMLElement>(
        'button, input, select, [role="tab"], [data-testid="tab"], [data-testid="sidebar-filter"]',
      ),
    );
    expect(controls.length).toBeGreaterThan(0);
    // A drag region only drags from itself: controls inside it (toolbar buttons) keep their clicks.
    const dragging = controls.filter((el) => el.hasAttribute('data-tauri-drag-region')).map((el) => el.outerHTML.slice(0, 80));
    expect(dragging).toEqual([]);
  });

  it('Windows and Linux have no titlebar either', async () => {
    for (const platform of ['windows', 'linux']) {
      await boot({ info: { platform, appearance: null } });
      await waitFor(() => expect(one('window')).not.toBeNull());
      expect(one('titlebar'), platform).toBeNull();
    }
  });

  it('with the sidebar hidden, the toolbar leaves the traffic-light inset on macOS only', async () => {
    const hidden = userSettings({ layout: { ...userSettings().layout, sidebar_visible: false } });
    const inset = async () => {
      const bar = await waitFor(() => {
        const el = one('toolbar');
        if (!el) throw new Error('no toolbar');
        return el;
      });
      return cascade()
        .declsOn(bar)
        .map(([, v]) => v)
        .join(' ');
    };
    await boot({ info: macInfo(), settings: hidden });
    await waitFor(() => expect(one('sidebar')).toBeNull());
    // Wait on the cheap platform class, then read the cascade once: rebuilding it on every poll is slow.
    await waitFor(() => expect(root().classList.contains('platform-macos')).toBe(true));
    expect(await inset()).toContain('var(--w-traffic)');
    await boot({ info: { platform: 'linux', appearance: null }, settings: hidden });
    await waitFor(() => expect(one('sidebar')).toBeNull());
    await waitFor(() => expect(root().classList.contains('platform-linux')).toBe(true));
    expect(await inset()).not.toContain('var(--w-traffic)');
    // Two boots plus two full cascade reads: about 1 s locally, about 6 s on the Windows CI runner.
  }, 30_000);
});

describe('app, sidebar and pane surfaces', () => {
  it('html and body paint the app background', async () => {
    await boot();
    const css = cascade();
    for (const el of [document.documentElement, document.body]) {
      const backgrounds = css.backgroundOf(el);
      expect(backgrounds.length, el.tagName).toBeGreaterThan(0);
      for (const value of backgrounds) expect(value, el.tagName).toContain('var(--bg-app)');
    }
  });

  it('the window, sidebar, content area and panes paint their surface tokens', async () => {
    await boot();
    await openTab();
    await waitFor(() => expect(one('response-viewer')).not.toBeNull());
    const chrome = one('window');
    expect(chrome).not.toBeNull();
    const css = cascade();
    expect(css.paintedBehind(chrome)).toContain('var(--bg-app)');
    // The sidebar and the content area take their surfaces from the component layer.
    expect(kitBackground(one('sidebar')!)).toContain('var(--bg-sidebar)');
    // The content area is the window surface; the panes in it paint it or their own second surface.
    expect(kitBackground(one('toolbar')!.parentElement!)).toContain('var(--bg)');
    const painted = (el: Element | null): string => {
      for (let e = el; e; e = e.parentElement) {
        const bg = [...css.backgroundOf(e), ...kitBackground(e)];
        if (bg.length > 0) return bg.join(' ');
      }
      return '';
    };
    for (const id of ['request-editor', 'response-viewer']) {
      expect(painted(one(id)), id).toMatch(/var\(--bg(-2)?\)/);
    }
  });
});

describe('flash-free start: theme before paint, window shown after first paint', () => {
  it('a dark theme on a light system shows the window exactly once', async () => {
    stubColorScheme(false);
    const { shows, handlers } = recordShows();
    await boot({ settings: userSettings({ theme: 'Dark' }), handlers });
    await waitFor(() => expect(calls(SHOW)).toHaveLength(1));
    await pause();
    expect(calls(SHOW)).toHaveLength(1);
    expect(shows).toHaveLength(1);
  });

  it('when shown, <html> already has the theme, the platform class and the accent', async () => {
    stubColorScheme(false);
    const { shows, handlers } = recordShows();
    await boot({ settings: userSettings({ theme: 'Dark' }), info: macInfo(), handlers });
    await waitFor(() => expect(shows).toHaveLength(1));
    expect(shows[0].theme).toBe('dark');
    expect(shows[0].classes).toContain('platform-macos');
    expect(shows[0].accent).toBe('rgb(255 45 85 / 1)');
  });

  it('when shown on another platform, <html> already has its platform class', async () => {
    const { shows, handlers } = recordShows();
    await boot({ info: { platform: 'linux', appearance: null }, handlers });
    await waitFor(() => expect(shows).toHaveLength(1));
    expect(shows[0].classes).toContain('platform-linux');
  });

  it('data-theme-ready appears only after the window is shown', async () => {
    const { shows, handlers } = recordShows();
    await boot({ handlers });
    await waitFor(() => expect(shows).toHaveLength(1));
    expect(shows[0].ready).toBe(false);
    await waitFor(() => expect(root().hasAttribute('data-theme-ready')).toBe(true));
  });

  it('switching Light to Dark in settings re-themes without showing the window again', async () => {
    await boot({ settings: userSettings({ theme: 'Light' }) });
    await waitFor(() => expect(calls(SHOW)).toHaveLength(1));
    await settings.update(() => userSettings({ theme: 'Dark' }));
    await waitFor(() => expect(root().dataset.theme).toBe('dark'));
    await pause();
    expect(calls(SHOW)).toHaveLength(1);
  });

  it('settings that fail to load still show the window once, with an error card', async () => {
    await boot({
      settings: userSettings({ recent_workspaces: [] }),
      handlers: {
        settings_get: () => {
          throw { code: 'engine.internal', message: 'settings unreadable', detail: {} };
        },
      },
    });
    await waitFor(() => expect(calls(SHOW)).toHaveLength(1));
    await waitFor(() => expect(document.querySelectorAll('[data-testid="error-card"]').length).toBeGreaterThan(0));
    await pause();
    expect(calls(SHOW)).toHaveLength(1);
  });

  it('a failing show leaves the app rendered and raises no error card', async () => {
    await boot({
      handlers: {
        [SHOW]: () => {
          throw { code: 'engine.internal', message: 'no window', detail: {} };
        },
      } as Handlers,
    });
    await waitFor(() => expect(calls(SHOW)).toHaveLength(1));
    await pause();
    expect(one('window')).not.toBeNull();
    expect(document.querySelectorAll('[data-testid="error-card"]')).toHaveLength(0);
  });
});
