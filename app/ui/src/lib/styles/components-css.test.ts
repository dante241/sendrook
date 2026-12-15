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

  /** Value of `property` for `selector` after the cascade of the top-level rules naming it exactly. */
  const effective = (selector: string, property: string) =>
    SHEET.filter((r) => r.at.length === 0 && r.selectors.some((s) => compact(s) === selector))
      .flatMap((r) => r.declarations)
      .filter((d) => d.property === property)
      .at(-1)?.value;

  it('draws every selected state in the one selected style: tint, accent text, semibold, no grey pill', () => {
    for (const on of ['.row.on', '.row.multi', '.tab.on', '.seg > .on']) {
      expect(effective(on, 'background'), on).toBe('var(--sel-bg)');
      expect(effective(on, 'color'), on).toBe('var(--sel-fg)');
      expect(effective(on, 'font-weight'), on).toBe('var(--fw-semibold)');
    }
  });

  it('draws a selected section tab as the lightest look: accent label over a 3:1 underline, no tint, no ring', () => {
    expect(effective('.utabs > button.on', 'color')).toBe('var(--sel-fg)');
    expect(effective('.utabs > button.on', 'font-weight')).toBe('var(--fw-semibold)');
    expect(effective('.utabs > button.on', 'background')).toBeUndefined();
    expect(effective('.utabs > button.on', 'box-shadow')).toBeUndefined();
    expect(effective('.utabs > button.on::after', 'background')).toBe('var(--sel-mark)');
    expect(effective('.utabs > button.on::after', 'inset-block-end')).toBe('0');
    expect(effective('.utabs > button.on::after', 'block-size')).toBe('var(--s05)');
  });

  it('starts folder and request names at one x in the tree; a depth step is the chevron column plus the gap', () => {
    // Row: [chevron column] gap [icon column] gap name; the indent per depth is `--indent-tree`.
    const gap = effective('.row', 'gap');
    expect(gap).toBe('var(--s2)');
    expect(effective('.side-tree .chevron', 'width')).toBe(`calc(var(--indent-tree) - ${gap})`);
    // The folder glyph's slot is as wide as the method badge, measured in the badge's font (`ch`).
    expect(effective('.side-tree .lead', 'width')).toBe(effective('.side-tree .meth', 'width'));
    expect(effective('.side-tree .lead', 'font-family')).toBe(effective('.meth', 'font-family'));
    expect(effective('.side-tree .lead', 'font-size')).toBe(effective('.meth', 'font-size'));
  });

  it('splits the sidebar section switcher into two equal halves with centred labels', () => {
    expect(effective('.seg.nav > *', 'flex')).toBe('1 1 0');
    expect(effective('.seg > *', 'justify-content')).toBe('center');
  });

  it('sizes each request tab to its label between 120 and 220px from the left, dropping the floor when crowded', () => {
    expect(effective('.tab', 'flex')).toBe('0 1 auto');
    expect(effective('.tab', 'min-width')).toBe('calc(var(--s1) * 30)');
    expect(effective('.tab', 'max-width')).toBe('calc(var(--s1) * 55)');
    expect(effective('.tabs:has(.tab:nth-child(6)) .tab', 'min-width')).toBe('0');
  });
});
