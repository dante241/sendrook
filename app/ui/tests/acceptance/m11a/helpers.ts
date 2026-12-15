// Helpers of the themes and templates acceptance files. They give the "Fixture GUI" data as mocked IPC:
// the `extensions` screen has the themes Sendrook Default and Nord with Default in use, plus the request
// template Paginated GET and the snippet Tenant headers of workspace Shop. They also give the theme files
// Frost and Nord as `ActiveTheme` values. Other helpers render the Extensions window at
// `?view=extensions`, boot the main window over the shared harness with template commands, and send the
// backend events `themes://changed`, `templates://changed` and `extensions://select`. The new store, the
// window and the menu bridge load when a test runs, so these files list before they exist. Lookups use
// `data-testid`, role and Fluent text only.

import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { expect } from 'vitest';
import type { Component } from 'svelte';
import type { CommandId } from '../../../src/lib/commands';
import { setLang } from '../../../src/lib/i18n';
import { calls, emitEvent } from '../../../src/test/ipc-mock';
import { ID, WINDOW_LABEL, appInfo, boot, bootWorkspace, errorInfo, kv, menuItems, request, tr, userSettings, type Json, type MenuItem, type RecordedMenu, type World } from '../harness';
import { all, find, one, settle, text, textNodes } from '../m9a/helpers';

export { ID, WINDOW_LABEL, all, emitEvent, errorInfo, find, kv, one, request, settle, text, textNodes, tr, type Json };

type Handler = (args: Json) => unknown;

/** Arguments of every call of `cmd` since the last mock, oldest first. */
export function callsOf(cmd: string): Json[] {
  return calls(cmd as never) as Json[];
}

/** A command id the catalog does not know yet (the cast keeps this file compiling until it does). */
export function commandId(id: string): CommandId {
  return id as string as CommandId;
}

// ---------------------------------------------------------------- themes

export const DEFAULT_ID = 'builtin:sendrook-default';
export const NORD_ID = 'builtin:nord';
export const FROST_ID = 'file:frost';
export const FROST_FILE = 'frost.sendrook-theme.json';

/** Every colour key a theme may set, in contract order; inline on `<html>` as `--<key>`. */
export const THEME_COLOR_KEYS = [
  'bg', 'bg-2', 'bg-3', 'bg-sheet', 'bg-elev', 'bg-sidebar', 'bg-toolbar', 'bg-menu', 'card',
  'fg', 'fg-2', 'fg-3', 'fg-ph', 'sep', 'accent', 'link', 'ok', 'warn', 'err',
  'm-get', 'm-post', 'm-put', 'm-patch', 'm-del', 'm-other', 'c-key', 'c-str', 'c-num', 'c-kw', 'c-dim',
];

/** Every inline name a theme may write: its colours plus the two font stacks. */
export const THEME_INLINE = [...THEME_COLOR_KEYS.map((k) => `--${k}`), '--theme-font', '--theme-mono'];

export function themeInfo(id: string, name: string, source: Json, light: boolean, dark: boolean, swatch: Json, author: string | null = null): Json {
  return { id, name, author, source, light, dark, swatch };
}

export function variant(colors: Record<string, string>, fonts: Json = {}): Json {
  return { colors, fonts };
}

export function themeDef(name: string, light: Json | null, dark: Json | null, author: string | null = null): Json {
  const def: Json = { schema: 'sendrook.theme/1', name };
  if (author !== null) def.author = author;
  if (light) def.light = light;
  if (dark) def.dark = dark;
  return def;
}

export function activeTheme(info: Json, def: Json, forced: 'Light' | 'Dark' | null = null): Json {
  return { info, def, forced };
}

export const DEFAULT_INFO = themeInfo(DEFAULT_ID, 'Sendrook Default', { type: 'builtin' }, true, true, { side: '#e6e6ea', main: '#ffffff' });
export const NORD_INFO = themeInfo(NORD_ID, 'Nord', { type: 'builtin' }, false, true, { side: '#3B4252', main: '#2E3440' });
export const FROST_INFO = themeInfo(FROST_ID, 'Frost', { type: 'file', file: FROST_FILE }, true, true, { side: '#e2e8f0', main: '#f8fafc' }, 'Ada');

