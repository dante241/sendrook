// Independent readers for the design-system acceptance tests: a small CSS rule
// parser, custom-property cascade per theme/platform/media context, OKLCH → sRGB
// with WCAG contrast, and a hard-coded-style detector written from the rules in
// the phase contract (not from the app's own guard).

// ---------------------------------------------------------------- raw sources

const raw = import.meta.glob(
  ['../../src/**/*.svelte', '../../src/**/*.css', '../../src/lib/cm/*.ts', '../../src/main.ts', '../../src/lib/styles/*.ts'],
  { query: '?raw', import: 'default', eager: true },
) as Record<string, string>;

type Fs = { readFileSync(path: URL, encoding: 'utf8'): string };
// Vitest blanks CSS imports (even `?raw`), so stylesheets are read from disk.
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(
  'node:fs',
) as Fs;

/** Source files keyed by path relative to `app/ui/src/` (e.g. `lib/styles/tokens.css`). */
export const SOURCES: Record<string, string> = Object.fromEntries(
  Object.entries(raw).map(([path, text]) => [
    path.replace(/^\.\.\/\.\.\/src\//, ''),
    path.endsWith('.css') ? fs.readFileSync(new URL(path, import.meta.url), 'utf8') : text,
  ]),
);

export function source(path: string): string {
  const text = SOURCES[path];
  if (text === undefined) throw new Error(`app/ui/src/${path} is missing`);
  return text;
}

export function sourcesMatching(re: RegExp): [string, string][] {
  return Object.entries(SOURCES).filter(([p]) => re.test(p));
}

// ---------------------------------------------------------------- CSS parsing

export interface Decl {
  prop: string;
  value: string;
  line: number;
}

export interface Rule {
  selector: string;
  /** Enclosing at-rule preludes, outermost first (`@media (…)`, `@keyframes x`). */
  at: string[];
  decls: Decl[];
  line: number;
}

function lineAt(src: string, index: number): number {
  let n = 1;
  for (let i = 0; i < index; i++) if (src.charCodeAt(i) === 10) n++;
  return n;
}

function blankComments(src: string): string {
  return src.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '));
}

/** Index of the `}` closing the `{` at `open` (quotes respected). */
function closing(src: string, open: number): number {
  let depth = 0;
  let quote = '';
  for (let i = open; i < src.length; i++) {
    const c = src[i];
    if (quote) {
      if (c === quote && src[i - 1] !== '\\') quote = '';
    } else if (c === '"' || c === "'") quote = c;
    else if (c === '{') depth++;
    else if (c === '}' && --depth === 0) return i;
  }
  return src.length;
}

/** Splits on `sep` outside quotes, parentheses and braces. */
export function splitTop(text: string, sep: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let quote = '';
  let start = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quote) {
      if (c === quote && text[i - 1] !== '\\') quote = '';
    } else if (c === '"' || c === "'" || c === '`') quote = c;
    else if (c === '(' || c === '{' || c === '[') depth++;
    else if (c === ')' || c === '}' || c === ']') depth--;
    else if (depth === 0 && c === sep) {
      out.push(text.slice(start, i));
      start = i + 1;
    }
  }
  out.push(text.slice(start));
  return out;
}

/** Declarations of a `prop: value; …` list starting at `offset` of `src` (lines counted from there). */
export function parseDecls(text: string, firstLine = 1): Decl[] {
  const decls: Decl[] = [];
  let pos = 0;
  for (const part of splitTop(text, ';')) {
    const colon = part.indexOf(':');
    if (colon > 0) {
      const prop = part.slice(0, colon).trim().toLowerCase();
      const value = part
        .slice(colon + 1)
        .replace(/!important\s*$/i, '')
        .trim();
      const lead = part.length - part.trimStart().length;
      if (/^-?-?[a-z][a-z0-9-]*$/.test(prop)) decls.push({ prop, value, line: firstLine + lineAt(text, pos + lead) - 1 });
    }
    pos += part.length + 1;
  }
  return decls;
}

