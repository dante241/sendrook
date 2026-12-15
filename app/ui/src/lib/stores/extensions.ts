import { open, save } from '@tauri-apps/plugin-dialog';
import { get, writable, type Readable } from 'svelte/store';
import type {
  ExtensionsSelect,
  PluginCatalog,
  PluginPreview,
  ThemeCatalog,
  ThemeInfo,
  ThemePreview,
  TemplateList,
  TemplatesChanged,
} from '../bindings';
import { t } from '../i18n';
import { errorInfo, ipc, listenWindow } from '../ipc';
import { showContextMenu } from '../native-menu';
import { THEMES_CHANGED } from '../styles/window-look';
import { notify } from './notify';
import { loadPlugins, pluginCatalog, pluginItem, resetPlugins } from './plugins';
import { settings } from './settings';

// State of the Extensions window: the plugin and theme catalogs, the workspace's templates and the
// selected sidebar row, as an item `plugin:<id>`, `theme:<id>` or `template:<path>`. An item asked for
// before the three lists arrived waits for them; an unknown item selects the theme in use, `themes` that
// theme, `templates` the first template and `plugins` (or an unknown `plugin:<id>`) the first plugin.
// When the selected row leaves its list the first row of its section takes its place (the first theme
// when no plugin is left). `resetExtensions` starts a new generation: answers of reads sent before it
// are dropped.

export const THEME_FILE_EXT = '.sendrook-theme.json';
export const TEMPLATES_CHANGED = 'templates://changed';
export const EXTENSIONS_SELECT = 'extensions://select';

/** A theme file chosen in the open dialog with its preview, until it is installed or dismissed. */
export interface PendingTheme {
  path: string;
  preview: ThemePreview;
}

/** A plugin file or folder whose preview replaces an installed plugin, until the user answers. */
export interface PendingPlugin {
  path: string;
  preview: PluginPreview;
}

const catalog = writable<ThemeCatalog | null>(null);
const templates = writable<TemplateList | null>(null);
const current = writable<string | null>(null);
const pending = writable<PendingTheme | null>(null);
const pendingPlugin = writable<PendingPlugin | null>(null);

export const themeCatalog: Readable<ThemeCatalog | null> = { subscribe: catalog.subscribe };
export const templateList: Readable<TemplateList | null> = { subscribe: templates.subscribe };
export const selected: Readable<string | null> = { subscribe: current.subscribe };
export const themePreview: Readable<PendingTheme | null> = { subscribe: pending.subscribe };
export const pluginReplace: Readable<PendingPlugin | null> = { subscribe: pendingPlugin.subscribe };

export const themeItem = (id: string) => `theme:${id}`;
export const templateItem = (path: string) => `template:${path}`;

let generation = 0;
/** Number of the latest template read sent; an older one answering late is dropped. */
let templateReads = 0;
/** Whether the template list was read (or failed to be). */
let templatesRead = false;
/** Whether the plugin catalog was read (or failed to be). */
let pluginsRead = false;
/** The item asked for while the lists were still on their way; `undefined` when none waits. */
let wanted: string | null | undefined;

/** Sidebar items in order: the plugins, the themes, then the templates. */
function extensionItems(c: ThemeCatalog | null, l: TemplateList | null, p: PluginCatalog | null): string[] {
  return [
    ...(p?.plugins ?? []).map((x) => pluginItem(x.installed.id)),
    ...(c?.themes ?? []).map((x) => themeItem(x.id)),
    ...(l?.items ?? []).map((x) => templateItem(x.path)),
  ];
}

const firstPlugin = (p: PluginCatalog | null) => (p?.plugins[0] ? pluginItem(p.plugins[0].installed.id) : undefined);

/** What `item` selects in `c`, `l` and `p`. */
function resolve(item: string | null, c: ThemeCatalog, l: TemplateList | null, p: PluginCatalog | null): string {
  const inUse = themeItem(c.active.info.id);
  if (item === 'templates') return l?.items[0] ? templateItem(l.items[0].path) : inUse;
  if (item !== null && extensionItems(c, l, p).includes(item)) return item;
  return item === 'plugins' || item?.startsWith('plugin:') ? (firstPlugin(p) ?? inUse) : inUse;
}

/** Applies a waiting item, or replaces a selection that left its list, once the three lists are known. */
function reconcile(): void {
  const c = get(catalog);
  const l = get(templates);
  const p = get(pluginCatalog);
  if (!c || !templatesRead || !pluginsRead) return;
  if (wanted !== undefined) {
    current.set(resolve(wanted, c, l, p));
    wanted = undefined;
    return;
  }
  const now = get(current);
  if (now !== null && extensionItems(c, l, p).includes(now)) return;
  const first = now?.startsWith('template:') && l?.items[0] ? templateItem(l.items[0].path) : now?.startsWith('plugin:') ? firstPlugin(p) : undefined;
  current.set(first ?? themeItem((c.themes[0] ?? c.active.info).id));
}