/** F1 after parsing: hex in lower case, fonts in order. */
export const FROST_DEF = themeDef(
  'Frost',
  variant({ accent: '#0369a1', bg: '#f8fafc', 'bg-sidebar': '#e2e8f0', fg: '#0f172a' }, { ui: ['Inter', 'Helvetica Neue'], mono: ['JetBrains Mono'] }),
  variant({ accent: '#38bdf8', bg: '#0f172a', fg: '#e2e8f0' }),
  'Ada',
);
export const NORD_DEF = themeDef('Nord', null, variant({ accent: '#88c0d0', bg: '#2e3440', 'bg-2': '#3b4252', 'bg-sidebar': '#3b4252', fg: '#eceff4' }));
export const DEFAULT_DEF = themeDef('Sendrook Default', variant({}), variant({}));

export const DEFAULT_ACTIVE = activeTheme(DEFAULT_INFO, DEFAULT_DEF, null);
export const NORD_ACTIVE = activeTheme(NORD_INFO, NORD_DEF, 'Dark');
export const FROST_ACTIVE = activeTheme(FROST_INFO, FROST_DEF, null);

export function diagnostic(code: string, args: Record<string, string> = {}): Json {
  return { code, args, message: `${code} message` };
}

export function catalog(themes: Json[] = [DEFAULT_INFO, NORD_INFO], active: Json = DEFAULT_ACTIVE, warnings: Json[] = []): Json {
  return { themes, active, warnings };
}

/** The catalog of the fixture GUI with Frost installed after the built-ins. */
export function withFrost(active: Json = DEFAULT_ACTIVE): Json {
  return catalog([DEFAULT_INFO, NORD_INFO, FROST_INFO], active);
}

export function preview(patch: Json = {}): Json {
  return { info: FROST_INFO, def: FROST_DEF, warnings: [], replaces: null, ...patch };
}

// ---------------------------------------------------------------- templates

export const PAGINATED = 'templates/paginated-get.req.yaml';
export const TENANT = 'templates/tenant-headers.snippet.yaml';
export const JSON_BODY = 'templates/json-body.snippet.yaml';
export const BROKEN = 'templates/broken.req.yaml';
export const PAGINATED_URL = '{{baseUrl}}/items?page={{page}}&per_page=50';

export function templateInfo(path: string, name: string, kind: 'request' | 'snippet', patch: Json = {}): Json {
  return { path, name, kind, method: null, url: null, request_kind: null, headers: 0, has_body: false, description: null, ...patch };
}

export const PAGINATED_INFO = templateInfo(PAGINATED, 'Paginated GET', 'request', { method: 'GET', url: PAGINATED_URL, request_kind: 'http', headers: 1 });
export const TENANT_INFO = templateInfo(TENANT, 'Tenant headers', 'snippet', { headers: 2, description: 'Headers every tenant call needs' });
export const JSON_BODY_INFO = templateInfo(JSON_BODY, 'JSON body', 'snippet', { has_body: true });

export const JSON_BODY_TEXT = '{\n  "page": 1\n}\n';

export function templateList(items: Json[] = [PAGINATED_INFO, TENANT_INFO], warnings: Json[] = [], workspace: string | null = 'Shop'): Json {
  return { workspace, items, warnings };
}

/** `TemplateContent` of every fixture template, by path. */
export function templateContents(): Record<string, Json> {
  return {
    [PAGINATED]: {
      kind: 'request',
      request: request('01HXACCEPTM11A00000000PAGE', 'Paginated GET', 'GET', '{{baseUrl}}/items', {
        params: [kv('page', '{{page}}'), kv('per_page', '50')],
        headers: [kv('Accept', 'application/json')],
      }),
    },
    [TENANT]: {
      kind: 'snippet',
      snippet: { name: 'Tenant headers', description: 'Headers every tenant call needs', headers: [kv('X-Tenant', '{{tenant}}'), kv('x-request-source', 'sendrook')], body: null },
    },
    [JSON_BODY]: { kind: 'snippet', snippet: { name: 'JSON body', description: null, headers: [], body: JSON_BODY_TEXT } },
  };
}

