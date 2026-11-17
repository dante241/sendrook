// Design-token guard: component styles (Svelte `<style>` blocks, `style=` / `style:` attributes) and the
// CodeMirror theme may only take colours, sizes, fonts, radii, shadows and durations from tokens.css.
// Also pins the token sheet itself and the app-wide rules in base.css.

import { parse } from 'svelte/compiler';
import { describe, expect, it } from 'vitest';

type Fs = {
  existsSync(path: URL): boolean;
  readFileSync(path: URL, encoding: 'utf8'): string;
  readdirSync(path: string, options: { recursive: true }): string[];
};
// Vitest blanks CSS imports (even `?raw`), so the style sheets are read from disk.
const getBuiltin = (id: string) =>
  (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(id);
const fs = getBuiltin('node:fs') as Fs;
function readSheet(name: string): string {
  const url = new URL(name, import.meta.url);
  return fs.existsSync(url) ? fs.readFileSync(url, 'utf8') : '';
}

const TOKENS_CSS = readSheet('./tokens.css');
const BASE_CSS = readSheet('./base.css');

const components = import.meta.glob('/src/**/*.svelte', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;
const cmSources = import.meta.glob(['/src/lib/cm/*.ts', '!/src/lib/cm/*.test.ts'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;
const entry = import.meta.glob('/src/main.ts', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;

/** Every directory directly under `src/lib/components/` holding at least one Svelte file (at any depth). */
function sourceTrees(paths: string[]): string[] {
  const dirs = paths.map((p) => /^\/src\/lib\/components\/([^/]+)\/.*\.svelte$/.exec(p)?.[1]);
  return [...new Set(dirs.filter((d): d is string => !!d))].sort();
}

const SOURCE_TREES = sourceTrees(Object.keys(components));

/** Set on `<html>` at runtime from the user's settings, not declared in tokens.css. */
const RUNTIME_VARIABLES = ['--editor-font', '--editor-font-size', '--ui-zoom'];

/** Measured geometry written inline at runtime: allowed only for this file and these properties. */
const RUNTIME_GEOMETRY: Record<string, string[]> = {
  'App.svelte': ['inline-size'],
  'lib/components/common/VirtualList.svelte': ['block-size', 'inset-block-start'],
  'lib/components/kv/KvTable.svelte': ['left', 'top', 'inset-inline-start', 'inset-block-start', 'min-inline-size'],
  'lib/components/layout/SplitPane.svelte': ['flex-basis'],
  'lib/components/sent/SentPanel.svelte': ['margin-inline-start', 'inline-size'],
  'lib/components/sidebar/Sidebar.svelte': ['padding-inline-start'],
  'lib/components/template/TemplateOverlay.svelte': ['translate', 'inline-size'],
  'lib/components/viewer/BodyView.svelte': ['padding-inline-start'],
  'lib/components/viewer/VirtualLines.svelte': ['padding-block-start', 'padding-block-end', 'min-inline-size'],
};

// prettier-ignore
const NAMED_COLORS = new Set([
  'aliceblue', 'antiquewhite', 'aqua', 'aquamarine', 'azure', 'beige', 'bisque', 'black', 'blanchedalmond', 'blue',
  'blueviolet', 'brown', 'burlywood', 'cadetblue', 'chartreuse', 'chocolate', 'coral', 'cornflowerblue', 'cornsilk',
  'crimson', 'cyan', 'darkblue', 'darkcyan', 'darkgoldenrod', 'darkgray', 'darkgreen', 'darkgrey', 'darkkhaki',
  'darkmagenta', 'darkolivegreen', 'darkorange', 'darkorchid', 'darkred', 'darksalmon', 'darkseagreen',
  'darkslateblue', 'darkslategray', 'darkslategrey', 'darkturquoise', 'darkviolet', 'deeppink', 'deepskyblue',
  'dimgray', 'dimgrey', 'dodgerblue', 'firebrick', 'floralwhite', 'forestgreen', 'fuchsia', 'gainsboro',
  'ghostwhite', 'gold', 'goldenrod', 'gray', 'green', 'greenyellow', 'grey', 'honeydew', 'hotpink', 'indianred',
  'indigo', 'ivory', 'khaki', 'lavender', 'lavenderblush', 'lawngreen', 'lemonchiffon', 'lightblue', 'lightcoral',
  'lightcyan', 'lightgoldenrodyellow', 'lightgray', 'lightgreen', 'lightgrey', 'lightpink', 'lightsalmon',
  'lightseagreen', 'lightskyblue', 'lightslategray', 'lightslategrey', 'lightsteelblue', 'lightyellow', 'lime',
  'limegreen', 'linen', 'magenta', 'maroon', 'mediumaquamarine', 'mediumblue', 'mediumorchid', 'mediumpurple',
  'mediumseagreen', 'mediumslateblue', 'mediumspringgreen', 'mediumturquoise', 'mediumvioletred', 'midnightblue',
  'mintcream', 'mistyrose', 'moccasin', 'navajowhite', 'navy', 'oldlace', 'olive', 'olivedrab', 'orange',
  'orangered', 'orchid', 'palegoldenrod', 'palegreen', 'paleturquoise', 'palevioletred', 'papayawhip', 'peachpuff',
  'peru', 'pink', 'plum', 'powderblue', 'purple', 'rebeccapurple', 'red', 'rosybrown', 'royalblue', 'saddlebrown',
  'salmon', 'sandybrown', 'seagreen', 'seashell', 'sienna', 'silver', 'skyblue', 'slateblue', 'slategray',
  'slategrey', 'snow', 'springgreen', 'steelblue', 'tan', 'teal', 'thistle', 'tomato', 'turquoise', 'violet',
  'wheat', 'white', 'whitesmoke', 'yellow', 'yellowgreen',
]);

const TOKEN_REF = /var\(\s*(--[\w-]+)\s*\)/g;
const VAR_NAME = /var\(\s*(--[\w-]+)/g;
const COLOR_FUNCTION = /(?<![\w-])(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\(/i;
const HEX_COLOR = /#[0-9a-f]{3,8}\b/i;
const LENGTH = /(?<![\w.#-])-?(\d+\.?\d*|\.\d+)(px|rem|em|ch)\b/gi;
const DURATION = /(?<![\w.#-])(\d+\.?\d*|\.\d+)m?s\b/i;
const FONT_PROPERTIES = new Set(['font', 'font-family', 'font-size', 'font-weight', 'line-height']);
const GLOBAL_KEYWORDS = new Set(['inherit', 'initial', 'unset', 'revert']);

const withoutStrings = (value: string) => value.replace(/"[^"]*"|'[^']*'/g, ' ');
const withoutTokens = (value: string) => withoutStrings(value).replace(TOKEN_REF, ' ');
const clean = (value: string) => value.replace(/!important/i, '').trim();

function hasColorLiteral(value: string): boolean {
  const bare = withoutTokens(value);
  if (HEX_COLOR.test(bare) || COLOR_FUNCTION.test(bare)) return true;
  return (bare.match(/[a-z]+/gi) ?? []).some((word) => NAMED_COLORS.has(word.toLowerCase()));
}

/** Words left once token references, separators and the allowed keywords are removed. */
function leftovers(value: string, allowed: Set<string>): string[] {
  return withoutTokens(value)
    .split(/[\s,/]+/)
    .filter((word) => word && !allowed.has(word.toLowerCase()));
}

/** Whether a declaration bypasses the tokens with a literal value. */
function hardCoded(property: string, value: string): boolean {
  const p = property.toLowerCase();
  if (p.startsWith('--')) return true;
  if (hasColorLiteral(value)) return true;
  if (p === 'cursor' && /\bpointer\b/i.test(value)) return true;
  if (FONT_PROPERTIES.has(p)) return /["']/.test(value) || leftovers(value, GLOBAL_KEYWORDS).length > 0;
  if (/radius$/.test(p) || p === 'box-shadow') {
    return leftovers(value, new Set([...GLOBAL_KEYWORDS, 'none', '0', 'inset'])).length > 0;
  }
  if (/^(transition|animation)/.test(p) && DURATION.test(withoutTokens(value))) return true;
  for (const [match, number] of withoutTokens(value).matchAll(LENGTH)) {
    if (Number(number) === 0) continue;
    if (/^(border|outline)/.test(p) && match === '1px') continue;
    return true;
  }
  return false;
}

type Node = { type?: string; start?: number; end?: number; [key: string]: unknown };
type Declaration = { property: string; value: string; line: number; selectors: string[]; media: string[] };
type Block = { selectors: string[]; media: string[]; declarations: Declaration[] };

const lineAt = (source: string, offset: number) => source.slice(0, offset).split('\n').length;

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

/** Declaration blocks of a parsed style sheet, with their selectors and enclosing media queries. */
function cssBlocks(source: string, sheet: Node | null | undefined): Block[] {
  const blocks: Block[] = [];
  const walk = (nodes: Node[], selectors: string[], media: string[]) => {
    const own: Declaration[] = [];
    for (const node of nodes) {
      if (node.type === 'Declaration') {
        own.push({
          property: String(node.property),
          value: String(node.value).trim(),
          line: lineAt(source, Number(node.start)),
          selectors,
          media,
        });
      } else if (node.type === 'Rule') {
        const prelude = node.prelude as Node;
        const block = node.block as Node;
        walk(block.children as Node[], splitList(source.slice(Number(prelude.start), Number(prelude.end))), media);
      } else if (node.type === 'Atrule' && node.block) {
        const inner = node.name === 'media' ? [...media, String(node.prelude)] : media;
        walk((node.block as Node).children as Node[], selectors, inner);
      }
    }
    if (own.length) blocks.push({ selectors, media, declarations: own });
  };
  if (sheet) walk(sheet.children as Node[], [], []);
  return blocks;
}

function sheetBlocks(css: string): Block[] {
  const source = `<style>${css}</style>`;
  return cssBlocks(source, parse(source, { modern: true }).css as unknown as Node);
}

const isFocusSelector = (selector: string) => selector.includes(':focus-visible') || selector.includes('cm-focused');

/** An outline removed from a focus state without drawing the focus-ring token instead. */
function dropsFocusRing(block: Block, declaration: Declaration): boolean {
  if (!/^outline(-style)?$/.test(declaration.property) || !/^(none|0)$/.test(clean(declaration.value))) return false;
  if (!block.selectors.some(isFocusSelector)) return false;
  return !block.declarations.some((d) => d.value.includes('var(--color-focus-ring)'));
}

function undefinedTokens(path: string, line: number, value: string, known: Set<string>): string[] {
  return [...value.matchAll(VAR_NAME)]
    .filter(([, name]) => !known.has(name))
    .map(([, name]) => `${path}:${line} ${name} undefined`);
}

/** Hard-coded declarations of `blocks`, plus undefined token references when `known` is given. */
function blockViolations(path: string, blocks: Block[], known: Set<string> | null): string[] {
  return blocks.flatMap((block) =>
    block.declarations.flatMap((d) => [
      ...(hardCoded(d.property, d.value) || dropsFocusRing(block, d)
        ? [`${path}:${d.line} ${d.property} ${d.value}`]
        : []),
      ...(known ? undefinedTokens(path, d.line, d.value, known) : []),
    ]),
  );
}

const PLACEHOLDER = '\u0000';

/** Text of an attribute value, with each `{expression}` replaced by a placeholder. */
function attributeText(value: unknown): string {
  if (value === true) return PLACEHOLDER;
  const parts = (Array.isArray(value) ? value : [value]) as Node[];
  return parts.map((part) => (part.type === 'Text' ? String(part.data) : PLACEHOLDER)).join('');
}

/** Style violations of one Svelte component; `known` holds the custom properties that may be referenced. */
function styleViolations(path: string, source: string, known: Set<string>): string[] {
  const ast = parse(source, { modern: true });
  const geometry = RUNTIME_GEOMETRY[path.replace(/^\/?src\//, '')] ?? [];
  const inline: { property: string; text: string; line: number }[] = [];
  const walk = (value: unknown): void => {
    if (Array.isArray(value)) return value.forEach(walk);
    if (!value || typeof value !== 'object') return;
    const node = value as Node;
    if (Array.isArray(node.attributes)) {
      for (const attr of node.attributes as Node[]) {
        const line = lineAt(source, Number(attr.start));
        if (attr.type === 'StyleDirective') {
          inline.push({ property: String(attr.name), text: attributeText(attr.value), line });
        } else if (attr.type === 'Attribute' && attr.name === 'style') {
          for (const decl of attributeText(attr.value).split(';')) {
            const colon = decl.indexOf(':');
            if (colon < 0) {
              if (decl.trim()) inline.push({ property: 'style', text: decl.trim(), line });
              continue;
            }
            inline.push({ property: decl.slice(0, colon).trim(), text: decl.slice(colon + 1).trim(), line });
          }
        }
      }
    }
    for (const [key, child] of Object.entries(node)) if (key !== 'expression' && key !== 'metadata') walk(child);
  };
  walk(ast.fragment);

  // Custom properties this file sets as runtime geometry are defined for its own rules.
  const scope = new Set(known);
  for (const s of inline) if (s.property.startsWith('--') && geometry.includes(s.property)) scope.add(s.property);

  const found: string[] = [];
  for (const s of inline) {
    const shown = s.text.replaceAll(PLACEHOLDER, '{…}');
    const runtime = s.text.includes(PLACEHOLDER);
    const bad = runtime ? !geometry.includes(s.property) : hardCoded(s.property, s.text);
    if (bad) found.push(`${path}:${s.line} ${s.property} ${shown}`);
    found.push(...undefinedTokens(path, s.line, s.text, scope));
  }
  found.push(...blockViolations(path, cssBlocks(source, ast.css as unknown as Node), scope));
  return found;
}

const kebab = (key: string) => key.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`);

/** Style violations of a TypeScript module: every object literal is read as a CSS block keyed by its selector. */
function scriptViolations(path: string, source: string, known: Set<string>): string[] {
  const wrapped = `<script lang="ts">${source}</script>`;
  const program = (parse(wrapped, { modern: true }).instance as unknown as Node).content;
  const blocks: Block[] = [];
  const found: string[] = [];
  const staticString = (node: Node): string | null => {
    if (node.type === 'Literal' && typeof node.value === 'string') return node.value;
    if (node.type === 'TemplateLiteral') {
      return (node.quasis as { value: { cooked: string } }[]).map((q) => q.value.cooked).join(PLACEHOLDER);
    }
    return null;
  };
  const walk = (value: unknown, selector: string): void => {
    if (Array.isArray(value)) return value.forEach((v) => walk(v, selector));
    if (!value || typeof value !== 'object') return;
    const node = value as Node;
    const text = staticString(node);
    if (text !== null) found.push(...undefinedTokens(path, lineAt(wrapped, Number(node.start)), text, known));
    if (node.type === 'ObjectExpression') {
      const block: Block = { selectors: [selector], media: [], declarations: [] };
      for (const prop of node.properties as Node[]) {
        const key = prop.key as Node | undefined;
        const name = prop.type === 'Property' && !prop.computed && key ? String(key.name ?? key.value) : null;
        const propValue = prop.value as Node | undefined;
        const literal = name !== null && propValue ? staticString(propValue) : null;
        if (name !== null && literal !== null) {
          const line = lineAt(wrapped, Number(propValue?.start));
          found.push(...undefinedTokens(path, line, literal, known));
          block.declarations.push({ property: kebab(name), value: literal, line, selectors: [selector], media: [] });
        } else if (name !== null && propValue?.type === 'ObjectExpression') {
          walk(propValue, name);
        } else {
          walk(prop, selector);
        }
      }
      if (block.declarations.length) blocks.push(block);
      return;
    }
    for (const [key, child] of Object.entries(node)) if (key !== 'loc' && key !== 'metadata') walk(child, selector);
  };
  walk(program, '');
  // Token references in strings were already checked while walking.
  return [...found, ...blockViolations(path, blocks, null)];
}

function tokenNames(css: string): Set<string> {
  const names = sheetBlocks(css).flatMap((b) => b.declarations.map((d) => d.property));
  return new Set(names.filter((p) => p.startsWith('--')));
}

const KNOWN = new Set([...tokenNames(TOKENS_CSS), ...RUNTIME_VARIABLES]);

function treeFiles(tree: string): Record<string, string> {
  if (tree === 'app') return Object.fromEntries(Object.entries(components).filter(([p]) => p === '/src/App.svelte'));
  if (tree === 'cm') return cmSources;
  const prefix = `/src/lib/components/${tree}/`;
  return Object.fromEntries(Object.entries(components).filter(([p]) => p.startsWith(prefix)));
}

function filesViolations(files: Record<string, string>): string[] {
  return Object.entries(files).flatMap(([path, source]) =>
    path.endsWith('.ts') ? scriptViolations(path, source, KNOWN) : styleViolations(path, source, KNOWN),
  );
}

const treeViolations = (tree: string) => filesViolations(treeFiles(tree));

const FILE = '/src/lib/components/demo/Demo.svelte';
const rule = (declaration: string) => `<div class="x"></div>\n<style>\n  .x { ${declaration} }\n</style>`;

/** Contract token names that tokens.css must define in `:root`. */
const CONTRACT_TOKENS = [
  ...[
    'bg',
    'app-bg',
    'surface',
    'surface-2',
    'sidebar',
    'text',
    'text-muted',
    'border',
    'border-strong',
    'accent',
    'accent-text',
    'on-accent-light',
    'on-accent-dark',
    'focus-ring',
    'danger',
    'selection',
    'backdrop',
    'search',
    'search-current',
    'preview-canvas',
    ...['get', 'post', 'put', 'patch', 'delete', 'head', 'options', 'other'].map((m) => `method-${m}`),
    ...['2xx', '3xx', '4xx', '5xx'].map((s) => `status-${s}`),
    ...[
      'key',
      'string',
      'number',
      'boolean',
      'null',
      'keyword',
      'comment',
      'punctuation',
      'tag',
      'attribute',
      'invalid',
    ].map((s) => `syntax-${s}`),
  ].map((c) => `--color-${c}`),
  '--font-ui',
  '--font-mono',
  '--font-size-chrome',
  '--font-size-small',
  '--font-size-large',
  '--font-weight-regular',
  '--font-weight-medium',
  '--font-weight-semibold',
  '--line-height-tight',
  '--line-height-normal',
  '--line-height-code',
  ...[1, 2, 3, 4, 5, 6, 7, 8].map((n) => `--space-${n}`),
  '--radius-sm',
  '--radius-md',
  '--radius-lg',
  '--radius-round',
  '--border-width',
  '--shadow-popover',
  '--shadow-modal',
  '--duration-fast',
  '--duration-normal',
  '--ease-out',
  '--z-dropdown',
  '--z-modal',
  '--z-toast',
  '--titlebar-height',
  '--traffic-light-inset',
  '--sidebar-width-default',
  '--size-row-tree',
  '--size-row-line',
  '--size-control',
  '--indent-step',
];

const isDark = (selector: string) => /\[data-theme=(['"]?)dark\1\]/.test(selector);
const REDUCED_MOTION = /prefers-reduced-motion:\s*reduce/;

/** Declarations of top-level (no media query) rules matching `pick`, later ones winning. */
function topLevel(css: string, pick: (selector: string) => boolean): Map<string, string> {
  const out = new Map<string, string>();
  for (const block of sheetBlocks(css)) {
    if (block.media.length || !block.selectors.some(pick)) continue;
    for (const d of block.declarations) out.set(d.property, clean(d.value));
  }
  return out;
}

function milliseconds(value: string): number | null {
  const m = /^(\d+\.?\d*|\.\d+)(ms|s)$/.exec(clean(value));
  if (!m) return null;
  return Number(m[1]) * (m[2] === 's' ? 1000 : 1);
}

/** Motion tokens that are too slow, or not zeroed under `prefers-reduced-motion: reduce`. */
function durationProblems(css: string): string[] {
  const problems: string[] = [];
  const declared = new Set<string>();
  const zeroed = new Set<string>();
  for (const block of sheetBlocks(css)) {
    const reduced = block.media.some((q) => REDUCED_MOTION.test(q));
    for (const d of block.declarations) {
      if (!d.property.startsWith('--duration-')) continue;
      const ms = milliseconds(d.value);
      if (reduced) {
        if (ms === 0) zeroed.add(d.property);
        else problems.push(`${d.line} ${d.property}: ${d.value} under reduced motion`);
      } else {
        declared.add(d.property);
        if (ms === null || ms > 200) problems.push(`${d.line} ${d.property}: ${d.value}`);
      }
    }
  }
  for (const name of declared) if (!zeroed.has(name)) problems.push(`${name} not 0ms under reduced motion`);
  return problems;
}

describe('detector', () => {
  it('reports a literal colour with its file, line, property and value', () => {
    expect(styleViolations(FILE, rule('color: #fff'), KNOWN)).toEqual([`${FILE}:3 color #fff`]);
  });

  it.each([
    'padding: 12px',
    'transition: color 150ms',
    'font-family: Arial',
    'font-family: "Arial"',
    "font-family: var(--font-ui), 'Helvetica Neue'",
    'box-shadow: 0 1px 2px black',
    'cursor: pointer',
    'margin: 1rem',
    'gap: 0.5em',
    'inline-size: 10ch',
    'color: hsl(0 0% 50%)',
    'background: rgba(0,0,0,.5)',
    'color: red',
    'font-weight: 600',
    'line-height: 1.4',
    'border-radius: 4px',
    'color: oklch(0.5 0.1 200)',
    '--foo: 12px',
  ])('reports `%s` once', (declaration) => {
    const found = styleViolations(FILE, rule(declaration), KNOWN);
    expect(found).toHaveLength(1);
    expect(found[0]).toMatch(new RegExp(`^${FILE}:3 `));
  });

  it('reports a literal in a style attribute', () => {
    expect(styleViolations(FILE, '<p style="color: #000">{x}</p>', KNOWN)).toEqual([`${FILE}:1 color #000`]);
  });

  it.each([
    'color: var(--color-text)',
    'border: 1px solid var(--color-border)',
    'margin: 0',
    'color: currentColor',
    'background: transparent',
    'transition: background-color var(--duration-fast) var(--ease-out)',
    'font-size: var(--font-size-small)',
    'font-family: var(--font-mono)',
  ])('accepts `%s`', (declaration) => {
    expect(styleViolations(FILE, rule(declaration), KNOWN)).toEqual([]);
  });

  it('names an undefined token with its file and line', () => {
    expect(styleViolations(FILE, rule('color: var(--color-nope)'), KNOWN)).toEqual([
      `${FILE}:3 --color-nope undefined`,
    ]);
  });

  it('allows runtime geometry only in the listed file and property', () => {
    const split = '<div style:flex-basis="{share * 100}%"></div>';
    expect(styleViolations('/src/lib/components/layout/SplitPane.svelte', split, KNOWN)).toEqual([]);
    expect(styleViolations('/src/lib/components/tabs/TabBar.svelte', split, KNOWN)).toHaveLength(1);
    const other = '<div style:inline-size="{share}px"></div>';
    expect(styleViolations('/src/lib/components/layout/SplitPane.svelte', other, KNOWN)).toHaveLength(1);
  });

  it('requires the focus-ring token wherever a focus outline is removed', () => {
    const bare = '<button>{x}</button>\n<style>\n  button:focus-visible { outline: none }\n</style>';
    expect(styleViolations(FILE, bare, KNOWN)).toEqual([`${FILE}:3 outline none`]);
    const ring = 'outline: none; box-shadow: 0 0 0 var(--border-width) var(--color-focus-ring)';
    const drawn = `<button>{x}</button>\n<style>\n  button:focus-visible { ${ring} }\n</style>`;
    expect(styleViolations(FILE, drawn, KNOWN)).toEqual([]);
  });

  it('reads CodeMirror theme objects like component rules', () => {
    const theme = [
      "import { EditorView } from '@codemirror/view';",
      'const delay = { delay: 250 };',
      'export const theme = EditorView.theme({',
      "  '&': { fontSize: '13px', color: 'var(--color-text)' },",
      "  '&.cm-focused': { outline: 'none' },",
      "  '.cm-gutters': { borderInlineEnd: '1px solid var(--color-border)', color: 'var(--color-gone)' },",
      '});',
    ].join('\n');
    expect(scriptViolations('/src/lib/cm/demo.ts', theme, KNOWN).sort()).toEqual(
      [
        '/src/lib/cm/demo.ts:4 font-size 13px',
        '/src/lib/cm/demo.ts:5 outline none',
        '/src/lib/cm/demo.ts:6 --color-gone undefined',
      ].sort(),
    );
    const ok = "export const t = { '&.cm-focused': { outline: 'var(--border-width) solid var(--color-focus-ring)' } };";
    expect(scriptViolations('/src/lib/cm/demo.ts', ok, KNOWN)).toEqual([]);
  });

  it('every Svelte file under src belongs to one source tree', () => {
    const paths = Object.keys(components);
    expect(paths.length).toBeGreaterThan(0);
    expect(Object.keys(cmSources).length).toBeGreaterThan(0);
    const orphans = paths.filter(
      (p) => p !== '/src/App.svelte' && !SOURCE_TREES.some((t) => p.startsWith(`/src/lib/components/${t}/`)),
    );
    expect(orphans).toEqual([]);
  });

  it('ac24_e: every directory under src/lib/components with a Svelte file is a guarded source tree', () => {
    const { fileURLToPath } = getBuiltin('node:url') as { fileURLToPath(url: string): string };
    const { join } = getBuiltin('node:path') as { join(...parts: string[]): string };
    // Joined by hand: Vite rewrites `new URL('<relative>', import.meta.url)` into a served asset URL.
    const dir = join(fileURLToPath(import.meta.url), '..', '..', 'components');
    const onDisk = fs
      .readdirSync(dir, { recursive: true })
      .map((p) => `/src/lib/components/${String(p).replaceAll('\\', '/')}`);
    const expected = sourceTrees(onDisk);
    expect(expected.length).toBeGreaterThan(0);
    expect(SOURCE_TREES).toEqual(expected);
  });

  it('ac24_e: new component directories are discovered without listing them', () => {
    const paths = [
      '/src/lib/components/palette/CommandPalette.svelte',
      '/src/lib/components/console/ConsolePanel.svelte',
      '/src/lib/components/docs/MarkdownView.svelte',
      '/src/lib/components/examples/nested/ExampleList.svelte',
      '/src/lib/components/scripts-only/helper.ts',
      '/src/App.svelte',
    ];
    expect(sourceTrees(paths)).toEqual(['console', 'docs', 'examples', 'palette']);
  });

  it('ac24_e: a literal colour in a file of a new directory fails the guard with <file>:<line>', () => {
    const file = '/src/lib/components/palette/PaletteRow.svelte';
    const files = {
      [file]: rule('color: #fff'),
      '/src/lib/components/console/Ok.svelte': rule('color: var(--color-text)'),
    };
    expect(filesViolations(files)).toEqual([`${file}:3 color #fff`]);
    expect(sourceTrees(Object.keys(files))).toEqual(['console', 'palette']);
  });

  describe('token sheet', () => {
    const root = topLevel(TOKENS_CSS, (s) => s === ':root');
    const dark = topLevel(TOKENS_CSS, isDark);

    it('tokens.css defines every contract token in :root', () => {
      expect(TOKENS_CSS).not.toBe('');
      expect(CONTRACT_TOKENS.filter((name) => !root.has(name))).toEqual([]);
    });

    it.each([
      '--color-diff-insert-bg',
      '--color-diff-delete-bg',
      '--color-palette-selected',
      '--color-console-error',
      '--color-console-warn',
      '--color-text-disabled',
    ])('ac24_a: %s is an OKLCH colour in :root and [data-theme=dark]', (name) => {
      expect(root.get(name) ?? '', ':root').toMatch(/^oklch\([^()]*\)$/i);
      expect(dark.get(name) ?? '', '[data-theme=dark]').toMatch(/^oklch\([^()]*\)$/i);
    });

    it('every colour token is redefined for [data-theme=dark]', () => {
      const colors = [...root.keys()].filter((name) => name.startsWith('--color-'));
      expect(colors.length).toBeGreaterThan(0);
      expect(colors.filter((name) => !dark.has(name))).toEqual([]);
    });

    it('every colour value is OKLCH, transparent or an alias', () => {
      expect(TOKENS_CSS).not.toBe('');
      const bad = sheetBlocks(TOKENS_CSS)
        .flatMap((b) => b.declarations)
        .filter((d) =>
          d.property.startsWith('--color-')
            ? !/^(oklch\([^()]*\)|transparent|var\(--[\w-]+\))$/i.test(clean(d.value))
            : hasColorLiteral(d.value.replace(/oklch\([^()]*\)/gi, ' ')),
        )
        .map((d) => `${d.line} ${d.property}: ${d.value}`);
      expect(bad).toEqual([]);
    });

    it('the UI font starts with the system stack and keeps the Windows, Linux and CJK fallbacks', () => {
      const stack = (root.get('--font-ui') ?? '').replaceAll("'", '"').split(',').map((f) => f.trim());
      expect(stack.slice(0, 4)).toEqual(['-apple-system', 'BlinkMacSystemFont', '"SF Pro Text"', 'system-ui']);
      const generic = stack.indexOf('sans-serif');
      expect(generic).toBeGreaterThan(0);
      for (const fallback of ['"Segoe UI"', '"Noto Sans"', '"Noto Sans CJK SC"']) {
        expect(stack.indexOf(fallback)).toBeGreaterThan(3);
        expect(stack.indexOf(fallback)).toBeLessThan(generic);
      }
      expect(root.get('--font-size-chrome')).toBe('13px');
    });

    it('motion tokens stay within 200ms and drop to 0ms under reduced motion', () => {
      expect(root.get('--duration-fast')).toBe('150ms');
      expect(root.get('--duration-normal')).toBe('200ms');
      expect(durationProblems(TOKENS_CSS)).toEqual([]);
    });

    it('rejects a motion token slower than 200ms or not zeroed under reduced motion', () => {
      const slow = [
        ':root { --duration-fast: 150ms; --duration-slow: 250ms; }',
        '@media (prefers-reduced-motion: reduce) { :root { --duration-fast: 0ms; --duration-slow: 0ms; } }',
      ].join('\n');
      expect(durationProblems(slow)).toEqual(['1 --duration-slow: 250ms']);
      expect(durationProblems(':root { --duration-fast: 150ms; }')).toEqual([
        '--duration-fast not 0ms under reduced motion',
      ]);
    });
  });

  describe('global rules', () => {
    const merged = (selector: string, inMedia?: RegExp) => {
      const out = new Map<string, string>();
      for (const block of sheetBlocks(BASE_CSS)) {
        const scoped = inMedia ? block.media.some((q) => inMedia.test(q)) : block.media.length === 0;
        if (!scoped || !block.selectors.includes(selector)) continue;
        for (const d of block.declarations) out.set(d.property, clean(d.value));
      }
      return out;
    };

    it('the entry point imports tokens.css then base.css, once each, before mounting', () => {
      const main = entry['/src/main.ts'] ?? '';
      const imports = (file: string) => [...main.matchAll(new RegExp(`import\\s+['"]\\./lib/styles/${file}['"]`, 'g'))];
      expect(imports('tokens\\.css')).toHaveLength(1);
      expect(imports('base\\.css')).toHaveLength(1);
      const tokens = imports('tokens\\.css')[0].index;
      const base = imports('base\\.css')[0].index;
      const mount = main.search(/\bmount\(/);
      expect(tokens).toBeLessThan(base);
      expect(mount).toBeGreaterThan(base);
    });

    it('body uses the UI font at chrome size, unselectable with the default cursor', () => {
      expect(BASE_CSS).not.toBe('');
      const body = merged('body');
      expect(body.get('font-family')).toBe('var(--font-ui)');
      expect(body.get('font-size')).toBe('var(--font-size-chrome)');
      expect(body.get('user-select')).toBe('none');
      expect(body.get('-webkit-user-select')).toBe('none');
      expect(body.get('cursor')).toBe('default');
    });

    it.each(['input', 'textarea', '[contenteditable]', '.cm-content', '[data-selectable]'])(
      '%s is selectable with a text cursor',
      (selector) => {
        const rules = merged(selector);
        expect(rules.get('user-select')).toBe('text');
        expect(rules.get('-webkit-user-select')).toBe('text');
        expect(rules.get('cursor')).toBe('text');
      },
    );

    it('base.css never uses a pointer cursor and references only defined tokens', () => {
      expect(BASE_CSS).not.toBe('');
      const found = sheetBlocks(BASE_CSS)
        .flatMap((b) => b.declarations)
        .flatMap((d) => [
          ...(d.property === 'cursor' && /\bpointer\b/.test(d.value) ? [`${d.line} cursor: ${d.value}`] : []),
          ...undefinedTokens('base.css', d.line, d.value, KNOWN),
        ]);
      expect(found).toEqual([]);
    });

    it('the keyboard focus outline is drawn with the focus-ring token at a token width', () => {
      const focus = new Map([...merged(':focus-visible'), ...merged('*:focus-visible')]);
      const outline = focus.get('outline') ?? '';
      expect(outline).toContain('var(--color-focus-ring)');
      expect(outline).toMatch(/var\(--(?!color-focus-ring)[\w-]+\)/);
      expect([...outline.matchAll(LENGTH)]).toEqual([]);
    });

    it('theme colour transitions run only once the theme is ready, at the normal duration', () => {
      const transitions = sheetBlocks(BASE_CSS)
        .filter((b) => !b.media.some((q) => REDUCED_MOTION.test(q)))
        .flatMap((b) => b.declarations)
        .filter((d) => d.property.startsWith('transition'));
      expect(transitions.length).toBeGreaterThan(0);
      for (const d of transitions) {
        const where = `${d.line} ${d.selectors.join(', ')}`;
        expect(d.selectors.every((s) => s.includes('[data-theme-ready]')), where).toBe(true);
        expect(d.value).not.toMatch(/\ball\b/);
        if (d.property === 'transition' || d.property === 'transition-duration') {
          expect(d.value).toContain('var(--duration-normal)');
        }
      }
    });

    it('reduced motion zeroes every animation and transition and stops smooth scrolling', () => {
      for (const selector of ['*', '*::before', '*::after']) {
        const rules = merged(selector, REDUCED_MOTION);
        expect(rules.get('animation-duration'), selector).toBe('0ms');
        expect(rules.get('transition-duration'), selector).toBe('0ms');
        expect(rules.get('scroll-behavior'), selector).toBe('auto');
      }
    });
  });
});

for (const tree of [...SOURCE_TREES, 'cm', 'app']) {
  describe(`source tree ${tree}`, () => {
    it('takes every style value from the design tokens', () => {
      expect(Object.keys(treeFiles(tree)).length).toBeGreaterThan(0);
      expect(treeViolations(tree)).toEqual([]);
    });
  });
}
