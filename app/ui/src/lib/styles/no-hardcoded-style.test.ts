// Design-token guard: component styles (Svelte `<style>` blocks, `style=` / `style:` attributes), the
// CodeMirror theme and the component layer components.css may only take colours, sizes, fonts, radii,
// shadows and durations from tokens.css. Hairlines are drawn with `var(--hairline)`, and a focus state that
// removes the outline draws the ring `box-shadow: 0 0 0 3px var(--focus)`. Also pins the token sheet itself
// and the app-wide rules in base.css.

import { parse } from 'svelte/compiler';
import { describe, expect, it } from 'vitest';
import { parseColor } from './color';

type Fs = {
  existsSync(path: URL): boolean;
  readFileSync(path: URL | string, encoding: 'utf8'): string;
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
const COMPONENTS_CSS = readSheet('./components.css');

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

/** Set on `<html>` at runtime from the user's settings and the color theme, not declared in tokens.css. */
const RUNTIME_VARIABLES = ['--editor-font', '--editor-font-size', '--ui-zoom', '--theme-font', '--theme-mono'];

/** Measured geometry written inline at runtime: allowed only for this file and these properties. */
const RUNTIME_GEOMETRY: Record<string, string[]> = {
  // The sidebar width the user dragged to.
  'App.svelte': ['inline-size', 'flex-basis'],
  // The Design System page draws each token by name.
  'dev/DesignSystem.svelte': ['background', 'font-size', 'inline-size', 'border-radius', 'box-shadow'],
  // The list opens under the pop-up face, as tall as the window leaves it.
  'lib/ui/MenuPopUp.svelte': ['left', 'top', 'max-block-size'],
  'lib/ui/VirtualList.svelte': ['block-size', 'inset-block-start'],
  'lib/components/kv/KvTable.svelte': ['left', 'top', 'inset-inline-start', 'inset-block-start', 'min-inline-size'],
  'lib/components/layout/SplitPane.svelte': ['flex-basis'],
  // Room for the traffic lights, only while the sidebar is hidden.
  'lib/components/layout/WindowToolbar.svelte': ['padding-inline-start'],
  // The passed / failed shares of the run's ratio bar.
  'lib/components/runner/RunResults.svelte': ['inline-size'],
  'lib/components/sent/TimelinePanel.svelte': ['margin-inline-start', 'inline-size'],
  // A tree row's depth indent, and the drag ghost that follows the pointer.
  'lib/components/sidebar/Sidebar.svelte': ['padding-inline-start', 'left', 'top'],
  // A theme's own colours: its swatch and its dot in the Extensions sidebar.
  'lib/components/extensions/ThemeSwatch.svelte': ['--swatch-side', '--swatch-main'],
  'lib/components/extensions/ExtSidebar.svelte': ['--theme-dot'],
  'lib/components/template/TemplateOverlay.svelte': ['translate'],
  // The suggestion list opens under the input it completes.
  'lib/components/template/TemplateSuggest.svelte': ['left', 'top'],
  // The variable card opens under the token it describes.
  'lib/components/template/VariableCard.svelte': ['left', 'top'],
  // The download progress of the update.
  'lib/components/update/UpdateSheet.svelte': ['inline-size'],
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

/** The keyboard focus ring: the one box-shadow layer allowed to carry a literal width. */
const FOCUS_RING = /^0 0 0 3px var\(--focus\)$/;
/** A half-pixel length written as a literal instead of `var(--hairline)`. */
const HALF_PIXEL = /(?<![\w.#-])0?\.5px\b/;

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
  if (/radius$/.test(p)) return leftovers(value, new Set([...GLOBAL_KEYWORDS, 'none', '0', 'inset'])).length > 0;
  if (p === 'box-shadow') {
    const allowed = new Set([...GLOBAL_KEYWORDS, 'none', '0', 'inset']);
    return splitList(clean(value)).some((layer) => !FOCUS_RING.test(layer) && leftovers(layer, allowed).length > 0);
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

/** An outline removed from a focus state without drawing the 3px focus ring instead. */
function dropsFocusRing(block: Block, declaration: Declaration): boolean {
  if (!/^outline(-style)?$/.test(declaration.property) || !/^(none|0)$/.test(clean(declaration.value))) return false;
  if (!block.selectors.some(isFocusSelector)) return false;
  return !block.declarations.some(
    (d) => d.property === 'box-shadow' && splitList(clean(d.value)).some((layer) => FOCUS_RING.test(layer)),
  );
}

/** Hairlines written as a half-pixel literal and focus states without the ring, in a plain style sheet. */
function hairlineAndFocusViolations(path: string, css: string): string[] {
  return sheetBlocks(css).flatMap((block) =>
    block.declarations
      .filter((d) => HALF_PIXEL.test(withoutTokens(d.value)) || dropsFocusRing(block, d))
      .map((d) => `${path}:${d.line} ${d.property} ${d.value}`),
  );
}

/** Hard-coded declarations and undefined token references of the component layer. */
const componentsViolations = (css: string) => blockViolations('components.css', sheetBlocks(css), KNOWN);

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

/** The window entry components (`App`, `SettingsWindow`, `WorkspacesWindow`) directly under `src/`. */
const isEntry = (p: string) => /^\/src\/[^/]+\.svelte$/.test(p);

function treeFiles(tree: string): Record<string, string> {
  if (tree === 'app') return Object.fromEntries(Object.entries(components).filter(([p]) => isEntry(p)));
  if (tree === 'cm') return cmSources;
  if (tree === 'lib/ui') return Object.fromEntries(Object.entries(components).filter(([p]) => p.startsWith('/src/lib/ui/')));
  if (tree === 'dev') return Object.fromEntries(Object.entries(components).filter(([p]) => p.startsWith('/src/dev/')));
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
  // Colours of mac.css.
  ...['--bg', '--bg-2', '--bg-3', '--bg-sheet', '--bg-elev', '--bg-sidebar', '--bg-toolbar', '--bg-menu'],
  ...['--fg', '--fg-2', '--fg-3', '--fg-ph', '--fg-on-accent', '--sep', '--sep-strong', '--sep-soft'],
  ...['--fill-1', '--fill-2', '--fill-3', '--ctl-bg', '--ctl-border', '--ctl-shadow'],
  ...['--field-bg', '--field-border', '--field-inset', '--check-bg', '--check-border', '--knob'],
  ...['--accent', '--accent-hover', '--accent-press', '--accent-soft', '--accent-tint', '--focus'],
  ...['--ok', '--ok-soft', '--warn', '--warn-soft', '--err', '--err-soft'],
  ...['get', 'post', 'put', 'patch', 'del', 'gql', 'stream', 'other'].map((m) => `--m-${m}`),
  ...['--var-fg', '--c-key', '--c-str', '--c-num', '--c-kw', '--c-dim', '--find'],
  ...['--env-green', '--env-amber', '--env-red', '--env-gray', '--card', '--glass', '--glass-edge', '--glass-hi'],
  ...['--sh-1', '--sh-pop', '--sh-modal', '--sh-glass', '--toast'],
  ...['blue', 'gray', 'green', 'orange', 'purple', 'red', 'teal'].map((t) => `--tile-${t}`),
  // Geometry, type and motion of mac.css.
  ...['--r-xs', '--r-sm', '--r-md', '--r-lg', '--r-xl', '--r-pill', '--r-inset', '--r-side', '--r-card', '--r-row'],
  ...['--s1', '--s2', '--s3', '--s4', '--s5', '--s6', '--s8'],
  ...['--h-sm', '--h-md', '--h-lg', '--h-xl'],
  ...['--font', '--mono', '--fast', '--normal', '--ease'],
  // Extensions in the mac.css style.
  ...['--m-head', '--m-options', '--st-3xx'],
  ...['--c-bool', '--c-null', '--c-punct', '--c-comment', '--c-tag', '--c-attr', '--c-invalid'],
  ...['--diff-ins', '--diff-del', '--find-current'],
  ...['--var-bg', '--var-bad-fg', '--var-bad-bg', '--var-dyn-fg', '--var-leak-fg', '--badge-fg', '--badge-bg'],
  ...['--dim', '--link', '--hairline'],
  ...['--fs-small', '--fs-chrome', '--fs-mono', '--fs-title'],
  ...['--z-menu', '--z-sheet', '--z-toast'],
  ...['--h-console', '--w-sidebar', '--inset-side'],
];

/** Desktop mockup tokens and legacy aliases of mac.css that the app does not carry. */
const NOT_PORTED = /^--(desk|mbar.*|sh-win|brand.*|r-win|win\d?|fg2|get|code-.*|shadow-.*|ease-out)$/;

/** The retired colour token prefix, built so that this file does not contain it. */
const OLD_PREFIX = ['--', 'color-'].join('');

const isDark = (selector: string) => /\[data-theme=(['"]?)dark\1\]/.test(selector);
const REDUCED_MOTION = /prefers-reduced-motion:\s*reduce/;

/**
 * Value of custom property `name` on `el` after the cascade, with every `var(--x)` replaced by the value of `--x`.
 * The substitution is done here, so the result does not depend on whether the DOM already substitutes var().
 */
function tokenValue(el: Element, name: string, seen: string[] = []): string {
  if (seen.includes(name)) throw new Error(`${name}: alias cycle`);
  const raw = getComputedStyle(el).getPropertyValue(name).trim();
  return raw.replace(/var\(\s*(--[\w-]+)\s*\)/g, (_, ref: string) => tokenValue(el, ref, [...seen, name]));
}

/** Value of token `name` on `<html>` after the cascade of tokens.css (var() substituted), with or without the macOS class. */
function computedToken(name: string, macos: boolean): string {
  const sheet = document.createElement('style');
  sheet.textContent = TOKENS_CSS;
  document.head.append(sheet);
  const root = document.documentElement;
  root.classList.toggle('platform-macos', macos);
  try {
    return tokenValue(root, name);
  } finally {
    root.classList.remove('platform-macos');
    sheet.remove();
  }
}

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
      if (!d.property.startsWith('--') || milliseconds(d.value) === null) continue;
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
    "font-family: var(--font), 'Helvetica Neue'",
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
    'border-bottom: .5px solid var(--sep)',
    'border: 0.5px solid var(--sep)',
    'box-shadow: 0 0 0 .5px var(--ctl-border)',
    'box-shadow: 0 0 0 3px var(--accent)',
    'box-shadow: 0 0 0 4px var(--focus)',
  ])('reports `%s` once', (declaration) => {
    const found = styleViolations(FILE, rule(declaration), KNOWN);
    expect(found).toHaveLength(1);
    expect(found[0]).toMatch(new RegExp(`^${FILE}:3 `));
  });

  it('reports a literal in a style attribute', () => {
    expect(styleViolations(FILE, '<p style="color: #000">{x}</p>', KNOWN)).toEqual([`${FILE}:1 color #000`]);
  });

  it.each([
    'color: var(--fg)',
    'border: 1px solid var(--sep)',
    'margin: 0',
    'color: currentColor',
    'background: transparent',
    'transition: background-color var(--fast) var(--ease)',
    'font-size: var(--fs-small)',
    'font-family: var(--mono)',
    'border-bottom: var(--hairline) solid var(--sep)',
    'box-shadow: 0 0 0 var(--hairline) var(--ctl-border), var(--ctl-shadow)',
    'box-shadow: 0 0 0 3px var(--focus)',
    'box-shadow: inset 0 0 0 var(--hairline) var(--accent), 0 0 0 3px var(--focus)',
    'box-shadow: inset 0 0 0 var(--hairline) var(--accent), 0 0 0 var(--ring-field) var(--focus)',
  ])('accepts `%s`', (declaration) => {
    expect(styleViolations(FILE, rule(declaration), KNOWN)).toEqual([]);
  });

  it('names an undefined token with its file and line', () => {
    expect(styleViolations(FILE, rule('color: var(--nope)'), KNOWN)).toEqual([`${FILE}:3 --nope undefined`]);
  });

  it('a retired colour token is undefined and reported with its file and line', () => {
    const old = `${OLD_PREFIX}text`;
    expect(styleViolations(FILE, rule(`color: var(${old})`), KNOWN)).toEqual([`${FILE}:3 ${old} undefined`]);
  });

  it('allows runtime geometry only in the listed file and property', () => {
    const split = '<div style:flex-basis="{share * 100}%"></div>';
    expect(styleViolations('/src/lib/components/layout/SplitPane.svelte', split, KNOWN)).toEqual([]);
    expect(styleViolations('/src/lib/components/tabs/TabBar.svelte', split, KNOWN)).toHaveLength(1);
    const other = '<div style:inline-size="{share}px"></div>';
    expect(styleViolations('/src/lib/components/layout/SplitPane.svelte', other, KNOWN)).toHaveLength(1);
  });

  it('requires the 3px focus ring wherever a focus outline is removed', () => {
    const block = (decls: string) => `<button>{x}</button>\n<style>\n  button:focus-visible { ${decls} }\n</style>`;
    expect(styleViolations(FILE, block('outline: none'), KNOWN)).toEqual([`${FILE}:3 outline none`]);
    const thin = styleViolations(FILE, block('outline: none; box-shadow: 0 0 0 var(--hairline) var(--focus)'), KNOWN);
    expect(thin).toEqual([`${FILE}:3 outline none`]);
    const tinted = styleViolations(FILE, block('outline: none; box-shadow: var(--sh-pop); color: var(--focus)'), KNOWN);
    expect(tinted).toEqual([`${FILE}:3 outline none`]);
    expect(styleViolations(FILE, block('outline: none; box-shadow: 0 0 0 3px var(--focus)'), KNOWN)).toEqual([]);
    // A ring drawn by another block does not count: the outline and the ring live in the same block.
    const split = `<button>{x}</button>\n<style>\n  button:focus-visible { outline: none }\n  button:focus-visible { box-shadow: 0 0 0 3px var(--focus) }\n</style>`;
    expect(styleViolations(FILE, split, KNOWN)).toEqual([`${FILE}:3 outline none`]);
  });

  it('reads half-pixel hairlines and dropped focus rings in a plain style sheet', () => {
    const css = [
      '.a { border-bottom: .5px solid var(--sep); }',
      '.b { border: var(--hairline) solid var(--sep); }',
      '.c { border: 1px solid var(--sep); }',
      '.d:focus-visible { outline: none; }',
      '.e:focus-visible { outline: none; box-shadow: 0 0 0 3px var(--focus); }',
      '.f { inline-size: 0.5px; }',
    ].join('\n');
    expect(hairlineAndFocusViolations('base.css', css)).toEqual([
      'base.css:1 border-bottom .5px solid var(--sep)',
      'base.css:4 outline none',
      'base.css:6 inline-size 0.5px',
    ]);
  });

  it('holds components.css to the token rules, with file and line', () => {
    const css = [
      '.btn { color: #fff; }',
      '.btn:hover { cursor: pointer; }',
      '.seg { padding: 6px; }',
      '.mi { transition: background 80ms; }',
      '.kbd { border: .5px solid var(--sep-strong); }',
      '.tag { color: var(--nope); }',
      '.ok { padding: var(--s2); border: var(--hairline) solid var(--sep); transition: background var(--fast) var(--ease); }',
    ].join('\n');
    expect(componentsViolations(css)).toEqual([
      'components.css:1 color #fff',
      'components.css:2 cursor pointer',
      'components.css:3 padding 6px',
      'components.css:4 transition background 80ms',
      'components.css:5 border .5px solid var(--sep-strong)',
      'components.css:6 --nope undefined',
    ]);
  });

  it('a length in an @media or @container condition is allowed, a length inside the block is not', () => {
    const ok = [
      '@container (max-width: 640px) {',
      '  .rstat .sz { display: none; }',
      '}',
      '@media (max-width: 640px) {',
      '  .utabs > button { padding: 0 var(--s2); }',
      '}',
    ].join('\n');
    expect(componentsViolations(ok)).toEqual([]);
    const bad = '@container (max-width: 640px) {\n  .utabs > button { padding: 0 6px; }\n}';
    expect(componentsViolations(bad)).toEqual(['components.css:2 padding 0 6px']);
  });

  it('reads CodeMirror theme objects like component rules', () => {
    const theme = [
      "import { EditorView } from '@codemirror/view';",
      'const delay = { delay: 250 };',
      'export const theme = EditorView.theme({',
      "  '&': { fontSize: '13px', color: 'var(--fg)' },",
      "  '&.cm-focused': { outline: 'none' },",
      "  '.cm-gutters': { borderInlineEnd: '1px solid var(--sep)', color: 'var(--gone)' },",
      '});',
    ].join('\n');
    expect(scriptViolations('/src/lib/cm/demo.ts', theme, KNOWN).sort()).toEqual(
      [
        '/src/lib/cm/demo.ts:4 font-size 13px',
        '/src/lib/cm/demo.ts:5 outline none',
        '/src/lib/cm/demo.ts:6 --gone undefined',
      ].sort(),
    );
    const ok = "export const t = { '&.cm-focused': { outline: 'var(--hairline) solid var(--focus)' } };";
    expect(scriptViolations('/src/lib/cm/demo.ts', ok, KNOWN)).toEqual([]);
  });

  it('every Svelte file under src belongs to one source tree', () => {
    const paths = Object.keys(components);
    expect(paths.length).toBeGreaterThan(0);
    expect(Object.keys(cmSources).length).toBeGreaterThan(0);
    const orphans = paths.filter(
      (p) =>
        !isEntry(p) &&
        !p.startsWith('/src/lib/ui/') &&
        !p.startsWith('/src/dev/') &&
        !SOURCE_TREES.some((t) => p.startsWith(`/src/lib/components/${t}/`)),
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

  it('the app tree holds every window entry', () => {
    expect(Object.keys(treeFiles('app'))).toEqual(
      expect.arrayContaining(['/src/App.svelte', '/src/SettingsWindow.svelte', '/src/WorkspacesWindow.svelte']),
    );
  });

  it('ac24_e: a literal colour in a file of a new directory fails the guard with <file>:<line>', () => {
    const file = '/src/lib/components/palette/PaletteRow.svelte';
    const files = {
      [file]: rule('color: #fff'),
      '/src/lib/components/console/Ok.svelte': rule('color: var(--fg)'),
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

    it('no mockup token or legacy alias of mac.css is declared', () => {
      expect(TOKENS_CSS).not.toBe('');
      expect([...tokenNames(TOKENS_CSS)].filter((name) => NOT_PORTED.test(name))).toEqual([]);
    });

    it('takes the example values of the design', () => {
      const same = (value: string | undefined, hex: string) => {
        const actual = parseColor(value ?? '');
        const expected = parseColor(hex);
        expect(actual, `${value} vs ${hex}`).not.toBeNull();
        for (const k of ['r', 'g', 'b', 'a'] as const) expect(actual![k], `${hex} ${k}`).toBeCloseTo(expected![k], 2);
      };
      same(root.get('--bg'), '#FFFFFF');
      same(dark.get('--bg'), '#1E1E20');
      same(root.get('--m-get'), '#0B7A75');
    });

    it('every colour written as a value in :root is redefined for [data-theme=dark]', () => {
      const colors = [...root].filter(([, value]) => parseColor(value) !== null).map(([name]) => name);
      expect(colors.length).toBeGreaterThan(0);
      expect(colors.filter((name) => !dark.has(name))).toEqual([]);
    });

    it('the derived accent tokens mix the accent, so they follow the system accent', () => {
      for (const name of ['--accent-soft', '--accent-tint', '--accent-hover', '--accent-press']) {
        for (const [where, value] of [
          [':root', root.get(name)],
          ['dark', dark.get(name) ?? root.get(name)],
        ]) {
          expect(value ?? '', `${where} ${name}`).toMatch(/^color-mix\(.*var\(--accent\)/);
        }
      }
    });

    it('the link colour never references the accent', () => {
      expect(root.has('--link')).toBe(true);
      for (const value of [root.get('--link'), dark.get('--link')]) expect(value ?? '').not.toContain('var(--accent');
    });

    it('the hairline is 1px, and 0.5px on the macOS retina look', () => {
      expect(computedToken('--hairline', false)).toBe('1px');
      expect(computedToken('--hairline', true)).toBe('0.5px');
    });

    it('spacing, heights and radii are in rem so the UI zoom scales them', () => {
      const sized = [...root].filter(([name]) => /^--(s\d+|h-[\w-]+|r-[\w-]+)$/.test(name) && name !== '--r-pill');
      expect(sized.length).toBeGreaterThan(0);
      expect(sized.filter(([, value]) => !/^\d*\.?\d+rem$/.test(value)).map(([n, v]) => `${n}: ${v}`)).toEqual([]);
      expect(root.get('--s2')).toBe('0.5rem');
      // html font-size is --ui-zoom x 100% of 16px: at 125% the --s2 gap is 10px.
      expect(parseFloat(root.get('--s2') ?? '') * 16 * 1.25).toBe(10);
    });

    it('chrome text sizes stay fixed in px', () => {
      expect(root.get('--fs-chrome')).toBe('13px');
      expect(root.get('--fs-small')).toBe('11px');
      expect(root.get('--fs-mono')).toBe('12px');
      expect(root.get('--fs-title')).toBe('15px');
    });

    it('motion tokens stay within 200ms and drop to 0ms under reduced motion', () => {
      expect(root.get('--fast')).toBe('150ms');
      expect(root.get('--normal')).toBe('200ms');
      expect(durationProblems(TOKENS_CSS)).toEqual([]);
    });

    it('rejects a motion token slower than 200ms or not zeroed under reduced motion', () => {
      const slow = [
        ':root { --fast: 150ms; --slow: 250ms; }',
        '@media (prefers-reduced-motion: reduce) { :root { --fast: 0ms; --slow: 0ms; } }',
      ].join('\n');
      expect(durationProblems(slow)).toEqual(['1 --slow: 250ms']);
      expect(durationProblems(':root { --fast: 150ms; }')).toEqual(['--fast not 0ms under reduced motion']);
    });

    it('no file under src or tests names a retired colour token', () => {
      const { fileURLToPath } = getBuiltin('node:url') as { fileURLToPath(url: string): string };
      const { join } = getBuiltin('node:path') as { join(...parts: string[]): string };
      const app = join(fileURLToPath(import.meta.url), '..', '..', '..', '..');
      const pattern = new RegExp(`${OLD_PREFIX}[\\w$]`);
      const found = ['src', 'tests'].flatMap((dir) =>
        fs
          .readdirSync(join(app, dir), { recursive: true })
          .map(String)
          .filter((p) => /\.(ts|js|svelte|css|html|json)$/.test(p))
          .flatMap((p) =>
            fs
              .readFileSync(join(app, dir, p), 'utf8')
              .split('\n')
              .flatMap((line, i) => (pattern.test(line) ? [`${dir}/${p}:${i + 1}`] : [])),
          ),
      );
      expect(found).toEqual([]);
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

    it('the entry point imports tokens.css, then components.css, then base.css, once each, before mounting', () => {
      const main = entry['/src/main.ts'] ?? '';
      const imports = (file: string) => [...main.matchAll(new RegExp(`import\\s+['"]\\./lib/styles/${file}['"]`, 'g'))];
      expect(imports('tokens\\.css')).toHaveLength(1);
      expect(imports('components\\.css')).toHaveLength(1);
      expect(imports('base\\.css')).toHaveLength(1);
      const tokens = imports('tokens\\.css')[0].index;
      const layer = imports('components\\.css')[0].index;
      const base = imports('base\\.css')[0].index;
      const mount = main.search(/\bmount\(/);
      expect(tokens).toBeLessThan(layer);
      expect(layer).toBeLessThan(base);
      expect(mount).toBeGreaterThan(base);
    });

    it('body uses the UI font at chrome size, unselectable with the default cursor', () => {
      expect(BASE_CSS).not.toBe('');
      const body = merged('body');
      expect(body.get('font-family')).toBe('var(--font)');
      expect(body.get('font-size')).toBe('var(--fs-chrome)');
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

    it('base.css draws hairlines with the hairline token and focus states with the 3px ring', () => {
      expect(BASE_CSS).not.toBe('');
      expect(hairlineAndFocusViolations('base.css', BASE_CSS)).toEqual([]);
    });

    it('html scales with the UI zoom', () => {
      expect(merged('html').get('font-size')).toBe('calc(var(--ui-zoom, 1) * 100%)');
    });

    it('the app background is the window background, and transparent on macOS for the native material', () => {
      const background = (selector: string) => merged(selector).get('background') ?? merged(selector).get('background-color');
      expect(background('body')).toBe(background('html'));
      const name = /var\((--[\w-]+)\)/.exec(background('html') ?? '')?.[1] ?? '';
      expect(name).not.toBe('');
      const app = parseColor(computedToken(name, false));
      const bg = parseColor(computedToken('--bg', false));
      expect(app, name).not.toBeNull();
      for (const k of ['r', 'g', 'b', 'a'] as const) expect(app![k], k).toBeCloseTo(bg![k], 2);
      expect(parseColor(computedToken(name, true))?.a).toBe(0);
    });

    it('the keyboard focus ring is the 3px focus shadow in place of the outline', () => {
      const focus = new Map([...merged(':focus-visible'), ...merged('*:focus-visible')]);
      expect(focus.get('box-shadow')).toBe('0 0 0 3px var(--focus)');
      expect(focus.get('outline')).toMatch(/^(none|0)$/);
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
          expect(d.value).toContain('var(--normal)');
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

describe('components.css', () => {
  it('takes every colour, length, radius, shadow and duration from the tokens, and never a pointer cursor', () => {
    expect(COMPONENTS_CSS).not.toBe('');
    expect(componentsViolations(COMPONENTS_CSS)).toEqual([]);
  });

  it('draws hairlines with the hairline token and focus states with the 3px ring', () => {
    expect(COMPONENTS_CSS).not.toBe('');
    expect(hairlineAndFocusViolations('components.css', COMPONENTS_CSS)).toEqual([]);
  });
});

for (const tree of [...SOURCE_TREES, 'lib/ui', 'dev', 'cm', 'app']) {
  describe(`source tree ${tree}`, () => {
    it('takes every style value from the design tokens', () => {
      expect(Object.keys(treeFiles(tree)).length).toBeGreaterThan(0);
      expect(treeViolations(tree)).toEqual([]);
    });
  });
}

describe('source tree components/git', () => {
  it('takes every style value from the design tokens', () => {
    expect(treeViolations('git')).toEqual([]);
  });
});