export function saved(info: Json, warnings: Json[] = []): Json {
  return { info, warnings };
}

// ---------------------------------------------------------------- fake backend

/** Mutable state behind the theme and template commands; tests change it before or while a window runs. */
export interface Backend {
  catalog: Json;
  templates: Json;
  contents: Record<string, Json>;
  settings: Json;
  revision: number;
  /** Path the open dialog returns (`null` = cancelled). */
  openPath: string | null;
  /** Path the save dialog returns (`null` = cancelled). */
  savePath: string | null;
  preview: Json;
}

export const backend: Backend = fresh();

function fresh(): Backend {
  return {
    catalog: catalog(),
    templates: templateList(),
    contents: templateContents(),
    settings: userSettings({ onboarding_seen: true }),
    revision: 0,
    openPath: `/in/${FROST_FILE}`,
    savePath: `/out/${FROST_FILE}`,
    preview: preview(),
  };
}

/** Puts the fixture GUI back (call before each open). */
export function resetBackend(patch: Partial<Backend> = {}): void {
  Object.assign(backend, fresh(), patch);
}

function infoOf(id: string): Json {
  const info = backend.catalog.themes.find((t: Json) => t.id === id);
  if (!info) throw errorInfo('color_theme.not_found', { id });
  return info;
}

function defOf(info: Json): Json {
  return info.id === NORD_ID ? NORD_DEF : info.id === FROST_ID ? FROST_DEF : info.id === DEFAULT_ID ? DEFAULT_DEF : themeDef(info.name, variant({}), variant({}));
}

/** Makes `id` the theme in use (as the engine resolves `color_theme`) and tells every window. */
function useTheme(id: string | null): void {
  const info = infoOf(id ?? DEFAULT_ID);
  const forced = info.light && info.dark ? null : info.dark ? 'Dark' : 'Light';
  backend.catalog = { ...backend.catalog, active: activeTheme(info, defOf(info), forced) };
}

function themesChangedSoon(): void {
  const next = backend.catalog;
  queueMicrotask(() => void emitEvent('themes://changed', next));
}

/** Theme, template, settings, dialog and window commands over `backend`. */
export function backendHandlers(): Record<string, Handler> {
  const snapshot = () => ({ settings: backend.settings, revision: backend.revision });
  return {
    settings_get: () => snapshot(),
    settings_set: (a) => {
      const before = backend.settings.color_theme ?? null;
      backend.settings = a.settings;
      backend.revision += 1;
      const next = snapshot();
      queueMicrotask(() => void emitEvent('settings://changed', next));
      if ((a.settings.color_theme ?? null) !== before) {
        useTheme(a.settings.color_theme ?? null);
        themesChangedSoon();
      }
      return next;
    },
    theme_list: () => backend.catalog,
    theme_preview: () => backend.preview,
    theme_install: () => {
      const info = backend.preview.info;
      if (!backend.catalog.themes.some((t: Json) => t.id === info.id)) backend.catalog = { ...backend.catalog, themes: [...backend.catalog.themes, info] };
      themesChangedSoon();
      return info;
    },
    theme_remove: (a) => {
      backend.catalog = { ...backend.catalog, themes: backend.catalog.themes.filter((t: Json) => t.id !== a.id) };
      themesChangedSoon();
      return { warnings: [], settings: null };
    },
    theme_export: () => null,
    template_list: () => backend.templates,
    template_read: (a) => {
      const c = backend.contents[a.path];
      if (!c) throw errorInfo('request_template.not_found', { path: a.path });
      return c;
    },
    template_rename: (a) => {
      const info = backend.templates.items.find((t: Json) => t.path === a.path);
      return { ...info, name: a.name };
    },
    template_delete: () => null,
    window_close: () => null,
    window_run_command: () => null,
    window_open_extensions: () => null,
    'plugin:dialog|open': () => backend.openPath,
    'plugin:dialog|save': () => backend.savePath,
  };
}

/** The `options` the last open (`kind` = `open`) or save dialog was shown with. */
export function dialogOptions(kind: 'open' | 'save'): Json {
  const c = callsOf(`plugin:dialog|${kind}`);
  return c[c.length - 1]?.options;
}

