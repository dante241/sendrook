import type { TreeNode } from './bindings';

export type PaletteRequest = { id: string; name: string; url: string; method: string; path: string[] };
export type PaletteCommand = { id: string; label: string; keywords?: string[] };
export type PaletteItem =
  | { kind: 'request'; request: PaletteRequest; score: number }
  | { kind: 'command'; command: PaletteCommand; score: number };

/** Every request of the tree, regardless of sidebar expansion; `path` = ancestor names. */
export function flattenRequests(tree: TreeNode | null): PaletteRequest[] {
  const out: PaletteRequest[] = [];
  const walk = (node: TreeNode, path: string[]) => {
    if (node.kind === 'Request') {
      out.push({ id: node.id, name: node.name, url: node.url ?? '', method: node.method ?? '', path });
      return;
    }
    const childPath = [...path, node.name];
    for (const child of node.children) walk(child, childPath);
  };
  if (tree) walk(tree, []);
  return out;
}

const EXACT = 1000;
const PREFIX = 500;
const CONTIGUOUS = 250;
const SCATTERED = 100;

/** Comparison-only form: no diacritics, lower case. Display text stays untouched. */
function normalize(text: string): string {
  return text.normalize('NFD').replace(/\p{M}/gu, '').replace(/đ/gi, 'd').toLowerCase();
}

const normCache = new Map<string, string>();
function norm(text: string): string {
  let n = normCache.get(text);
  if (n === undefined) {
    if (normCache.size > 50_000) normCache.clear();
    n = normalize(text);
    normCache.set(text, n);
  }
  return n;
}

/** Score of one token against one normalized field; 0 = no match. */
function tokenScore(token: string, field: string): number {
  if (field === token) return EXACT;
  const at = field.indexOf(token);
  if (at === 0) return PREFIX;
  if (at > 0) return CONTIGUOUS;
  let i = 0;
  for (let k = 0; k < field.length && i < token.length; k++) if (field[k] === token[i]) i++;
  return i === token.length ? SCATTERED : 0;
}

/**
 * Sum over tokens of the best field score; 0 if any token matches no field. Several tokens that
 * together match a field exactly, as a prefix or contiguously (`dang nhap` in `Đăng nhập`) score
 * that tier for every token, so the whole phrase outranks the same tokens met apart.
 */
function score(tokens: string[], fields: string[]): number {
  let total = 0;
  for (const token of tokens) {
    let best = 0;
    for (const f of fields) {
      const s = tokenScore(token, f);
      if (s > best) best = s;
      if (best === EXACT) break;
    }
    if (best === 0) return 0;
    total += best;
  }
  if (tokens.length > 1) {
    const phrase = tokens.join(' ');
    for (const f of fields) {
      const s = tokenScore(phrase, f);
      if (s > SCATTERED) total = Math.max(total, s * tokens.length);
    }
  }
  return total;
}

const collator = new Intl.Collator();
const label = (item: PaletteItem) => (item.kind === 'request' ? item.request.name : item.command.label);
const itemId = (item: PaletteItem) => (item.kind === 'request' ? item.request.id : item.command.id);

function compare(a: PaletteItem, b: PaletteItem): number {
  if (a.score !== b.score) return b.score - a.score;
  const byName = collator.compare(label(a), label(b));
  if (byName !== 0) return byName;
  const ia = itemId(a);
  const ib = itemId(b);
  return ia < ib ? -1 : ia > ib ? 1 : 0;
}

/**
 * Fuzzy palette search. Whitespace-separated tokens must each match (subsequence,
 * accent/case-insensitive) the name or URL; score = sum of token scores.
 * `>` prefix → commands only; empty query → every command, no request.
 */
export function searchPalette(
  query: string,
  requests: readonly PaletteRequest[],
  commands: readonly PaletteCommand[],
  limit = 50,
): { items: PaletteItem[]; total: number } {
  const trimmed = query.trim();
  const commandsOnly = trimmed.startsWith('>');
  const tokens = normalize(commandsOnly ? trimmed.slice(1) : trimmed)
    .split(/\s+/)
    .filter(Boolean);

  const matches: PaletteItem[] = [];
  for (const command of commands) {
    const s = tokens.length === 0 ? 0 : score(tokens, [command.label, ...(command.keywords ?? [])].map(norm));
    if (tokens.length === 0 || s > 0) matches.push({ kind: 'command', command, score: s });
  }
  if (!commandsOnly && tokens.length > 0) {
    for (const request of requests) {
      const s = score(tokens, [norm(request.name), norm(request.url)]);
      if (s > 0) matches.push({ kind: 'request', request, score: s });
    }
  }

  return { items: topK(matches, limit), total: matches.length };
}

/** Best `limit` items in order without fully sorting large result sets. */
function topK(items: PaletteItem[], limit: number): PaletteItem[] {
  if (items.length <= limit) return items.sort(compare);
  // Only items scoring at least the limit-th best score can make the cut.
  const scores = items.map((i) => i.score).sort((a, b) => b - a);
  const threshold = scores[limit - 1];
  return items.filter((i) => i.score >= threshold).sort(compare).slice(0, limit);
}
