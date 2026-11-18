// WCAG 2.x contrast of the colour tokens in tokens.css: OKLCH -> OKLab -> linear sRGB (gamut clipped),
// translucent colours composited over their backdrop, relative luminance, checked for light, dark,
// `prefers-contrast: more` and the macOS (translucent sidebar) variants.

import { parse } from 'svelte/compiler';
import { describe, expect, it } from 'vitest';

type Fs = { existsSync(path: URL): boolean; readFileSync(path: URL, encoding: 'utf8'): string };
// Vitest blanks CSS imports (even `?raw`), so the token sheet is read from disk.
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(
  'node:fs',
) as Fs;
const tokensName = './tokens.css';
const tokensUrl = new URL(tokensName, import.meta.url);
const TOKENS_CSS = fs.existsSync(tokensUrl) ? fs.readFileSync(tokensUrl, 'utf8') : '';

type Node = { type?: string; start?: number; end?: number; [key: string]: unknown };
type Declaration = { property: string; value: string; selectors: string[]; media: string[]; order: number };
type State = { theme: 'light' | 'dark'; macos: boolean; more: boolean };
/** Gamma-encoded sRGB channels in [0, 1] plus alpha. */
type Rgba = { r: number; g: number; b: number; a: number };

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

function declarations(css: string): Declaration[] {
  const source = `<style>${css}</style>`;
  const out: Declaration[] = [];
  const walk = (nodes: Node[], selectors: string[], media: string[]) => {
    for (const node of nodes) {
      if (node.type === 'Declaration') {
        const value = String(node.value).replace(/!important/i, '').trim();
        out.push({ property: String(node.property), value, selectors, media, order: out.length });
      } else if (node.type === 'Rule') {
        const prelude = node.prelude as Node;
        const block = node.block as Node;
        walk(block.children as Node[], splitList(source.slice(Number(prelude.start), Number(prelude.end))), media);
      } else if (node.type === 'Atrule' && node.block) {
        const inner = node.name === 'media' ? [...media, String(node.prelude)] : media;
        walk((node.block as Node).children as Node[], selectors, inner);
      }
    }
  };
  const sheet = parse(source, { modern: true }).css as unknown as Node | null;
  if (sheet) walk(sheet.children as Node[], [], []);
  return out;
}

function mediaMatches(query: string, s: State): boolean {
  return splitList(query).some((alternative) =>
    alternative.split(/\band\b/).every((part) => {
      const feature = /^\(\s*([\w-]+)\s*:\s*([\w-]+)\s*\)$/.exec(part.trim());
      if (!feature) return ['screen', 'all'].includes(part.trim());
      const [, name, value] = feature;
      if (name === 'prefers-color-scheme') return value === s.theme;
      if (name === 'prefers-contrast') return value === 'more' ? s.more : value === 'no-preference' && !s.more;
      if (name === 'prefers-reduced-motion') return value === 'no-preference';
      return false;
    }),
  );
}

