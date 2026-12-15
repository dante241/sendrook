// Helpers of the plugin acceptance files: the plugin Fixture GUI as mocked IPC. The `extensions` screen lists
// Cognito Auth (new, every permission requested, none granted), Faker Functions (enabled, two template
// functions) and Thunder Importer (disabled), next to the themes and templates of the M11A fixture.
// The plugin commands change a fake catalog and send `plugins://changed` the way the app does. Other
// helpers open the Extensions window, run entries of the native Install menu, and boot the main window
// with a plugin catalog. Components load when a test runs, so these files compile before they exist.
// Lookups use `data-testid`, role and Fluent text only.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { expect } from 'vitest';
import { menuItems, menus, type RecordedMenu } from '../harness';
import {
  DEFAULT_ID,
  all,
  backend,
  callsOf,
  emitEvent,
  errorInfo,
  find,
  openExtensions,
  resetBackend,
  settle,
  type ExtensionsOptions,
  type Json,
} from '../m11a/helpers';

export * from '../m11a/helpers';
export { menuItems };

type Handler = (args: Json) => unknown;

// ---------------------------------------------------------------- catalog data

export const COGNITO = 'cognito-auth';
export const FAKER = 'faker';
export const THUNDER = 'thunder';
export const COGNITO_ITEM = `plugin:${COGNITO}`;
export const FAKER_ITEM = `plugin:${FAKER}`;
export const THUNDER_ITEM = `plugin:${THUNDER}`;
export const FIRST_THEME_ITEM = `theme:${DEFAULT_ID}`;

export const COGNITO_DESCRIPTION = 'Adds an auth type that signs in to Amazon Cognito user pools and refreshes the ID token before each request.';
export const COGNITO_HOSTS = ['*.amazoncognito.com', 'cognito-idp.*.amazonaws.com'];
export const COGNITO_SECRETS_REASON = 'Not needed for sign-in with client credentials';

export const COGNITO_FIELDS = [
  { key: 'client_id', label: 'Client ID', secret: false },
  { key: 'client_secret', label: 'Client secret', secret: true },
  { key: 'user_pool', label: 'User pool', secret: false, placeholder: 'eu-west-1_AbC123' },
];

export const LIMITS = { timeout_ms: 5000, memory_bytes: 67108864 };

export const NO_GRANTS = { network: false, variables: false, secrets: false };
export const ALL_GRANTS = { network: true, variables: true, secrets: true };

export function manifest(id: string, name: string, version: string, patch: Json = {}): Json {
  return { schema: 'sendrook.plugin/1', abi: 1, id, name, version, description: '', provides: {}, permissions: {}, ...patch };
}

/** `requested` as the engine derives it: one flag per declared permission. */
export function requestedOf(m: Json): Json {
  const p = m.permissions ?? {};
  return { network: !!p.network, variables: !!p.variables, secrets: !!p.secrets };
}

/** A `PluginInfo`; `grants` goes to `installed.grants`, `file` names the source in `~/Downloads`. */
export function pluginInfo(m: Json, status: 'new' | 'enabled' | 'disabled', opts: { grants?: Json; file?: string } = {}): Json {
  const file = opts.file ?? `${m.id}.wasm`;
  return {
    installed: {
      id: m.id,
      version: m.version,
      sha256: 'ab'.repeat(32),
      status,
      grants: opts.grants ?? NO_GRANTS,
      source: `/Users/ann/Downloads/${file}`,
      installed_unix_ms: 1765843200000,
    },
    manifest: m,
    file,
    source_display: `~/Downloads/${file}`,
    requested: requestedOf(m),
    theme_ids: [],
  };
}

export const COGNITO_MANIFEST = manifest(COGNITO, 'Cognito Auth', '1.2.0', {
  description: COGNITO_DESCRIPTION,
  provides: { auth: [{ type: 'cognito', label: 'Amazon Cognito', fields: COGNITO_FIELDS }] },
  permissions: {
    network: { hosts: COGNITO_HOSTS },
    variables: { prefix: 'cognito' },
    secrets: { reason: COGNITO_SECRETS_REASON },
  },
});

export const FAKER_MANIFEST = manifest(FAKER, 'Faker Functions', '0.3.0', {
  description: 'Template functions that make up names and email addresses.',
  provides: { functions: ['faker.name', 'faker.email'] },
});

export const THUNDER_MANIFEST = manifest(THUNDER, 'Thunder Importer', '0.9.1', {
  description: 'Imports Thunder Client collections.',
  provides: { importers: [{ label: 'Thunder Client', extensions: ['.json'] }] },
});

