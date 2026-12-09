// The component layer of the design (components.css): the mac.css components with the app's selectors
// (`.mac` → `:root`, `.mac.dark` → `:root[data-theme='dark']`, `:where(.mac)` → `:where(:root)`), without
// the desktop mockup, and with the narrow response header that hides the size.

import { parse } from 'svelte/compiler';
import { describe, expect, it } from 'vitest';

type Node = { type?: string; start?: number; end?: number; [key: string]: unknown };
type Rule = { selectors: string[]; at: string[]; declarations: { property: string; value: string }[] };

// Vitest blanks CSS imports (even `?raw`), so the sheet is read from disk.
const getBuiltin = (id: string) =>
  (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(id);
const fs = getBuiltin('node:fs') as {
  existsSync(path: string): boolean;
  readFileSync(path: string, encoding: 'utf8'): string;
};
const { fileURLToPath } = getBuiltin('node:url') as { fileURLToPath(url: string): string };
const { join } = getBuiltin('node:path') as { join(...parts: string[]): string };
// Joined by hand: Vite rewrites `new URL('<relative>', import.meta.url)` into a served asset URL.
const path = join(fileURLToPath(import.meta.url), '..', 'components.css');
const CSS = fs.existsSync(path) ? fs.readFileSync(path, 'utf8') : '';

function splitList(list: string): string[] {
  const parts: string[] = [];
  let depth = 0;
  let current = '';
  for (const ch of list) {
    if (ch === '(' || ch === '[') depth++;
    if (ch === ')' || ch === ']') depth--;
    if (ch === ',' && depth === 0) {
      parts.push(current.trim());
      current = '';
    } else current += ch;
  }
  if (current.trim()) parts.push(current.trim());
  return parts;
}

/** Every style rule of the sheet with its selectors and enclosing at-rules (`@container (…)`, `@media (…)`). */
function rules(css: string): Rule[] {
  const source = `<style>${css}</style>`;
  const sheet = parse(source, { modern: true }).css as unknown as Node | null;
  const out: Rule[] = [];
  const walk = (nodes: Node[], at: string[]) => {
    for (const node of nodes) {
      if (node.type === 'Rule') {
        const prelude = node.prelude as Node;
        const block = node.block as Node;
        const declarations = (block.children as Node[])
          .filter((c) => c.type === 'Declaration')
          .map((c) => ({ property: String(c.property), value: String(c.value).trim() }));
        out.push({ selectors: splitList(source.slice(Number(prelude.start), Number(prelude.end))), at, declarations });
      } else if (node.type === 'Atrule' && node.block) {
        const prelude = String(node.prelude).replace(/\s+/g, ' ').trim();
        walk((node.block as Node).children as Node[], [...at, `@${String(node.name)} ${prelude}`]);
      }
    }
  };
  if (sheet) walk(sheet.children as Node[], []);
  return out;
}

const compact = (selector: string) => selector.replace(/\s+/g, ' ').trim();
const SHEET = rules(CSS);

describe('components.css', () => {
  it('exists with component rules', () => {
    expect(CSS).not.toBe('');
    expect(SHEET.length).toBeGreaterThan(0);
  });

  it('hides the response size in a container narrower than 640px', () => {
    const narrow = SHEET.filter((r) => r.at.some((a) => /^@container \(max-width: ?640px\)$/.test(a)));
    const hides = narrow.some(
      (r) =>
        r.selectors.some((s) => compact(s) === '.rstat .sz') &&
        r.declarations.some((d) => d.property === 'display' && d.value === 'none'),
    );
    expect(hides).toBe(true);
  });

  it('carries no desktop mockup selector', () => {
    const mockup = SHEET.flatMap((r) => r.selectors).filter((s) => /\.(mac|desk|mbar|tl)(?![\w-])/.test(s));
    expect(mockup).toEqual([]);
  });

  it("scopes the theme by the app's root: dark rules on :root[data-theme='dark'], base rules on :where(:root)", () => {
    const selectors = SHEET.flatMap((r) => r.selectors);
    expect(selectors.filter((s) => /\.dark(?![\w-])/.test(s))).toEqual([]);
    expect(selectors.some((s) => /^:root\[data-theme=(['"])dark\1\]\s/.test(s))).toBe(true);
    expect(selectors.some((s) => s.startsWith(':where(:root)'))).toBe(true);
  });
});
