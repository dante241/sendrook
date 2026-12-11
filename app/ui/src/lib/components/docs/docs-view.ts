// What the docs view of a collection shows, shared by its parts in the window sidebar (the
// navigation), the toolbar (Edit / Preview, Export) and the content area (the pages).
import { get, writable } from 'svelte/store';
import type { DocsEntry_Serialize } from '../../bindings';
import { exportEntries } from '../../export-collection';
import { t } from '../../i18n';
import { errorInfo, ipc } from '../../ipc';
import { showContextMenu } from '../../native-menu';
import { notify } from '../../stores/notify';

const PAGE = 500;
/** Deepest indent shown; deeper items line up with it. */
export const MAX_DEPTH = 4;

export interface DocsData {
  /** Collection on display. */
  id: string | null;
  name: string;
  description: string;
  /** Folders and requests in tree order (the collection's own entry left out). */
  items: DocsEntry_Serialize[];
  /** Tree depth of every entry: the collection 0, its children 1. */
  depths: Map<string, number>;
  /** Offset of the next page; null once every page is in. */
  next: number | null;
  loaded: boolean;
  loading: boolean;
}

const EMPTY: DocsData = { id: null, name: '', description: '', items: [], depths: new Map(), next: null, loaded: false, loading: false };

export const docs = writable<DocsData>(EMPTY);
/** The collection description is being edited (the toolbar's Edit / Preview switch). */
export const docsEditing = writable(false);
/** Entry whose page is shown; null is the Overview. */
export const docsPage = writable<string | null>(null);

/** Starts the view on collection `id`: its Overview, read-only, and its first page of entries. */
export function openDocs(id: string): Promise<void> {
  docs.set({ ...EMPTY, id, depths: new Map() });
  docsEditing.set(false);
  docsPage.set(null);
  return loadDocs(id, null);
}

/** Fetches the page of collection `id` from `cursor` (null: the first) and appends it. */
export async function loadDocs(id: string, cursor: number | null): Promise<void> {
  docs.update((d) => ({ ...d, loading: true }));
  try {
    const page = await ipc.call('collection_docs', { id, cursor, count: PAGE });
    if (get(docs).id !== id) return;
    docs.update((d) => {
      let { name, description } = d;
      const items = cursor === null ? [] : [...d.items];
      for (const e of page.entries) {
        if (e.kind === 'Collection') {
          name = e.name;
          description = e.description;
          d.depths.set(e.id, 0);
        } else {
          d.depths.set(e.id, (e.parent ? (d.depths.get(e.parent) ?? 0) : 0) + 1);
          items.push(e);
        }
      }
      return { ...d, name, description, items, next: page.next ?? null, loaded: true };
    });
  } catch (e) {
    notify.error(errorInfo(e));
  } finally {
    if (get(docs).id === id) docs.update((d) => ({ ...d, loading: false }));
  }
}

/** Tree depth of entry `id`, capped at `MAX_DEPTH`. */
export function depthOf(d: DocsData, id: string): number {
  return Math.min(d.depths.get(id) ?? 1, MAX_DEPTH);
}

/** Title of the collection on display. */
export function docsTitle(d: DocsData): string {
  return d.name || t('docs-collection-title');
}

/** Shows the export formats for the collection on display at `at`; each asks where to save, then exports. */
export async function openExportMenu(at: { x: number; y: number }): Promise<void> {
  const d = get(docs);
  if (!d.id) return;
  await showContextMenu(exportEntries('docs-export', d.id, docsTitle(d)), at);
}

/** Path of a request URL as the endpoints table shows it: without its scheme and host or leading variable. */
export function endpointPath(url: string): string {
  const path = url.replace(/^[a-z][a-z0-9+.-]*:\/\/[^/?#]*/i, '').replace(/^\{\{[^}]*\}\}/, '');
  return path || '/';
}

/** One-line summary of a description: its first non-empty line without Markdown marks or a final full stop. */
export function summaryOf(description: string): string {
  const line = description.split('\n').find((l) => l.trim()) ?? '';
  return line
    .replace(/^\s*(#+|[-*>]|\d+\.)\s+/, '')
    .replace(/[*_`]/g, '')
    .trim()
    .replace(/\.$/, '');
}

export type JsonPart = { cls: '' | 'k' | 's' | 'n'; text: string };

/** Splits a line of JSON-like text into keys, strings, numbers and the rest, for colouring. */
export function jsonParts(line: string): JsonPart[] {
  const parts: JsonPart[] = [];
  const re = /("(?:[^"\\]|\\.)*")(\s*:)?|-?\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b|true|false|null/g;
  let at = 0;
  for (const m of line.matchAll(re)) {
    if (m.index > at) parts.push({ cls: '', text: line.slice(at, m.index) });
    if (m[1] !== undefined) {
      parts.push({ cls: m[2] ? 'k' : 's', text: m[1] });
      if (m[2]) parts.push({ cls: '', text: m[2] });
    } else parts.push({ cls: 'n', text: m[0] });
    at = m.index + m[0].length;
  }
  if (at < line.length) parts.push({ cls: '', text: line.slice(at) });
  return parts;
}