// `plugins://changed` (followed by the window) may take the selected plugin away.
pluginCatalog.subscribe(() => reconcile());

/** Selects `item` (`plugin:<id>`, `theme:<id>`, `template:<path>`, `plugins`, `themes`, `templates`; `null` = the theme in use). */
export function selectExtension(item: string | null): void {
  wanted = item;
  reconcile();
}

/** Moves the selection `delta` rows through the sidebar, stopping at its ends. */
export function moveSelection(delta: number): void {
  const items = extensionItems(get(catalog), get(templates), get(pluginCatalog));
  const at = items.indexOf(get(current) ?? '');
  const next = items[Math.min(items.length - 1, Math.max(0, at + delta))];
  if (next !== undefined) current.set(next);
}

async function loadThemes(): Promise<void> {
  const gen = generation;
  try {
    const next = await ipc.call('theme_list');
    if (gen !== generation) return;
    catalog.set(next);
    reconcile();
  } catch (e) {
    if (gen === generation) notify.error(errorInfo(e));
  }
}

/** Reads the template list again; a failure is reported and keeps the list shown. */
export async function loadTemplates(): Promise<void> {
  const gen = generation;
  const read = ++templateReads;
  try {
    const next = await ipc.call('template_list');
    if (gen !== generation || read !== templateReads) return;
    templates.set(next);
  } catch (e) {
    if (gen !== generation || read !== templateReads) return;
    notify.error(errorInfo(e));
  }
  templatesRead = true;
  reconcile();
}

async function readPlugins(): Promise<void> {
  const gen = generation;
  await loadPlugins();
  if (gen !== generation) return;
  pluginsRead = true;
  reconcile();
}

/** Reads the plugins, the themes and the templates, then selects `item` (see `selectExtension`). */
export async function loadExtensions(item: string | null = null): Promise<void> {
  wanted = item;
  await Promise.all([readPlugins(), loadThemes(), loadTemplates()]);
}

/**
 * Follows `themes://changed` (the catalog it carries), `templates://changed` (the list is read again) and
 * `extensions://select` (a row the app asks for). Resolves with the function that stops all three.
 */
export async function followExtensions(): Promise<() => void> {
  const stops = await Promise.all([
    ipc.listen<ThemeCatalog>(THEMES_CHANGED, (next) => {
      catalog.set(next);
      reconcile();
    }),
    listenWindow<TemplatesChanged>(TEMPLATES_CHANGED, () => void loadTemplates()),
    listenWindow<ExtensionsSelect>(EXTENSIONS_SELECT, (e) => {
      const reading = followWorkspace(e.workspace ?? null);
      if (!e.item) return;
      // A template of the new workspace is found once its list arrives.
      if (reading) wanted = e.item;
      else selectExtension(e.item);
    }),
  ]);
  return () => stops.forEach((stop) => stop());
}

/**
 * The window was bound to workspace `name` (`null` = none left): the templates are read again even
 * when the name is the one shown, since two open workspaces can share a name; without one the list
 * is emptied at once, so Templates says how to get one. `true` while that read is on its way.
 */
function followWorkspace(name: string | null): boolean {
  if (name !== null) {
    void loadTemplates();
    return true;
  }
  const list = get(templates);
  if (!list || list.workspace === null) return false;
  // Newer than any template read still on its way.
  templateReads++;
  templates.set({ workspace: null, items: [], warnings: [] });
  reconcile();
  return false;
}

/** Forgets every list, the selection and the preview; late answers are dropped. */
export function resetExtensions(): void {
  generation++;
  templateReads++;
  templatesRead = false;
  pluginsRead = false;
  wanted = undefined;
  resetPlugins();
  catalog.set(null);
  templates.set(null);
  current.set(null);
  pending.set(null);
  pendingPlugin.set(null);
}

/** Makes theme `id` the one in use (`color_theme`); the catalog follows through `themes://changed`. */
export function useTheme(id: string): Promise<void> {
  return settings.update((s) => ({ ...s, color_theme: id }));
}