export function parseCss(input: string, firstLine = 1): Rule[] {
  const src = blankComments(input);
  const rules: Rule[] = [];
  const walk = (start: number, end: number, at: string[]) => {
    let i = start;
    while (i < end) {
      let j = i;
      let depth = 0;
      let quote = '';
      for (; j < end; j++) {
        const c = src[j];
        if (quote) {
          if (c === quote && src[j - 1] !== '\\') quote = '';
        } else if (c === '"' || c === "'") quote = c;
        else if (c === '(') depth++;
        else if (c === ')') depth--;
        else if (depth === 0 && (c === '{' || c === ';' || c === '}')) break;
      }
      if (j >= end) break;
      const prelude = src.slice(i, j).trim().replace(/\s+/g, ' ');
      if (src[j] !== '{') {
        i = j + 1;
        continue;
      }
      const close = Math.min(closing(src, j), end);
      if (prelude.startsWith('@')) {
        walk(j + 1, close, [...at, prelude]);
      } else {
        // Nested blocks inside a style rule are skipped; only its own declarations count.
        let body = '';
        for (let k = j + 1; k < close; k++) {
          if (src[k] === '{') {
            const c2 = closing(src, k);
            body += src.slice(k, c2 + 1).replace(/[^\n]/g, ' ');
            k = c2;
          } else body += src[k];
        }
        rules.push({
          selector: prelude,
          at,
          decls: parseDecls(body, firstLine + lineAt(src, j + 1) - 1),
          line: firstLine + lineAt(src, i + (src.slice(i, j).length - src.slice(i, j).trimStart().length)) - 1,
        });
      }
      i = close + 1;
    }
  };
  walk(0, src.length, []);
  return rules;
}

