// JSON body as display rows of a foldable tree. Numbers stay exact (`lossless-json`), so a 64-bit
// id shows as received instead of rounded through a float.

import { isLosslessNumber, parse, stringify } from 'lossless-json';

export interface TreeRow {
  depth: number;
  /** Object key of the row, `null` for array items, closers and the root. */
  key: string | null;
  /** Value text: a scalar, an opener `{`/`[`, a closer, or a folded `{…}`. */
  value: string;
  kind: 'string' | 'number' | 'literal' | 'punct';
  comma: boolean;
  /** Fold id of a container opener that can fold; `null` otherwise. */
  path: string | null;
  folded: boolean;
}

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

/** Visible rows of `root` with the containers in `folded` collapsed to one row. */
export function flatten(root: unknown, folded: ReadonlySet<string>): TreeRow[] {
  const rows: TreeRow[] = [];
  const walk = (value: unknown, key: string | null, depth: number, comma: boolean, path: string) => {
    if (!isContainer(value)) {
      const kind = typeof value === 'string' ? 'string' : isLosslessNumber(value) ? 'number' : 'literal';
      rows.push({ depth, key, value: stringify(value) ?? 'null', kind, comma, path: null, folded: false });
      return;
    }
    const array = Array.isArray(value);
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
      value: isFolded ? `${open}…${close}` : open,
      kind: 'punct',
      comma: isFolded && comma,
      path: foldable ? path : null,
      folded: isFolded,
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