// ---------------------------------------------------------------- modules loaded at run time

const WINDOW = '../../../src/ExtensionsWindow.svelte';
const BRIDGE = '../../../src/lib/menu-bridge';
const LOOK = '../../../src/lib/styles/window-look';

/** `windowLook` of `lib/styles/window-look.ts` with the theme method of this phase. */
export interface WindowLook {
  appearance(next: Json | null): void;
  settings(s: Json | null): (() => void) | undefined;
  theme(active: Json | null): void;
}

export interface LookModule {
  windowLook(root: HTMLElement): WindowLook;
  THEMES_CHANGED: string;
}

export async function lookModule(): Promise<LookModule> {
  return (await import(/* @vite-ignore */ LOOK)) as LookModule;
}

/** A window entry component (`src/<file>`), resolved when a test runs. */
export async function entry(file: string): Promise<Component> {
  return ((await import(/* @vite-ignore */ `../../../src/${file}`)) as { default: Component }).default;
}

// ---------------------------------------------------------------- Extensions window

export interface ExtensionsOptions {
  lang?: 'en' | 'vi';
  /** `?item=` of the window URL. */
  item?: string;
  /** `AppInfo.color_theme`; defaults to the catalog's active theme. */
  active?: Json;
  /** Replacing / extra command handlers. */
  handlers?: Record<string, Handler>;
}

let stopBridge: (() => void) | null = null;

/**
 * Renders the Extensions window at `?view=extensions[&item=…]` over `backend` (reset it first) and waits
 * for its first `theme_list` and `template_list`.
 */
export async function openExtensions(opts: ExtensionsOptions = {}): Promise<void> {
  const lang = opts.lang ?? 'en';
  setLang(lang);
  backend.settings = { ...backend.settings, language: lang };
  const query = opts.item === undefined ? '' : `&item=${encodeURIComponent(opts.item)}`;
  window.history.replaceState(null, '', `/?view=extensions${query}`);
  const app = await entry('ExtensionsWindow.svelte');
  await boot(
    {
      label: 'extensions',
      windowKey: 'extensions',
      settings: backend.settings,
      info: appInfo({ platform: 'macos', color_theme: opts.active ?? backend.catalog.active }),
      handlers: { ...backendHandlers(), ...opts.handlers },
    },
    { app },
  );
  await find('extensions-window');
  await waitFor(() => expect(callsOf('theme_list').length).toBeGreaterThan(0));
  await waitFor(() => expect(callsOf('template_list').length).toBeGreaterThan(0));
}

/** Starts the Extensions window's menu bridge (stopped by `closeWindow`). */
export async function startExtensionsBridge(): Promise<void> {
  const mod = (await import(/* @vite-ignore */ BRIDGE)) as Record<string, unknown>;
  const start = mod.startExtensionsMenuBridge;
  if (typeof start !== 'function') throw new Error('lib/menu-bridge.ts has no startExtensionsMenuBridge');
  stopBridge = await (start as () => Promise<() => void>)();
}

/** Unmounts whatever window a test rendered (an `afterEach`). */
export async function closeWindow(): Promise<void> {
  stopBridge?.();
  stopBridge = null;
  cleanup();
  window.history.replaceState(null, '', '/');
  setLang('en');
  await settle(30);
}

/** A menu item clicked while window `label` is focused. */
export function menu(command: string, label = 'extensions'): Promise<void> {
  return emitEvent('menu://command', { command }, label);
}

// ---------------------------------------------------------------- events

/** `themes://changed` from the engine (every window hears it). */
export function themesChanged(next: Json): Promise<void> {
  return emitEvent('themes://changed', next);
}

/** `templates://changed` from the engine to window `label`. */
export function templatesChanged(paths: string[], label: string): Promise<void> {
  return emitEvent('templates://changed', { paths }, label);
}

/** `extensions://select` from the app to the Extensions window. */
export function extensionsSelect(item: string | null, workspace: string | null = 'Shop'): Promise<void> {
  return emitEvent('extensions://select', { item, workspace }, 'extensions');
}

// ---------------------------------------------------------------- Extensions DOM