export function selectors(rule: Rule): string[] {
  return splitTop(rule.selector, ',').map((s) => s.trim().replace(/\s+/g, ' ').replace(/(["'])/g, ''));
}

/** Rules whose selector list contains exactly `sel` (quotes ignored), outside any at-rule unless `at` matches. */
export function rulesFor(rules: Rule[], sel: string, at?: RegExp): Rule[] {
  const want = sel.replace(/(["'])/g, '');
  return rules.filter((r) => selectors(r).includes(want) && (at ? r.at.some((a) => at.test(a)) : r.at.length === 0));
}

export function declValue(rules: Rule[], prop: string): string | undefined {
  let v: string | undefined;
  for (const r of rules) for (const d of r.decls) if (d.prop === prop) v = d.value;
  return v;
}

// ---------------------------------------------------------------- token cascade

export interface Ctx {
  theme: 'light' | 'dark';
  platform?: 'macos' | 'windows' | 'linux';
  contrastMore?: boolean;
  reducedMotion?: boolean;
  systemDark?: boolean;
}

function mediaMatches(prelude: string, ctx: Ctx): boolean {
  if (/^@(supports|layer)\b/.test(prelude)) return true;
  const m = prelude.match(/^@media\s+(.*)$/);
  if (!m) return false;
  return m[1].split(',').some((alt) =>
    alt
      .split(/\band\b/)
      .map((f) => f.trim())
      .every((f) => {
        if (/^(only\s+)?(screen|all)$/.test(f)) return true;
        const neg = f.startsWith('not ');
        const feat = (neg ? f.slice(4) : f).replace(/[()]/g, '').replace(/\s+/g, '');
        let v: boolean;
        switch (feat) {
          case 'prefers-contrast:more':
            v = Boolean(ctx.contrastMore);
            break;
          case 'prefers-contrast:no-preference':
            v = !ctx.contrastMore;
            break;
          case 'prefers-reduced-motion:reduce':
            v = Boolean(ctx.reducedMotion);
            break;
          case 'prefers-reduced-motion:no-preference':
            v = !ctx.reducedMotion;
            break;
          case 'prefers-color-scheme:dark':
            v = Boolean(ctx.systemDark);
            break;
          case 'prefers-color-scheme:light':
            v = !ctx.systemDark;
            break;
          default:
            v = false;
        }
        return neg ? !v : v;
      }),
  );
}

type Spec = [number, number, number];

/** Matches one compound selector that scopes tokens on `<html>`; null when it is not such a scope. */
function scopeMatch(sel: string, ctx: Ctx): { ok: boolean; spec: Spec } | null {
  const parts = sel.match(/:root|html|\[[^\]]+\]|\.[\w-]+|:(?:not|is|where)\((?:[^()]|\([^()]*\))*\)/g) ?? [];
  if (parts.join('') !== sel.replace(/\s+/g, '')) return null;
  let ok = true;
  const spec: Spec = [0, 0, 0];
  for (const p of parts) {
    if (p === ':root') {
      spec[1]++;
    } else if (p === 'html') {
      spec[2]++;
    } else if (p.startsWith('[')) {
      spec[1]++;
      const a = p.slice(1, -1).replace(/["']/g, '');
      const [name, val] = a.split('=');
      if (name === 'data-theme') ok &&= val === undefined || val === ctx.theme;
      else ok = false;
    } else if (p.startsWith('.')) {
      spec[1]++;
      const pm = p.match(/^\.platform-(\w+)$/);
      ok &&= Boolean(pm && pm[1] === (ctx.platform ?? 'linux'));
    } else {
      const inner = p.slice(p.indexOf('(') + 1, -1);
      const subs = splitTop(inner, ',').map((s) => scopeMatch(s.trim(), ctx));
      if (subs.some((s) => s === null)) return null;
      const any = subs.some((s) => s!.ok);
      if (!p.startsWith(':where')) {
        const best = subs.reduce<Spec>((b, s) => (cmpSpec(s!.spec, b) > 0 ? s!.spec : b), [0, 0, 0]);
        spec[0] += best[0];
        spec[1] += best[1];
        spec[2] += best[2];
      }
      ok &&= p.startsWith(':not') ? !any : any;
    }
  }
  return { ok, spec };
}

function cmpSpec(a: Spec, b: Spec): number {
  return a[0] - b[0] || a[1] - b[1] || a[2] - b[2];
}

/** Every rule that declares custom properties on `<html>` in `ctx` (selector + media). */
function scopedRules(rules: Rule[], ctx: Ctx): { rule: Rule; spec: Spec; order: number }[] {
  const out: { rule: Rule; spec: Spec; order: number }[] = [];
  rules.forEach((rule, order) => {
    if (rule.at.some((a) => a.startsWith('@keyframes') || !mediaMatches(a, ctx))) return;
    let best: Spec | null = null;
    for (const s of selectors(rule)) {
      const m = scopeMatch(s, ctx);
      if (m?.ok && (!best || cmpSpec(m.spec, best) > 0)) best = m.spec;
    }
    if (best) out.push({ rule, spec: best, order });
  });
  return out.sort((a, b) => cmpSpec(a.spec, b.spec) || a.order - b.order);
}

/** Cascaded custom-property values on `<html>` for `ctx` (unresolved `var()`s kept). */
export function cascade(rules: Rule[], ctx: Ctx): Map<string, string> {
  const map = new Map<string, string>();
  for (const { rule } of scopedRules(rules, ctx)) {
    for (const d of rule.decls) if (d.prop.startsWith('--')) map.set(d.prop, d.value);
  }
  return map;
}

/** Fully substitutes `var()` in token `name`; throws naming the token on a missing or circular alias. */
export function resolveToken(map: Map<string, string>, name: string, stack: string[] = []): string {
  if (stack.includes(name)) throw new Error(`token ${name} is circular (${[...stack, name].join(' → ')})`);
  const value = map.get(name);
  if (value === undefined) throw new Error(`token ${name} is not defined${stack.length ? ` (via ${stack.join(' → ')})` : ''}`);
  return substitute(map, value, [...stack, name]);
}

function substitute(map: Map<string, string>, value: string, stack: string[]): string {
  let out = '';
  let i = 0;
  while (i < value.length) {
    const at = value.indexOf('var(', i);
    if (at < 0) {
      out += value.slice(i);
      break;
    }
    out += value.slice(i, at);
    let depth = 0;
    let end = at + 3;
    for (; end < value.length; end++) {
      if (value[end] === '(') depth++;
      else if (value[end] === ')' && --depth === 0) break;
    }
    const inner = value.slice(at + 4, end);
    const [nameRaw, ...rest] = splitTop(inner, ',');
    const name = nameRaw.trim();
    if (map.has(name) || rest.length === 0) out += resolveToken(map, name, stack);
    else out += substitute(map, rest.join(',').trim(), stack);
    i = end + 1;
  }
  return out;
}

// ---------------------------------------------------------------- colour

/** Gamma-encoded sRGB channels in 0..1 plus alpha. */
export interface RGBA {
  r: number;
  g: number;
  b: number;
  a: number;
}

const clamp01 = (x: number) => Math.min(1, Math.max(0, x));
const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const toGamma = (c: number) => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055);

function oklchToRgb(L: number, C: number, H: number, a: number): RGBA {
  const h = (H * Math.PI) / 180;
  const A = C * Math.cos(h);
  const B = C * Math.sin(h);
  const l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3;
  const m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3;
  const s = (L - 0.0894841775 * A - 1.291485548 * B) ** 3;
  const lin = [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ].map((c) => toGamma(clamp01(c)));
  return { r: lin[0], g: lin[1], b: lin[2], a: clamp01(a) };
}

function rgbToOklch(c: RGBA): [number, number, number, number] {
  const [r, g, b] = [c.r, c.g, c.b].map(toLinear);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  const H = ((Math.atan2(B, A) * 180) / Math.PI + 360) % 360;
  return [L, Math.hypot(A, B), H, c.a];
}

function num(token: string, percentOf = 1): number {
  const t = token.trim();
  if (t === 'none') return 0;
  if (t.endsWith('%')) return (parseFloat(t) / 100) * percentOf;
  if (t.endsWith('deg')) return parseFloat(t);
  const n = Number(t);
  if (!Number.isFinite(n)) throw new Error(`not a number: ${token}`);
  return n;
}

/** Channels of `fn(a b c / d)` as strings. */
function channels(body: string): { parts: string[]; alpha?: string } {
  const [main, alpha] = body.split('/').map((s) => s.trim());
  return { parts: main.split(/[\s,]+/).filter(Boolean), alpha };
}

export function parseColor(input: string): RGBA {
  const v = input.trim().toLowerCase();
  if (v === 'transparent') return { r: 0, g: 0, b: 0, a: 0 };
  if (v === 'white') return { r: 1, g: 1, b: 1, a: 1 };
  if (v === 'black') return { r: 0, g: 0, b: 0, a: 1 };
  const hex = v.match(/^#([0-9a-f]{3,8})$/);
  if (hex) {
    const h = hex[1].length <= 4 ? [...hex[1]].map((c) => c + c).join('') : hex[1];
    const n = (i: number) => parseInt(h.slice(i, i + 2), 16) / 255;
    return { r: n(0), g: n(2), b: n(4), a: h.length === 8 ? n(6) : 1 };
  }
  const mixArgs = v.match(/^color-mix\(\s*in\s+srgb\s*,(.*)\)$/s);
  if (mixArgs) return colorMix(mixArgs[1], input);
  const fn = v.match(/^([a-z]+)\((.*)\)$/s);
  if (!fn) throw new Error(`unsupported colour "${input}"`);
  const [, name, body] = fn;
  if (name === 'oklch') {
    const rel = body.match(/^from\s+(.+?)\s+(\S+)\s+(\S+)\s+(\S+)(?:\s*\/\s*(\S+))?$/s);
    if (rel) {
      const base = rgbToOklch(parseColor(rel[1]));
      const pick = (t: string, i: number, pct: number) =>
        ({ l: base[0], c: base[1], h: base[2], alpha: base[3] })[t] ?? (i === 0 && t.endsWith('%') ? num(t, 1) : num(t, pct));
      return oklchToRgb(pick(rel[2], 0, 1), pick(rel[3], 1, 0.4), pick(rel[4], 2, 1), rel[5] ? pick(rel[5], 3, 1) : base[3]);
    }
    const { parts, alpha } = channels(body);
    if (parts.length !== 3) throw new Error(`bad oklch "${input}"`);
    return oklchToRgb(num(parts[0]), num(parts[1], 0.4), num(parts[2]), alpha === undefined ? 1 : num(alpha));
  }
  if (name === 'rgb' || name === 'rgba') {
    const { parts, alpha } = channels(body);
    const ch = parts.slice(0, 3).map((p) => (p.endsWith('%') ? num(p) : num(p) / 255));
    const a = alpha ?? parts[3];
    return { r: ch[0], g: ch[1], b: ch[2], a: a === undefined ? 1 : num(a) };
  }
  throw new Error(`unsupported colour function "${input}"`);
}

/** `color-mix(in srgb, A [p%], B [q%])`: premultiplied-alpha interpolation, as CSS Color 5 defines it. */
function colorMix(args: string, input: string): RGBA {
  const stops = splitTop(args, ',').map((arg) => {
    const m = arg.trim().match(/^(.*?)\s+(\d*\.?\d+)%$/s);
    return { c: parseColor(m ? m[1] : arg), p: m ? Number(m[2]) / 100 : undefined };
  });
  if (stops.length !== 2) throw new Error(`bad color-mix "${input}"`);
  const [x, y] = stops;
  const p1 = x.p ?? (y.p === undefined ? 0.5 : 1 - y.p);
  const p2 = y.p ?? 1 - p1;
  const total = p1 + p2;
  const [w1, w2] = [p1 / total, p2 / total];
  const a = x.c.a * w1 + y.c.a * w2;
  const ch = (k: 'r' | 'g' | 'b') => (a === 0 ? 0 : (x.c[k] * x.c.a * w1 + y.c[k] * y.c.a * w2) / a);
  return { r: ch('r'), g: ch('g'), b: ch('b'), a: a * Math.min(1, total) };
}

/** `fg` painted over `bg` (gamma-space blend, as browsers composite). */
export function over(fg: RGBA, bg: RGBA): RGBA {
  const a = fg.a + bg.a * (1 - fg.a);
  if (a === 0) return { r: 0, g: 0, b: 0, a: 0 };
  const mix = (f: number, b: number) => (f * fg.a + b * bg.a * (1 - fg.a)) / a;
  return { r: mix(fg.r, bg.r), g: mix(fg.g, bg.g), b: mix(fg.b, bg.b), a };
}

export function luminance(c: RGBA): number {
  return 0.2126 * toLinear(c.r) + 0.7152 * toLinear(c.g) + 0.0722 * toLinear(c.b);
}

/** WCAG 2.x contrast of `fg` over an opaque `bg`. */
export function contrast(fg: RGBA, bg: RGBA): number {
  const f = luminance(over(fg, bg));
  const b = luminance(bg);
  return (Math.max(f, b) + 0.05) / (Math.min(f, b) + 0.05);
}

// ---------------------------------------------------------------- tokens.css

export function tokenRules(): Rule[] {
  return parseCss(source('lib/styles/tokens.css'));
}

export function baseRules(): Rule[] {
  return parseCss(source('lib/styles/base.css'));
}

export class Palette {
  readonly map: Map<string, string>;
  constructor(
    rules: Rule[],
    readonly ctx: Ctx,
  ) {
    this.map = cascade(rules, ctx);
  }
  value(name: string): string {
    return resolveToken(this.map, name).trim();
  }
  color(name: string): RGBA {
    return parseColor(this.value(name));
  }
  /** `name` as an opaque backdrop: translucent layers sit on surface, then bg, then white/black. */
  opaque(name: string): RGBA {
    let c = this.color(name);
    for (const under of ['--bg-2', '--bg']) {
      if (c.a >= 1 || under === name) continue;
      c = over(c, this.color(under));
    }
    if (c.a < 1) c = over(c, this.ctx.theme === 'dark' ? parseColor('black') : parseColor('white'));
    return c;
  }
  ratio(fg: string, bg: string): number {
    return contrast(this.color(fg), this.opaque(bg));
  }
}

// ---------------------------------------------------------------- hard-coded style detector

export interface Violation {
  file: string;
  line: number;
  prop: string;
  value: string;
  reason: string;
}

export function formatViolation(v: Violation): string {
  return `${v.file}:${v.line} ${v.prop} ${v.value} (${v.reason})`;
}

const NAMED = new Set(
  (
    'aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown burlywood ' +
    'cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod darkgray ' +
    'darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen ' +
    'darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue dimgray dimgrey dodgerblue ' +
    'firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gray green greenyellow grey honeydew ' +
    'hotpink indianred indigo ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan ' +
    'lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray ' +
    'lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine mediumblue ' +
    'mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen mediumturquoise mediumvioletred ' +
    'midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid ' +
    'palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple ' +
    'rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue ' +
    'slateblue slategray slategrey snow springgreen steelblue tan teal thistle tomato turquoise violet wheat white ' +
    'whitesmoke yellow yellowgreen canvas canvastext accentcolor accentcolortext'
  ).split(' '),
);

const FONT_PROPS = new Set(['font', 'font-family', 'font-size', 'font-weight', 'line-height']);
const WIDE_KEYWORDS = new Set(['inherit', 'initial', 'unset', 'revert', 'revert-layer']);
/** Runtime-geometry exceptions: file (relative to `app/ui/src/`) → the only properties it may set from runtime values. */
export const RUNTIME_EXCEPTIONS: Record<string, RegExp> = {
  'App.svelte': /^(inline-size|flex-basis)$/,
  'dev/DesignSystem.svelte': /^(background|font-size|inline-size|border-radius|box-shadow)$/,
  'lib/ui/MenuPopUp.svelte': /^(left|top|max-block-size)$/,
  'lib/ui/VirtualList.svelte': /^(block-size|inset-block-start)$/,
  'lib/components/kv/KvTable.svelte': /^(left|top|min-inline-size)$/,
  'lib/components/layout/SplitPane.svelte': /^flex-basis$/,
  'lib/components/sent/TimelinePanel.svelte': /^(margin-inline-start|inline-size)$/,
  // A tree row's depth indent, and the drag ghost that follows the pointer.
  'lib/components/sidebar/Sidebar.svelte': /^(padding-inline-start|left|top)$/,
  'lib/components/template/TemplateOverlay.svelte': /^translate$/,
  'lib/components/template/TemplateSuggest.svelte': /^(left|top)$/,
  'lib/components/template/VariableCard.svelte': /^(left|top)$/,
  'lib/components/viewer/BodyView.svelte': /^padding-inline-start$/,
  'lib/components/viewer/VirtualLines.svelte': /^(padding-block-start|padding-block-end|min-inline-size)$/,
};

function withoutVars(value: string): string {
  let v = value;
  for (let prev = ''; prev !== v; ) {
    prev = v;
    v = v.replace(/var\([^()]*\)/g, ' ');
  }
  return v;
}

/** Why `prop: value` is a hard-coded style, or null. `local` = inside a component `<style>` block. */
export function hardcoded(prop: string, value: string, local: boolean): string | null {
  const v = value.replace(/!important/i, '').trim();
  const lower = v.toLowerCase();
  const bare = withoutVars(lower.replace(/url\([^)]*\)/g, ' '));
  const plain = bare.replace(/(["'])(?:\\.|(?!\1).)*\1/g, ' ');
  if (prop.startsWith('--')) {
    if (!local) return null;
    const literal =
      /#[0-9a-f]{3,8}\b/.test(plain) ||
      /(^|[^\w-])(rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\(/.test(plain) ||
      plain.split(/[^a-z-]+/).some((w) => NAMED.has(w)) ||
      /(^|[^\w.-])-?\d*\.?\d+(px|rem|em|ch|m?s)\b/.test(plain);
    return literal ? 'component-local custom property' : null;
  }
  if (prop === 'cursor' && /\bpointer\b/.test(plain)) return 'cursor pointer';
  if (/#[0-9a-f]{3,8}\b/.test(plain)) return 'colour literal';
  if (/(^|[^\w-])(rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\(/.test(plain)) return 'colour literal';
  if (plain.split(/[^a-z-]+/).some((w) => NAMED.has(w))) return 'named colour';
  if (FONT_PROPS.has(prop) && !lower.includes('var(--') && !WIDE_KEYWORDS.has(lower)) return 'typography literal';
  if ((prop === 'border-radius' || /^border-.*-radius$/.test(prop) || prop === 'box-shadow') && !lower.includes('var(--') && !['0', 'none', ...WIDE_KEYWORDS].includes(lower))
    return 'radius/shadow literal';
  if (/^(transition|animation)(-|$)/.test(prop) && /(^|[^\w.-])\d*\.?\d+m?s\b/.test(bare)) return 'duration literal';
  for (const m of bare.matchAll(/(^|[^\w.-])(-?\d*\.?\d+)(px|rem|em|ch)\b/g)) {
    const n = Number(m[2]);
    if (n === 0) continue;
    if (n === 1 && m[3] === 'px' && /^(border|outline)/.test(prop)) continue;
    return 'length literal';
  }
  return null;
}

/** Replaces Svelte `{expr}` parts with a sample value: template/string text with `${…}` → `1`, else `1`. */
export function sampleRuntime(value: string): string {
  let out = '';
  for (let i = 0; i < value.length; i++) {
    if (value[i] !== '{') {
      out += value[i];
      continue;
    }
    const end = closing(value, i);
    const expr = value.slice(i + 1, end).trim();
    const lit = expr.match(/^(["'`])([\s\S]*)\1$/);
    out += lit ? lit[2].replace(/\$\{[^}]*\}/g, '1') : '1';
    i = end;
  }
  return out;
}

function checkList(file: string, decls: Decl[], local: boolean, out: Violation[], runtimeAll = false) {
  for (const d of decls) {
    const runtime = runtimeAll || /[{}]/.test(d.value);
    const value = /[{}]/.test(d.value) ? sampleRuntime(d.value) : d.value;
    if (runtime && RUNTIME_EXCEPTIONS[file]?.test(d.prop)) continue;
    const reason = hardcoded(d.prop, value, local);
    if (reason) out.push({ file, line: d.line, prop: d.prop, value: d.value, reason });
  }
}

function blankBlocks(src: string, tag: string): string {
  return src.replace(new RegExp(`<${tag}[^>]*>[\\s\\S]*?</${tag}>`, 'g'), (m) => m.replace(/[^\n]/g, ' '));
}

/** Attribute value starting at `i` (after `=`): quoted string or balanced `{…}`. */
function attrValue(src: string, i: number): { value: string; end: number } {
  const q = src[i];
  if (q === '"' || q === "'") {
    const end = src.indexOf(q, i + 1);
    return { value: src.slice(i + 1, end), end };
  }
  if (q === '{') {
    const end = closing(src, i);
    return { value: src.slice(i, end + 1), end };
  }
  const m = src.slice(i).match(/^[^\s>]+/);
  return { value: m?.[0] ?? '', end: i + (m?.[0].length ?? 0) };
}

export function svelteViolations(file: string, src: string): Violation[] {
  const out: Violation[] = [];
  for (const m of src.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) {
    const start = (m.index ?? 0) + m[0].indexOf('>') + 1;
    for (const rule of parseCss(m[1], lineAt(src, start))) checkList(file, rule.decls, true, out);
  }
  const markup = blankBlocks(blankBlocks(src, 'script'), 'style');
  for (const m of markup.matchAll(/\sstyle(?::([a-zA-Z-]+)(?:\|important)?)?(=)?/g)) {
    const at = (m.index ?? 0) + m[0].length;
    const line = lineAt(markup, m.index ?? 0);
    if (m[1]) {
      const value = m[2] ? attrValue(markup, at).value : `{${m[1]}}`;
      checkList(file, [{ prop: m[1].toLowerCase(), value, line }], false, out);
    } else if (m[2]) {
      const { value } = attrValue(markup, at);
      const expr = value.startsWith('{');
      checkList(file, parseDecls(expr ? sampleRuntime(value) : value, line), false, out, expr);
    }
  }
  return out;
}

const TS_STYLE_PROP =
  /^(color|background(-[a-z-]+)?|border(-[a-z-]+)?|outline(-[a-z-]+)?|font(-[a-z-]+)?|line-height|padding(-[a-z-]+)?|margin(-[a-z-]+)?|(min-|max-)?(width|height)|inset(-[a-z-]+)?|top|left|right|bottom|gap|box-shadow|transition(-[a-z-]+)?|animation(-[a-z-]+)?|cursor|caret-color|fill|stroke|text-decoration(-[a-z-]+)?|opacity)$/;

/** Style values written as JS object entries (`color: '…'`, `fontSize: 13`) in CodeMirror themes. */
export function tsViolations(file: string, input: string): Violation[] {
  const src = blankComments(input).replace(/(^|[^:])\/\/[^\n]*/g, (m, p) => p + m.slice(p.length).replace(/[^\n]/g, ' '));
  const out: Violation[] = [];
  const kebab = (k: string) => k.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`);
  for (const m of src.matchAll(/(['"]?)([a-zA-Z-]+)\1\s*:\s*(?:(['"`])((?:\\.|(?!\3)[\s\S])*?)\3|(-?\d+(?:\.\d+)?)(?![\w.]))/g)) {
    const prop = kebab(m[2]);
    if (!TS_STYLE_PROP.test(prop)) continue;
    const line = lineAt(src, m.index ?? 0);
    if (m[5] !== undefined) {
      const n = Number(m[5]);
      if (prop === 'opacity' || (n === 0 && prop !== 'font-weight' && prop !== 'line-height')) continue;
      out.push({ file, line, prop, value: m[5], reason: 'numeric literal' });
      continue;
    }
    const value = m[4].replace(/\$\{[^}]*\}/g, '1');
    const reason = hardcoded(prop, value, false);
    if (reason) out.push({ file, line, prop, value: m[4], reason });
  }
  return out;
}

export function violations(file: string, src: string): Violation[] {
  return file.endsWith('.svelte') ? svelteViolations(file, src) : tsViolations(file, src);
}

// ---------------------------------------------------------------- var() references

// M11A (AC-30.d): the theme swatch and the sidebar theme dot set their colours inline.
export const RUNTIME_VARS = new Set(['--editor-font', '--editor-font-size', '--ui-zoom', '--swatch-side', '--swatch-main', '--theme-dot']);

export interface Reference {
  file: string;
  line: number;
  name: string;
}

/** `var(--x)` names used in `src`; a name built at runtime (`--m-${m}`) is reported as its prefix. */
export function varReferences(file: string, src: string): Reference[] {
  const text = blankComments(src);
  return [...text.matchAll(/var\(\s*(--[a-zA-Z0-9_-]+)/g)].map((m) => ({ file, line: lineAt(text, m.index ?? 0), name: m[1] }));
}

/** References to tokens tokens.css does not define (a trailing `-` is a runtime-built prefix). */
export function undefinedReferences(refs: Reference[], defined: Set<string>): string[] {
  return refs
    .filter((r) => {
      if (RUNTIME_VARS.has(r.name) || defined.has(r.name)) return false;
      if (r.name.endsWith('-')) return ![...defined].some((d) => d.startsWith(r.name));
      return true;
    })
    .map((r) => `${r.file}:${r.line} ${r.name} undefined`);
}

/** Custom properties defined anywhere in tokens.css. */
export function definedTokens(rules: Rule[]): Set<string> {
  return new Set(rules.flatMap((r) => r.decls.filter((d) => d.prop.startsWith('--')).map((d) => d.prop)));
}

// ---------------------------------------------------------------- contract token set

/** Method colours `--m-*`: the design's methods and protocol kinds, plus HEAD and OPTIONS. */
export const METHODS = ['get', 'post', 'put', 'patch', 'del', 'gql', 'stream', 'other', 'head', 'options'];
/** Code colours `--c-*`. */
export const SYNTAX = ['key', 'str', 'num', 'kw', 'dim', 'bool', 'null', 'punct', 'comment', 'tag', 'attr', 'invalid'];
/** Status-class colours: 2xx, 3xx, 4xx, 5xx. */
export const STATUSES = ['--ok', '--st-3xx', '--warn', '--err'];

export const CONTRACT_TOKENS: string[] = [
  ...['--bg', '--bg-2', '--bg-3', '--bg-sheet', '--bg-elev', '--bg-sidebar', '--bg-toolbar', '--bg-menu', '--bg-app'],
  ...['--fg', '--fg-2', '--fg-3', '--fg-ph', '--fg-on-accent', '--sep', '--sep-strong', '--sep-soft'],
  ...['--fill-1', '--fill-2', '--fill-3', '--ctl-bg', '--ctl-border', '--ctl-shadow'],
  ...['--field-bg', '--field-border', '--field-inset', '--check-bg', '--check-border', '--knob'],
  ...['--accent', '--accent-hover', '--accent-press', '--accent-soft', '--accent-tint', '--focus', '--link'],
  ...['--ok', '--ok-soft', '--warn', '--warn-soft', '--err', '--err-soft', '--dim'],
  ...METHODS.map((m) => `--m-${m}`),
  '--st-3xx',
  ...SYNTAX.map((s) => `--c-${s}`),
  ...['--find', '--find-current', '--diff-ins', '--diff-del'],
  ...['--var-fg', '--var-bg', '--var-bad-fg', '--var-bad-bg', '--var-dyn-fg', '--var-leak-fg', '--badge-fg', '--badge-bg'],
  ...['--font', '--mono', '--fs-chrome', '--fs-small', '--fs-mono', '--fs-title'],
  ...['--fw-regular', '--fw-medium', '--fw-semibold', '--lh-tight', '--lh-normal', '--lh-code'],
  ...['--s05', '--s1', '--s15', '--s2', '--s3', '--s4', '--s5', '--s6', '--s8'],
  ...['--r-xs', '--r-sm', '--r-md', '--r-lg', '--r-xl', '--r-pill', '--hairline', '--sh-1', '--sh-pop', '--sh-modal'],
  ...['--fast', '--normal', '--ease', '--z-menu', '--z-sheet', '--z-toast'],
  ...['--h-sm', '--h-md', '--h-lg', '--h-xl', '--h-field', '--h-titlebar', '--h-pane', '--h-console'],
  ...['--w-traffic', '--w-sidebar', '--inset-side', '--row-tree', '--row-line', '--indent'],
];

/** Milliseconds of a CSS time (`150ms`, `0.2s`, `0`). */
export function ms(value: string): number {
  const v = value.trim();
  const m = v.match(/^(-?\d*\.?\d+)(ms|s)?$/);
  if (!m) throw new Error(`not a time: ${value}`);
  return m[2] === 's' ? Number(m[1]) * 1000 : Number(m[1]);
}
