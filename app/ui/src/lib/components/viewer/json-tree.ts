// JSON body as display rows of a foldable tree. Numbers stay exact (`lossless-json`), so a 64-bit
// id shows as received instead of rounded through a float.

import { isLosslessNumber, parse, stringify } from 'lossless-json';

export interface TreeRow {
  depth: number;
  /** Object key of the row, `null` for array items, closers and the root. */
  key: string | null;
  /** Value text: a scalar, an opener `{`/`[`, a closer, a folded `{ … 4 }` or an inline `["a", "b"]`. */
  value: string;
  kind: 'string' | 'number' | 'literal' | 'punct';
  comma: boolean;
  /** Fold id of a container opener that can fold; `null` otherwise. */
  path: string | null;
  folded: boolean;
  /** Entries of a folded container. */
  size?: number;
  /** Items of a short array of scalars, shown on one line. */
  items?: { value: string; kind: 'string' | 'number' | 'literal' }[];
}

/** Longest one-line array of scalars, in characters; longer ones get a row per item. */
const INLINE_MAX = 60;

/** Parsed body, or `null` when the text is not JSON. */
export function parseJson(text: string): { value: unknown } | null {
  try {
    return { value: parse(text) };
  } catch {
    return null;
  }
}

/** The row as a line of pretty-printed JSON (without indentation); search runs over this text. */
export function rowText(row: TreeRow): string {
  return `${row.key === null ? '' : `${JSON.stringify(row.key)}: `}${row.value}${row.comma ? ',' : ''}`;
}

function isContainer(value: unknown): value is Record<string, unknown> | unknown[] {
  return value !== null && typeof value === 'object' && !isLosslessNumber(value);
}

function scalarKind(value: unknown): 'string' | 'number' | 'literal' {
  return typeof value === 'string' ? 'string' : isLosslessNumber(value) ? 'number' : 'literal';
}

/** Visible rows of `root` with the containers in `folded` collapsed to one row. */
export function flatten(root: unknown, folded: ReadonlySet<string>): TreeRow[] {
  const rows: TreeRow[] = [];
  const walk = (value: unknown, key: string | null, depth: number, comma: boolean, path: string) => {
    if (!isContainer(value)) {
      rows.push({ depth, key, value: stringify(value) ?? 'null', kind: scalarKind(value), comma, path: null, folded: false });
      return;
    }
    const array = Array.isArray(value);
    if (array && value.length > 0 && !value.some(isContainer)) {
      const items = value.map((v) => ({ value: stringify(v) ?? 'null', kind: scalarKind(v) }));
      const text = `[${items.map((i) => i.value).join(', ')}]`;
      if (text.length <= INLINE_MAX) {
        rows.push({ depth, key, value: text, kind: 'punct', comma, path: null, folded: false, items });
        return;
      }
    }
    const entries: [string | null, unknown][] = array ? value.map((v) => [null, v]) : Object.entries(value);
    const [open, close] = array ? ['[', ']'] : ['{', '}'];
    if (entries.length === 0) {
      rows.push({ depth, key, value: open + close, kind: 'punct', comma, path: null, folded: false });
      return;
    }
    // The root stays open: folding it would leave nothing to read.
    const foldable = depth > 0;
    const isFolded = foldable && folded.has(path);
    rows.push({
      depth,
      key,
      value: isFolded ? `${open} … ${entries.length} ${close}` : open,
      kind: 'punct',
      comma: isFolded && comma,
      path: foldable ? path : null,
      folded: isFolded,
      size: isFolded ? entries.length : undefined,
    });
    if (isFolded) return;
    entries.forEach(([k, v], i) =>
      walk(v, k, depth + 1, i < entries.length - 1, `${path}/${k === null ? i : JSON.stringify(k)}`),
    );
    rows.push({ depth, key: null, value: close, kind: 'punct', comma, path: null, folded: false });
  };
  walk(root, null, 0, false, '');
  return rows;
}