/** Sidebar rows in order. */
export const extRows = (): HTMLElement[] => all('ext-row');

/** The sidebar row of `item` (`theme:<id>` / `template:<path>`). */
export async function extRow(item: string): Promise<HTMLElement> {
  return waitFor(() => {
    const r = extRows().find((x) => x.dataset.item === item);
    if (!r) throw new Error(`no ext-row ${item} in ${JSON.stringify(extRows().map((x) => x.dataset.item))}`);
    return r;
  });
}

/** `data-item` of every selected sidebar row. */
export const selectedItems = (): string[] => extRows().filter((r) => r.getAttribute('aria-selected') === 'true').map((r) => r.dataset.item ?? '');

/** Waits until exactly `item` is the selected row. */
export async function selected(item: string): Promise<void> {
  await waitFor(() => expect(selectedItems()).toEqual([item]));
}

/** Clicks the sidebar row of `item` and waits until it is selected. */
export async function choose(item: string): Promise<void> {
  await fireEvent.click(await extRow(item));
  await selected(item);
}

/** The `ext-swatch` of theme `id`. */
export function swatch(id: string): HTMLElement {
  const s = all('ext-swatch').find((x) => x.dataset.id === id);
  if (!s) throw new Error(`no ext-swatch ${id} in ${JSON.stringify(all('ext-swatch').map((x) => x.dataset.id))}`);
  return s;
}

/** The open alert dialog with test id `testid`. */
export async function alertOf(testid: string): Promise<HTMLElement> {
  return find(testid);
}

/** Answers an alert with its safe (cancel) button. */
export async function cancelAlert(alert: HTMLElement): Promise<void> {
  const b = alert.querySelector<HTMLElement>('[data-cancel]');
  if (!b) throw new Error('alert has no cancel button');
  await fireEvent.click(b);
}

/** Answers an alert with its first non-cancel button, or the button labelled `label`. */
export async function confirmAlert(alert: HTMLElement, label?: string): Promise<void> {
  const buttons = Array.from(alert.querySelectorAll<HTMLElement>('button'));
  const b = label ? buttons.find((x) => text(x) === label) : buttons.find((x) => !x.hasAttribute('data-cancel'));
  if (!b) throw new Error(`alert has no ${label ?? 'confirm'} button in ${JSON.stringify(buttons.map((x) => text(x)))}`);
  await fireEvent.click(b);
}

/** The text field of the open `PromptDialog`. */
export async function promptInput(): Promise<HTMLInputElement> {
  await find('prompt-dialog');
  const el = one('prompt-dialog-input');
  const input = el instanceof HTMLInputElement ? el : el?.querySelector('input');
  if (!input) throw new Error('no prompt-dialog-input');
  return input;
}

/** Fills the open `PromptDialog` with `value` (when given) and presses its OK button. */
export async function answerPrompt(value?: string): Promise<void> {
  const input = await promptInput();
  if (value !== undefined) await fireEvent.input(input, { target: { value } });
  await fireEvent.click((await find('prompt-dialog-ok')) as HTMLElement);
}

// ---------------------------------------------------------------- forms

/** The native `<select>` of `el` (itself or the one inside it). */
export function selectOf(el: HTMLElement): HTMLSelectElement {
  const s = el instanceof HTMLSelectElement ? el : el.querySelector('select');
  if (!s) throw new Error(`${el.dataset.testid} has no <select>`);
  return s;
}

export function optionTexts(el: HTMLElement): string[] {
  return Array.from(selectOf(el).options).map((o) => text(o));
}

/** Picks the option labelled `label` of a pop-up button. */
export async function chooseText(el: HTMLElement, label: string): Promise<void> {
  const select = selectOf(el);
  const opt = Array.from(select.options).find((o) => text(o) === label);
  if (!opt) throw new Error(`no option ${label} in ${JSON.stringify(optionTexts(el))}`);
  select.value = opt.value;
  await fireEvent.change(select, { target: { value: opt.value } });
}