type Status = 'new' | 'enabled' | 'disabled';

export function cognito(status: Status = 'new', opts: { grants?: Json } = {}): Json {
  return pluginInfo(COGNITO_MANIFEST, status, opts);
}
export function faker(status: Status = 'enabled', opts: { grants?: Json } = {}): Json {
  return pluginInfo(FAKER_MANIFEST, status, opts);
}
export function thunder(status: Status = 'disabled', opts: { grants?: Json } = {}): Json {
  return pluginInfo(THUNDER_MANIFEST, status, opts);
}

/** The auth types the engine lists for an enabled plugin. */
export function authTypesOf(info: Json): Json[] {
  return (info.manifest.provides?.auth ?? []).map((a: Json) => ({
    plugin: info.installed.id,
    plugin_name: info.manifest.name,
    auth_type: a.type,
    label: a.label,
    fields: a.fields ?? [],
  }));
}

/** A `PluginCatalog` over `plugins` (auth types and functions only of the enabled ones, as the engine does). */
export function pluginCatalog(plugins: Json[] = [cognito(), faker(), thunder()], warnings: Json[] = []): Json {
  const on = plugins.filter((p) => p.installed.status === 'enabled');
  return {
    plugins,
    auth_types: on.flatMap(authTypesOf),
    functions: on.flatMap((p) => p.manifest.provides?.functions ?? []).sort(),
    limits: LIMITS,
    warnings,
  };
}

export const EMPTY_CATALOG = pluginCatalog([]);

/** The `auth-types` screen: Cognito enabled with every grant. */
export function authTypesCatalog(): Json {
  return pluginCatalog([cognito('enabled', { grants: ALL_GRANTS }), faker(), thunder()]);
}

// ---------------------------------------------------------------- install data

export const CONST_MANIFEST = manifest('auth-const', 'Const Auth', '1.0.0', {
  description: 'Adds a constant header.',
  provides: {
    auth: [
      {
        type: 'token',
        label: 'Const Token',
        fields: [
          { key: 'user', label: 'User', secret: false },
          { key: 'key', label: 'Key', secret: true },
        ],
      },
    ],
  },
});

export function pluginPreview(m: Json = CONST_MANIFEST, patch: Json = {}): Json {
  return { manifest: m, file: `${m.id}.wasm`, sha256: 'cd'.repeat(32), requested: requestedOf(m), replaces: null, warnings: [], ...patch };
}

// ---------------------------------------------------------------- fake backend

export interface PluginBackend {
  catalog: Json;
  /** Answer of `plugin_preview`; a function to throw or vary per path. */
  preview: Json | ((args: Json) => Json);
}

export const plugins: PluginBackend = freshPlugins();

function freshPlugins(): PluginBackend {
  return { catalog: pluginCatalog(), preview: pluginPreview() };
}

/** Puts the plugin and M11A fixtures back (call before each open). */
export function resetPlugins(patch: Partial<PluginBackend> = {}): void {
  resetBackend();
  Object.assign(plugins, freshPlugins(), patch);
}

function changedSoon(): void {
  const next = plugins.catalog;
  queueMicrotask(() => void emitEvent('plugins://changed', next));
}

function replace(list: Json[]): void {
  plugins.catalog = pluginCatalog(list, plugins.catalog.warnings);
  changedSoon();
}

function update(id: string, change: (p: Json) => Json): Json {
  const found = plugins.catalog.plugins.find((p: Json) => p.installed.id === id);
  if (!found) throw errorInfo('plugin.not_installed', { plugin: id });
  const next = change(found);
  replace(plugins.catalog.plugins.map((p: Json) => (p.installed.id === id ? next : p)));
  return next;
}

const withInstalled = (p: Json, patch: Json): Json => ({ ...p, installed: { ...p.installed, ...patch } });

/** The plugin commands over `plugins`. */
export function pluginHandlers(): Record<string, Handler> {
  return {
    plugin_list: () => plugins.catalog,
    plugin_preview: (a) => (typeof plugins.preview === 'function' ? plugins.preview(a) : plugins.preview),
    plugin_install: (a) => {
      const pv = typeof plugins.preview === 'function' ? plugins.preview(a) : plugins.preview;
      const info = pluginInfo(pv.manifest, 'new', { file: pv.file });
      const rest = plugins.catalog.plugins.filter((p: Json) => p.installed.id !== info.installed.id);
      replace([...rest, info].sort((x, y) => x.manifest.name.toLowerCase().localeCompare(y.manifest.name.toLowerCase())));
      return info;
    },
    plugin_approve: (a) => update(a.id, (p) => withInstalled(p, { status: 'enabled', grants: a.grants })),
    plugin_set_enabled: (a) => update(a.id, (p) => withInstalled(p, { status: a.enabled ? 'enabled' : 'disabled' })),
    plugin_set_grants: (a) => update(a.id, (p) => withInstalled(p, { grants: a.grants })),
    plugin_remove: (a) => {
      replace(plugins.catalog.plugins.filter((p: Json) => p.installed.id !== a.id));
      return { warnings: [], settings: null };
    },
  };
}