/** Whether a selector matches `<html>` in state `s`, with its specificity; null for selectors of other elements. */
function matchRoot(selector: string, s: State): { matches: boolean; specificity: number } | null {
  const classes = s.macos ? ['platform-macos'] : [];
  const attributes: Record<string, string> = { 'data-theme': s.theme, 'data-theme-ready': '' };
  let rest = selector.trim();
  let specificity = 0;
  let matches = true;
  while (rest) {
    let m: RegExpExecArray | null;
    if ((m = /^html\b/.exec(rest))) specificity += 1;
    else if ((m = /^\*/.exec(rest))) specificity += 0;
    else if ((m = /^:root\b/.exec(rest))) specificity += 100;
    else if ((m = /^\.([\w-]+)/.exec(rest))) {
      specificity += 100;
      matches &&= classes.includes(m[1]);
    } else if ((m = /^\[([\w-]+)(?:=(['"]?)([^'"\]]*)\2)?\]/.exec(rest))) {
      specificity += 100;
      const actual = attributes[m[1]];
      matches &&= actual !== undefined && (m[3] === undefined || actual === m[3]);
    } else if ((m = /^:not\(([^()]*)\)/.exec(rest))) {
      const inner = matchRoot(m[1], s);
      if (!inner) return null;
      specificity += inner.specificity;
      matches &&= !inner.matches;
    } else return null;
    rest = rest.slice(m[0].length);
  }
  return { matches, specificity };
}

/** Custom properties on `<html>` in state `s`, after the cascade (specificity, then source order). */
function variables(decls: Declaration[], s: State): Map<string, string> {
  const winners = new Map<string, { specificity: number; order: number; value: string }>();
  for (const d of decls) {
    if (!d.property.startsWith('--') || !d.media.every((q) => mediaMatches(q, s))) continue;
    let best: number | null = null;
    for (const selector of d.selectors) {
      const hit = matchRoot(selector, s);
      if (hit?.matches && (best === null || hit.specificity > best)) best = hit.specificity;
    }
    if (best === null) continue;
    const prev = winners.get(d.property);
    if (!prev || best > prev.specificity || (best === prev.specificity && d.order > prev.order)) {
      winners.set(d.property, { specificity: best, order: d.order, value: d.value });
    }
  }
  return new Map([...winners].map(([name, w]) => [name, w.value]));
}

const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const toGamma = (c: number) => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055);
const clip = (c: number) => Math.min(1, Math.max(0, c));

function oklch(l: number, c: number, hueDeg: number, a: number): Rgba {
  const h = (hueDeg * Math.PI) / 180;
  const A = c * Math.cos(h);
  const B = c * Math.sin(h);
  const l_ = (l + 0.3963377774 * A + 0.2158037573 * B) ** 3;
  const m_ = (l - 0.1055613458 * A - 0.0638541728 * B) ** 3;
  const s_ = (l - 0.0894841775 * A - 1.291485548 * B) ** 3;
  const r = 4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_;
  const g = -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_;
  const b = -0.0041960863 * l_ - 0.7034186147 * m_ + 1.707614701 * s_;
  return { r: toGamma(clip(r)), g: toGamma(clip(g)), b: toGamma(clip(b)), a };
}

function parseColor(value: string): Rgba | null {
  if (/^transparent$/i.test(value)) return { r: 0, g: 0, b: 0, a: 0 };
  const m = /^oklch\(\s*([\d.]+%?)\s+([\d.]+%?)\s+([\d.]+(?:deg)?|none)\s*(?:\/\s*([\d.]+%?))?\s*\)$/i.exec(value);
  if (!m) return null;
  const amount = (raw: string, percentOf: number) =>
    raw.endsWith('%') ? (parseFloat(raw) / 100) * percentOf : parseFloat(raw);
  const hue = m[3] === 'none' ? 0 : parseFloat(m[3]);
  return oklch(amount(m[1], 1), amount(m[2], 0.4), hue, m[4] === undefined ? 1 : amount(m[4], 1));
}

/** Resolves a token (through `var()` aliases) or a colour literal to a colour; throws naming it when it cannot. */
function colorOf(name: string, vars: Map<string, string>, chain: string[] = []): Rgba {
  if (!name.startsWith('--')) {
    const literal = parseColor(name);
    if (!literal) throw new Error(`${name}: not a colour`);
    return literal;
  }
  if (chain.includes(name)) throw new Error(`${name}: alias cycle ${[...chain, name].join(' -> ')}`);
  const value = vars.get(name);
  if (value === undefined) throw new Error(`${name}: not defined${chain.length ? ` (via ${chain.join(' -> ')})` : ''}`);
  const alias = /^var\(\s*(--[\w-]+)\s*(?:,[^()]*)?\)$/.exec(value);
  if (alias) return colorOf(alias[1], vars, [...chain, name]);
  const color = parseColor(value);
  if (!color) throw new Error(`${name}: not a colour: ${value}`);
  return color;
}

/** `fg` painted over the opaque `bg`, blended in gamma-encoded sRGB like browsers do. */
function over(fg: Rgba, bg: Rgba): Rgba {
  const mix = (f: number, b: number) => f * fg.a + b * (1 - fg.a);
  return { r: mix(fg.r, bg.r), g: mix(fg.g, bg.g), b: mix(fg.b, bg.b), a: 1 };
}

const luminance = (c: Rgba) => 0.2126 * toLinear(c.r) + 0.7152 * toLinear(c.g) + 0.0722 * toLinear(c.b);

function contrast(a: Rgba, b: Rgba): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** Lowest contrast of `fg` on `bg`; a translucent `bg` is taken over both the window and the pane colour. */
function ratio(fg: string, bg: string, vars: Map<string, string>): number {
  const back = colorOf(bg, vars);
  const backdrops = back.a < 1 ? ['--color-bg', '--color-surface'].map((n) => [n, colorOf(n, vars)] as const) : [];
  const grounds = backdrops.length
    ? backdrops.map(([n, base]) => {
        if (base.a < 1) throw new Error(`${bg}: translucent over translucent ${n}`);
        return over(back, base);
      })
    : [back];
  return Math.min(...grounds.map((ground) => contrast(over(colorOf(fg, vars), ground), ground)));
}

const LIGHT: State = { theme: 'light', macos: false, more: false };
const DARK: State = { theme: 'dark', macos: false, more: false };
const LIGHT_MORE: State = { ...LIGHT, more: true };
const DARK_MORE: State = { ...DARK, more: true };
const MAC_LIGHT: State = { ...LIGHT, macos: true };
const MAC_DARK: State = { ...DARK, macos: true };
const MAC_LIGHT_MORE: State = { ...MAC_LIGHT, more: true };
const MAC_DARK_MORE: State = { ...MAC_DARK, more: true };
const ALL_STATES = [LIGHT, DARK, LIGHT_MORE, DARK_MORE, MAC_LIGHT, MAC_DARK, MAC_LIGHT_MORE, MAC_DARK_MORE];
const label = (s: State) => `${s.macos ? 'macos ' : ''}${s.theme}${s.more ? ' more-contrast' : ''}`;

const METHODS = ['get', 'post', 'put', 'patch', 'delete', 'head', 'options', 'other'].map((m) => `--color-method-${m}`);
const STATUSES = ['2xx', '3xx', '4xx', '5xx'].map((s) => `--color-status-${s}`);
const SYNTAX = [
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
].map((s) => `--color-syntax-${s}`);

type Pair = readonly [fg: string, bg: string];
const TEXT_PAIRS: Pair[] = [
  ['--color-text', '--color-bg'],
  ['--color-text', '--color-surface'],
  ['--color-text', '--color-surface-2'],
  ['--color-text-muted', '--color-bg'],
  ['--color-text-muted', '--color-surface'],
  ['--color-accent-text', '--color-accent'],
  ['--color-danger', '--color-surface'],
  ...[...METHODS, ...STATUSES, ...SYNTAX].map((fg) => [fg, '--color-surface'] as const),
  ['--color-text', '--color-selection'],
  ['--color-text', '--color-search'],
  ['--color-text', '--color-search-current'],
];
const UI_PAIRS: Pair[] = [
  ['--color-border-strong', '--color-surface'],
  ['--color-focus-ring', '--color-surface'],
  ['--color-focus-ring', '--color-bg'],
  ['--color-accent', '--color-surface'],
];
const SIDEBAR_PAIRS: Pair[] = [
  ['--color-text', '--color-sidebar'],
  ['--color-text-muted', '--color-sidebar'],
  ...METHODS.map((fg) => [fg, '--color-sidebar'] as const),
];

/** Pairs below `min` (or unresolvable) in state `s` of the sheet `css`, as readable lines naming the pair. */
function failures(pairs: readonly Pair[], s: State, min = 4.5, css = TOKENS_CSS): string[] {
  const vars = variables(declarations(css), s);
  return pairs.flatMap(([fg, bg]) => {
    try {
      const r = ratio(fg, bg, vars);
      return r >= min ? [] : [`${label(s)}: ${fg} on ${bg} = ${r.toFixed(2)} < ${min}`];
    } catch (e) {
      return [`${label(s)}: ${(e as Error).message}`];
    }
  });
}

const alpha = (name: string, s: State) => colorOf(name, variables(declarations(TOKENS_CSS), s)).a;

describe('contrast', () => {
  it('black on white is 21:1 and a colour on itself is 1:1', () => {
    const black = parseColor('oklch(0 0 0)');
    const white = parseColor('oklch(100% 0 0)');
    const tint = parseColor('oklch(0.62 0.14 256)');
    if (!black || !white || !tint) throw new Error('OKLCH literals must parse');
    expect(Math.abs(contrast(black, white) - 21)).toBeLessThanOrEqual(0.01);
    expect(contrast(tint, tint)).toBe(1);
  });

  it('fails with the token name when a colour cannot be resolved', () => {
    const sheet =
      ':root { --color-text: var(--color-ink); --color-bg: var(--color-loop); --color-loop: var(--color-bg); }';
    const found = failures([['--color-text', '--color-bg']], LIGHT, 4.5, sheet);
    expect(found).toHaveLength(1);
    expect(found[0]).toMatch(/--color-ink|--color-bg|--color-loop/);
    expect(() => colorOf('--color-text', variables(declarations(sheet), LIGHT))).toThrow(/--color-ink/);
    expect(() => colorOf('--color-bg', variables(declarations(sheet), LIGHT))).toThrow(/alias cycle/);
  });

  it('normal text reaches 4.5:1 in light', () => {
    expect(TOKENS_CSS).not.toBe('');
    expect(failures(TEXT_PAIRS, LIGHT)).toEqual([]);
  });

  it('normal text reaches 4.5:1 in dark', () => {
    expect(TOKENS_CSS).not.toBe('');
    expect(failures(TEXT_PAIRS, DARK)).toEqual([]);
  });

  it('control borders, focus ring and accent reach 3:1 in light and dark', () => {
    expect(TOKENS_CSS).not.toBe('');
    expect([LIGHT, DARK].flatMap((s) => failures(UI_PAIRS, s, 3))).toEqual([]);
  });

  it('with prefers-contrast: more every pair still passes and the sidebar is opaque', () => {
    expect(TOKENS_CSS).not.toBe('');
    const states = [LIGHT_MORE, DARK_MORE, MAC_LIGHT_MORE, MAC_DARK_MORE];
    expect(
      states.flatMap((s) => [...failures(TEXT_PAIRS, s), ...failures(UI_PAIRS, s, 3)]),
    ).toEqual([]);
    for (const s of states) expect(alpha('--color-sidebar', s), label(s)).toBe(1);
  });

  it('an opaque sidebar keeps text, muted text and method colours at 4.5:1', () => {
    expect(TOKENS_CSS).not.toBe('');
    const states = [LIGHT, DARK, LIGHT_MORE, DARK_MORE, MAC_LIGHT_MORE, MAC_DARK_MORE];
    expect(states.flatMap((s) => failures(SIDEBAR_PAIRS, s))).toEqual([]);
  });

  it('on macOS the sidebar is translucent and the app background transparent', () => {
    for (const s of [MAC_LIGHT, MAC_DARK]) {
      expect(alpha('--color-sidebar', s), label(s)).toBeLessThan(1);
      expect(alpha('--color-app-bg', s), label(s)).toBe(0);
    }
  });

  it('outside macOS the sidebar and app background are opaque, and surfaces are opaque everywhere', () => {
    for (const s of [LIGHT, DARK, LIGHT_MORE, DARK_MORE]) {
      expect(alpha('--color-sidebar', s), label(s)).toBe(1);
      expect(alpha('--color-app-bg', s), label(s)).toBe(1);
    }
    for (const s of ALL_STATES) expect(alpha('--color-surface', s), label(s)).toBe(1);
  });

  describe('AC-24 desktop pro tokens', () => {
    const NEW_TEXT_PAIRS: Pair[] = [
      ['--color-text', '--color-diff-insert-bg'],
      ['--color-text', '--color-diff-delete-bg'],
      ['--color-text', '--color-palette-selected'],
      ['--color-console-error', '--color-surface'],
      ['--color-console-warn', '--color-surface'],
      ['--color-text-disabled', '--color-surface'],
    ];
    const NEW_UI_PAIRS: Pair[] = [
      ['--color-focus-ring', '--color-palette-selected'],
      ['--color-border-strong', '--color-palette-selected'],
      ['--color-focus-ring', '--color-surface'],
      ['--color-border-strong', '--color-surface'],
    ];

    it('ac24_b: --color-text on the diff insert background reaches 4.5:1 in both themes', () => {
      expect(TOKENS_CSS).not.toBe('');
      for (const s of [LIGHT, DARK]) {
        const vars = variables(declarations(TOKENS_CSS), s);
        expect(ratio('--color-text', '--color-diff-insert-bg', vars), label(s)).toBeGreaterThanOrEqual(4.5);
      }
    });

    it.each([LIGHT, DARK, LIGHT_MORE, DARK_MORE].map((s) => [label(s), s] as const))(
      'ac24_b: new normal-text pairs reach 4.5:1 in %s',
      (_, s) => {
        expect(TOKENS_CSS).not.toBe('');
        expect(failures(NEW_TEXT_PAIRS, s, 4.5)).toEqual([]);
      },
    );

    it.each([LIGHT, DARK].map((s) => [label(s), s] as const))(
      'ac24_c: focus ring and control borders on palette/console backgrounds reach 3:1 in %s',
      (_, s) => {
        expect(TOKENS_CSS).not.toBe('');
        expect(failures(NEW_UI_PAIRS, s, 3)).toEqual([]);
      },
    );

    it('ac24_d: failures reports exactly the deliberately bad pair', () => {
      const bad: Pair = ['oklch(0.6 0 0)', 'oklch(0.65 0 0)'];
      const good: Pair = ['oklch(0 0 0)', 'oklch(1 0 0)'];
      for (const s of [LIGHT, DARK]) {
        const found = failures([good, bad, good], s);
        expect(found, label(s)).toHaveLength(1);
        expect(found[0]).toContain('oklch(0.6 0 0)');
        expect(found[0]).toContain('oklch(0.65 0 0)');
      }
      expect(failures([bad], LIGHT, 3)).toHaveLength(1);
      expect(failures([good], LIGHT)).toEqual([]);
    });
  });

  describe('AC-09.j template and origin badge tokens', () => {
    const TEMPLATE_TEXT_PAIRS: Pair[] = [
      ['--template-defined-fg', '--template-defined-bg'],
      ['--template-undefined-fg', '--color-surface'],
      ['--template-dynamic-fg', '--color-surface'],
      ['--origin-badge-fg', '--origin-badge-bg'],
    ];
    const TEMPLATE_UI_PAIRS: Pair[] = [['--template-undefined-underline', '--color-surface']];
    const STATES = [LIGHT, DARK, LIGHT_MORE, DARK_MORE].map((s) => [label(s), s] as const);

    it.each(STATES)('ac09_j: template token and origin badge text reaches 4.5:1 in %s', (_, s) => {
      expect(TOKENS_CSS).not.toBe('');
      expect(failures(TEMPLATE_TEXT_PAIRS, s, 4.5)).toEqual([]);
    });

    it.each(STATES)('ac09_j: the undefined-variable underline reaches 3:1 in %s', (_, s) => {
      expect(TOKENS_CSS).not.toBe('');
      expect(failures(TEMPLATE_UI_PAIRS, s, 3)).toEqual([]);
    });

    it('ac09_j: every template and origin badge colour is declared in light and dark', () => {
      expect(TOKENS_CSS).not.toBe('');
      const names = [
        '--template-defined-fg',
        '--template-defined-bg',
        '--template-undefined-fg',
        '--template-undefined-underline',
        '--template-dynamic-fg',
        '--origin-badge-fg',
        '--origin-badge-bg',
      ];
      for (const s of [LIGHT, DARK]) {
        const vars = variables(declarations(TOKENS_CSS), s);
        for (const name of names) expect(() => colorOf(name, vars), `${label(s)} ${name}`).not.toThrow();
      }
    });
  });

  describe('AC-21.f leak marking tokens', () => {
    const LEAK = ['--template-leak-fg', '--template-leak-underline'];
    const LEAK_PAIRS: Pair[] = LEAK.flatMap((fg) => [[fg, '--color-surface'] as const, [fg, '--color-bg'] as const]);
    const STATES = [LIGHT, DARK, LIGHT_MORE, DARK_MORE].map((s) => [label(s), s] as const);

    it.each(STATES)('ac21_f: leak colours reach 4.5:1 in %s', (_, s) => {
      expect(TOKENS_CSS).not.toBe('');
      expect(failures(LEAK_PAIRS, s, 4.5)).toEqual([]);
    });

    it('ac21_f: leak colours are declared for light and for dark', () => {
      expect(TOKENS_CSS).not.toBe('');
      for (const s of [LIGHT, DARK]) {
        const vars = variables(declarations(TOKENS_CSS), s);
        for (const name of LEAK) expect(() => colorOf(name, vars), `${label(s)} ${name}`).not.toThrow();
      }
    });
  });
});
