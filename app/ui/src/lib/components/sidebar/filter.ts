// Sidebar filter: a node matches by its name or URL (accent- and case-insensitive substring) or, for a
// request, by its exact HTTP method. The parts of the name that match come back as UTF-16 ranges on
// the original name, so the row can wrap them in `<mark>`.

import type { TreeNode_Serialize } from '../../bindings';
import { fold } from '../../i18n/fold';

export type Range = [start: number, end: number];

export interface FilterMatch {
  match: boolean;
  /** Matched parts of the name, `[start, end)` in UTF-16 units of the original name, in order. */
  ranges: Range[];
}

type Matchable = Pick<TreeNode_Serialize, 'name' | 'url' | 'method'>;

/** Every non-overlapping occurrence of folded `key` in `name`, mapped back onto `name`. */
function nameRanges(name: string, key: string): Range[] {
  // Fold one code point at a time, remembering where in `name` each folded unit came from.
  let folded = '';
  const from: number[] = [];
  for (let i = 0; i < name.length; ) {
    const cp = name.codePointAt(i)!;
    const width = cp > 0xffff ? 2 : 1;
    const piece = fold(String.fromCodePoint(cp));
    for (let k = 0; k < piece.length; k++) from.push(i);
    folded += piece;
    i += width;
  }
  /** End of the original code point that starts at `at`, plus the combining marks that fold to nothing after it. */
  const endOf = (at: number) => {
    let end = at + (name.codePointAt(at)! > 0xffff ? 2 : 1);
    while (end < name.length && fold(String.fromCodePoint(name.codePointAt(end)!)) === '') end += name.codePointAt(end)! > 0xffff ? 2 : 1;
    return end;
  };
  const out: Range[] = [];
  for (let at = folded.indexOf(key); at >= 0 && key; at = folded.indexOf(key, at + key.length)) {
    out.push([from[at], endOf(from[at + key.length - 1])]);
  }
  return out;
}

/** Whether `node` matches `query`, and the parts of its name that do. An empty query matches everything. */
export function matchFilter(node: Matchable, query: string): FilterMatch {
  const trimmed = query.trim();
  if (!trimmed) return { match: true, ranges: [] };
  const key = fold(trimmed);
  const ranges = nameRanges(node.name, key);
  const match =
    ranges.length > 0 ||
    (node.url !== null && node.url !== undefined && fold(node.url).includes(key)) ||
    (node.method !== null && node.method !== undefined && trimmed.toUpperCase() === node.method);
  return { match, ranges };
}

/** `name` cut into plain and matched parts, in order. */
export function splitByRanges(name: string, ranges: Range[]): { text: string; hit: boolean }[] {
  const out: { text: string; hit: boolean }[] = [];
  let at = 0;
  for (const [start, end] of ranges) {
    if (start > at) out.push({ text: name.slice(at, start), hit: false });
    out.push({ text: name.slice(start, end), hit: true });
    at = end;
  }
  if (at < name.length) out.push({ text: name.slice(at), hit: false });
  return out;
}