/** Saves theme `info` where the user says; a cancelled dialog does nothing. */
export async function exportTheme(info: ThemeInfo): Promise<void> {
  const file = info.source.type === 'file' ? info.source.file : `${info.id.replace(/^[^:]*:/, '')}${THEME_FILE_EXT}`;
  try {
    const path = await save({ defaultPath: file, filters: themeFilters(), title: t('extensions-export-title') });
    if (path) await ipc.call('theme_export', { id: info.id, path });
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Removes theme file `id`; what the engine could not do cleanly (no Trash) is reported. */
export async function removeTheme(id: string): Promise<void> {
  try {
    const removed = await ipc.call('theme_remove', { id });
    for (const w of removed.warnings) notify.error({ code: w.code, message: w.message, detail: w.args ?? {} });
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

function themeFilters() {
  return [{ name: t('extensions-theme-file-filter'), extensions: [THEME_FILE_EXT.slice(1)] }];
}

/** Asks for a theme file, then previews it; a cancelled dialog does nothing. */
export async function chooseThemeFile(): Promise<void> {
  const path = await open({ multiple: false, directory: false, filters: themeFilters(), title: t('extensions-theme-file-title') });
  if (typeof path === 'string') await installFromFile(path);
}

/** Install from File…: a native menu at `at` with Files… (plugin or theme files) and Folder… (a plugin folder). */
export function chooseExtensionFile(at: { x: number; y: number }): Promise<void> {
  return showContextMenu(
    [
      { id: 'ext-install-files', label: t('extensions-install-files'), action: () => chooseInstall(false) },
      { id: 'ext-install-folder', label: t('extensions-install-folder'), action: () => chooseInstall(true) },
    ],
    at,
  );
}

/** Asks for a plugin or theme file (`folder`: a plugin folder), then installs it; a cancelled dialog does nothing. */
async function chooseInstall(folder: boolean): Promise<void> {
  const title = t(folder ? 'extensions-plugin-folder-title' : 'extensions-plugin-file-title');
  const path = await open(
    folder
      ? { multiple: false, directory: true, title }
      : { multiple: false, directory: false, title, filters: [{ name: title, extensions: ['wasm', THEME_FILE_EXT.slice(1)] }] },
  );
  if (typeof path === 'string') await installFromFile(path);
}

/** Starts installing `path` by its kind: a theme file takes the theme preview, anything else (a `.wasm`, a folder) is a plugin. */
export async function installFromFile(path: string): Promise<void> {
  await (path.endsWith(THEME_FILE_EXT) ? previewTheme(path) : previewPlugin(path));
}

/** Installs the plugin at `path` at once, or asks first when it replaces an installed one. */
async function previewPlugin(path: string): Promise<void> {
  try {
    const preview = await ipc.call('plugin_preview', { path });
    if (preview.replaces) pendingPlugin.set({ path, preview });
    else await installPlugin(path, false);
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Installs the plugin at `path` (over the installed one when `replace`) and selects it. */
export async function installPlugin(path: string, replace: boolean): Promise<void> {
  pendingPlugin.set(null);
  try {
    const info = await ipc.call('plugin_install', { path, replace });
    // The row shows at once; the catalog `plugins://changed` carries puts it in its place.
    pluginCatalog.update((c) => (c && !c.plugins.some((x) => x.installed.id === info.installed.id) ? { ...c, plugins: [...c.plugins, info] } : c));
    selectExtension(pluginItem(info.installed.id));
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Answers the replace question with Cancel. */
export function dismissPluginReplace(): void {
  pendingPlugin.set(null);
}

async function previewTheme(path: string): Promise<void> {
  try {
    pending.set({ path, preview: await ipc.call('theme_preview', { path }) });
  } catch (e) {
    notify.error(errorInfo(e), { titleKey: 'extensions-preview-failed' });
  }
}

/** Closes the preview without installing. */
export function dismissPreview(): void {
  pending.set(null);
}

/** Installs the previewed theme file (over the theme it replaces when `replace`) and selects it. */
export async function installPreviewed(replace: boolean): Promise<void> {
  const p = get(pending);
  if (!p) return;
  pending.set(null);
  try {
    const info = await ipc.call('theme_install', { path: p.path, replace });
    // The row shows at once; the catalog `themes://changed` carries puts it in its place.
    catalog.update((c) => (c && !c.themes.some((x) => x.id === info.id) ? { ...c, themes: [...c.themes, info] } : c));
    selectExtension(themeItem(info.id));
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Renames the template at `path`, then keeps it selected under its new path. */
export async function renameTemplate(path: string, name: string): Promise<void> {
  try {
    const info = await ipc.call('template_rename', { path, name });
    wanted = templateItem(info.path);
    await loadTemplates();
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Moves the template at `path` to the Trash; the first template takes its place in the selection. */
export async function deleteTemplate(path: string): Promise<void> {
  try {
    await ipc.call('template_delete', { path });
    await loadTemplates();
  } catch (e) {
    notify.error(errorInfo(e));
  }
}