/** Commands that change plugin state. */
export const PLUGIN_WRITES = ['plugin_install', 'plugin_approve', 'plugin_set_enabled', 'plugin_set_grants', 'plugin_remove'];

/** Every call of a command that changes plugin state, by command. */
export function pluginWrites(): Record<string, Json[]> {
  return Object.fromEntries(PLUGIN_WRITES.map((c) => [c, callsOf(c)]).filter(([, v]) => (v as Json[]).length > 0));
}

// ---------------------------------------------------------------- Extensions window

/** Opens the Extensions window over the M11A backend plus `plugins` and waits for its `plugin_list`. */
export async function openPlugins(opts: ExtensionsOptions = {}): Promise<void> {
  await openExtensions({ ...opts, handlers: { ...pluginHandlers(), ...opts.handlers } });
  await waitFor(() => expect(callsOf('plugin_list').length, 'the Extensions window asks for plugin_list').toBeGreaterThan(0));
}

/** `plugins://changed` from the engine (every window hears it). */
export async function pluginsChanged(next: Json): Promise<void> {
  plugins.catalog = next;
  await emitEvent('plugins://changed', next);
  await settle(20);
}

/** Sidebar rows under the Plugins section, in order. */
export function pluginRows(): HTMLElement[] {
  return all('ext-row').filter((r) => (r.dataset.item ?? '').startsWith('plugin:'));
}

/** The control carrying `role="switch"`: `el` itself or the one inside it. */
export function switchOf(el: HTMLElement): HTMLElement {
  if (el.getAttribute('role') === 'switch') return el;
  const s = el.querySelector<HTMLElement>('[role="switch"]');
  if (!s) throw new Error(`${el.dataset.testid} has no role=switch`);
  return s;
}

/** The checkbox of a permission row (native or ARIA). */
export function checkboxOf(row: HTMLElement): HTMLElement {
  const c = row.querySelector<HTMLElement>('input[type="checkbox"], [role="checkbox"]') ?? (row.matches('input[type="checkbox"], [role="checkbox"]') ? row : null);
  if (!c) throw new Error(`${row.dataset.testid} has no checkbox`);
  return c;
}

export function isChecked(el: HTMLElement): boolean {
  return el instanceof HTMLInputElement ? el.checked : el.getAttribute('aria-checked') === 'true';
}

/** Toggles the checkbox of a permission row. */
export async function toggleCheck(row: HTMLElement): Promise<void> {
  await fireEvent.click(checkboxOf(row));
  await settle(10);
}

/** The plugin's permission card. */
export const permissions = (): Promise<HTMLElement> => find('ext-plugin-permissions');

/** Whether `a` comes before `b` in document order. */
export function before(a: Element, b: Element): boolean {
  return (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
}

// ---------------------------------------------------------------- native Install menu

/** Clicks `ext-install` and resolves with the native menu it showed. */
export async function installMenu(): Promise<RecordedMenu> {
  const count = menus.length;
  await fireEvent.click(await find('ext-install'));
  return waitFor(() => {
    if (menus.length === count) throw new Error('ext-install showed no native menu');
    return menus[menus.length - 1];
  });
}

/** Runs entry `id` of the Install menu (after setting the path the open dialog returns). */
export async function install(id: 'ext-install-files' | 'ext-install-folder', picked: string | null): Promise<void> {
  backend.openPath = picked;
  const menu = await installMenu();
  const entry = menuItems(menu).find((i) => i.id === id);
  if (!entry) throw new Error(`Install menu has no ${id} (has ${menuItems(menu).map((i) => i.id).join(', ')})`);
  if (entry.enabled === false) throw new Error(`${id} is disabled`);
  await entry.action();
  await settle(20);
}

/** The error card for `code`. */
export async function errorCard(code: string): Promise<HTMLElement> {
  return waitFor(() => {
    const c = all('error-card').find((x) => x.dataset.code === code);
    if (!c) throw new Error(`no error card ${code}`);
    return c;
  });
}