/** Whether a control (or every control inside it) is disabled. */
export function isDisabled(el: HTMLElement | null): boolean {
  if (!el) throw new Error('no control');
  if ((el as HTMLButtonElement).disabled === true || el.getAttribute('aria-disabled') === 'true') return true;
  const inner = Array.from(el.querySelectorAll<HTMLElement>('button, select, input, textarea'));
  return inner.length > 0 && inner.every((c) => (c as HTMLButtonElement).disabled === true || c.getAttribute('aria-disabled') === 'true');
}

/** Accessible name of a form control: `aria-label`, `aria-labelledby` or its `<label>`. */
export function nameOf(el: HTMLElement): string {
  const aria = el.getAttribute('aria-label');
  if (aria) return aria;
  const by = el.getAttribute('aria-labelledby');
  if (by)
    return by
      .split(/\s+/)
      .map((id) => text(document.getElementById(id)))
      .join(' ');
  const labels = (el as HTMLInputElement).labels;
  return labels && labels.length ? text(labels[0]) : '';
}

/** The en/vi text of error or warning `code` (`errors.ftl`, first `.` → `-`). */
export function codeText(lang: string, code: string, args: Record<string, string | number> = {}): string {
  return tr(lang, code.replace('.', '-'), args);
}

/** Waits until the window shows `s` somewhere. */
export async function shows(s: string, root: HTMLElement = document.body): Promise<void> {
  await waitFor(() => expect(root.textContent ?? '').toContain(s));
}

// ---------------------------------------------------------------- main window

/** Template commands of the main window over `backend` plus `handlers` (which win). */
export function mainHandlers(handlers: Record<string, Handler> = {}): Record<string, Handler> {
  const b = backendHandlers();
  return {
    template_list: b.template_list,
    template_read: b.template_read,
    template_save_request: (a) => saved(templateInfo(`templates/${String(a.name).toLowerCase().replace(/\s+/g, '-')}.req.yaml`, a.name, 'request', { method: 'GET' })),
    template_save_snippet: (a) => saved(templateInfo(`templates/${String(a.name).toLowerCase().replace(/\s+/g, '-')}.snippet.yaml`, a.name, 'snippet')),
    template_instantiate: () => null,
    template_insert_snippet: () => null,
    window_open_extensions: () => null,
    theme_list: b.theme_list,
    ...handlers,
  };
}

/** Boots the main window with the default workspace and the template commands (`handlers` win). */
export async function bootMain(handlers: Record<string, Handler> = {}, patch: Partial<World> = {}) {
  const booted = await bootWorkspace({ ...patch, handlers: { ...mainHandlers(handlers), ...patch.handlers } });
  await waitFor(() => expect(callsOf('template_list').length).toBeGreaterThan(0));
  return booted;
}

// ---------------------------------------------------------------- native menus

/** The submenu `id` of `menu` (its entries), failing when the entry is not a submenu. */
export function submenu(menu: RecordedMenu, id: string): Json[] {
  const entry = menuItems(menu).find((i) => i.id === id) as MenuItem | undefined;
  if (!entry) throw new Error(`menu has no ${id} (has ${menuItems(menu).map((i) => i.id).join(', ')})`);
  if (!entry.items) throw new Error(`${id} is not a submenu`);
  return entry.items as Json[];
}

/** The entry labelled `label` (or with id `label`) of a list of menu entries. */
export function entryOf(items: Json[], label: string): Json {
  const e = items.find((i) => i.label === label || i.id === label);
  if (!e) throw new Error(`no menu entry ${label} in ${JSON.stringify(items.map((i) => i.label ?? i.id ?? (i.separator ? '---' : '?')))}`);
  return e;
}

export const isSeparator = (i: Json): boolean => i?.separator === true;

/** Labels of the entries (`---` for a separator). */
export const labelsOf = (items: Json[]): string[] => items.map((i) => (isSeparator(i) ? '---' : (i.label ?? i.id)));

/** Runs entry `label` of `items`, failing when it is disabled. */
export async function runEntry(items: Json[], label: string): Promise<void> {
  const e = entryOf(items, label);
  if (e.enabled === false) throw new Error(`menu entry ${label} is disabled`);
  if (typeof e.action !== 'function') throw new Error(`menu entry ${label} has no action`);
  await e.action();
  await settle(20);
}
