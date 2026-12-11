// Collection export, shared by the sidebar's "Export as" submenu and the docs toolbar: the native save
// dialog, then the engine writes the file; the UI only picks the path and reports the outcome.
import { save } from '@tauri-apps/plugin-dialog';
import type { ExportFormat } from './bindings';
import { t } from './i18n';
import { errorInfo, ipc } from './ipc';
import type { MenuEntry } from './native-menu';
import { notify } from './stores/notify';

/** File name suffix and save-dialog filter extension of every export format. */
export const EXPORT_FILES: Record<ExportFormat, { suffix: string; ext: string }> = {
  postman: { suffix: '.postman_collection.json', ext: 'json' },
  openapi3: { suffix: '.openapi.yaml', ext: 'yaml' },
  har: { suffix: '.har', ext: 'har' },
};

/** Formats in menu order. */
export const EXPORT_FORMATS: ExportFormat[] = ['postman', 'openapi3', 'har'];

/** File name stem of an export: the name in lower case, runs of other characters as `-`. */
export function fileStem(text: string): string {
  return text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-+|-+$/g, '') || 'collection';
}

/** Asks where to save, then the engine writes collection or folder `id` as `format`; failures become error cards. */
export async function exportCollection(id: string, name: string, format: ExportFormat): Promise<void> {
  const { suffix, ext } = EXPORT_FILES[format];
  const label = t(`export-format-${format}`);
  try {
    const path = await save({ defaultPath: `${fileStem(name)}${suffix}`, filters: [{ name: label, extensions: [ext] }] });
    if (!path) return;
    const saved = await ipc.call('collection_export', { id, format, path });
    notify.status('export-done', { format: label, warnings: saved.warnings.length }, { warnings: saved.warnings });
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** One menu entry per format, ids `<prefix>-<format>`, each exporting `id` as that format. */
export function exportEntries(prefix: string, id: string, name: string): MenuEntry[] {
  return EXPORT_FORMATS.map((format) => ({
    id: `${prefix}-${format}`,
    label: t('export-menu-format', { format: t(`export-format-${format}`) }),
    action: () => exportCollection(id, name, format),
  }));
}
