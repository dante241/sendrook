// WCAG 2.x contrast of the colour tokens in tokens.css, in light, dark, `prefers-contrast: more` and the
// macOS (translucent sidebar) variants. Token values are resolved through their var() aliases and read
// with the app's colour parser; translucent colours are composited over the window background.

import { parse } from 'svelte/compiler';
import { describe, expect, it } from 'vitest';
import { applyAppearance } from './appearance';
import { parseColor } from './color';

type Fs = { readFileSync(path: string, encoding: 'utf8'): string };
// Vitest blanks CSS imports (even `?raw`), so the token sheet is read from disk.
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(
  'node:fs',
) as Fs;
const here = decodeURIComponent(new URL(import.meta.url).pathname).replace(/^\/([A-Za-z]:)/, '$1');
const TOKENS_CSS = fs.readFileSync(here.replace(/[^/]+$/, 'tokens.css'), 'utf8');

type Node = { type?: string; start?: number; end?: number; [key: string]: unknown };
type Declaration = { property: string; value: string; selectors: string[]; media: string[]; order: number };
type State = { theme: 'light' | 'dark'; macos: boolean; more: boolean };
/** sRGB channels and alpha in [0, 1], as `parseColor` returns them. */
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

/** The value of token `name` with every `var(--x)` replaced by the value of `--x`, recursively. */
function substituted(name: string, vars: Map<string, string>, chain: string[] = []): string {
  if (chain.includes(name)) throw new Error(`${name}: alias cycle ${[...chain, name].join(' -> ')}`);
  const value = vars.get(name);
  if (value === undefined) throw new Error(`${name}: not defined${chain.length ? ` (via ${chain.join(' -> ')})` : ''}`);
  return value.replace(/var\(\s*(--[\w-]+)\s*\)/g, (_, ref: string) => substituted(ref, vars, [...chain, name]));
}

/** Colour of token `name`, read by the app's parser; throws naming the token when it is not a colour. */
function colorOf(name: string, vars: Map<string, string>): Rgba {
  const value = substituted(name, vars);
  const color = parseColor(value);
  if (!color) throw new Error(`${name}: not a colour: ${value}`);
  return color;
}

const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const luminance = (c: Rgba) => 0.2126 * toLinear(c.r) + 0.7152 * toLinear(c.g) + 0.0722 * toLinear(c.b);

/** WCAG 2.x contrast ratio of two opaque colours. */
function contrast(a: Rgba, b: Rgba): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** `fg` painted over the opaque `bg`, blended in gamma-encoded sRGB like browsers do. */
function over(fg: Rgba, bg: Rgba): Rgba {
  const mix = (f: number, b: number) => f * fg.a + b * (1 - fg.a);
  return { r: mix(fg.r, bg.r), g: mix(fg.g, bg.g), b: mix(fg.b, bg.b), a: 1 };
}

/** The window background every translucent layer ends up on. */
const WINDOW = '--bg';

/**
 * Opaque colour of a background written as layers, top first: `--fill-2 over --bg-sidebar` is the fill
 * painted on the sidebar; the last layer is painted on the window background.
 */
function ground(spec: string, vars: Map<string, string>): Rgba {
  const base = colorOf(WINDOW, vars);
  if (base.a < 1) throw new Error(`${WINDOW}: the window background must be opaque`);
  return spec.split(/\s+over\s+/).reduceRight((under, layer) => over(colorOf(layer, vars), under), base);
}

/** Contrast of `fg` (composited) on the background `bg` (layers, see `ground`). */
function ratio(fg: string, bg: string, vars: Map<string, string>): number {
  const back = ground(bg, vars);
  return contrast(over(colorOf(fg, vars), back), back);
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
const MORE_STATES = [LIGHT_MORE, DARK_MORE, MAC_LIGHT_MORE, MAC_DARK_MORE];
const label = (s: State) => `${s.macos ? 'macos ' : ''}${s.theme}${s.more ? ' more-contrast' : ''}`;

const tokenVars = (s: State, css = TOKENS_CSS) => variables(declarations(css), s);

/** Every token of the sheet whose name matches `family` (e.g. all `--m-*` method colours). */
const family = (prefix: string) => [...tokenVars(LIGHT).keys()].filter((name) => name.startsWith(prefix)).sort();

type Pair = readonly [fg: string, bg: string];
const pairs = (fgs: string[], bgs: string[]): Pair[] => fgs.flatMap((fg) => bgs.map((bg) => [fg, bg] as const));

/** Surfaces text sits on (D10); the sidebar and the toast are translucent layers over the window. */
const SURFACES = ['--bg', '--bg-2', '--bg-3', '--bg-sheet', '--bg-toolbar', '--bg-sidebar', '--toast'];
const surfaces = (s: State) => (s.theme === 'dark' ? [...SURFACES, '--bg-elev'] : SURFACES);

/** The D10 text matrix in state `s`. */
function textPairs(s: State): Pair[] {
  const text = ['--fg', '--fg-2', '--fg-3', '--fg-ph', '--link', '--ok', '--warn', '--err', '--var-fg'];
  return [
    ...pairs([...text, ...family('--m-'), ...family('--c-')], surfaces(s)),
    // Placeholder in the sidebar search field and in a text field.
    ['--fg-ph', '--fill-2 over --bg-sidebar'],
    ['--fg-ph', '--field-bg'],
    // Text on the current find match.
    ['--fg', '--find-current'],
    // Menus and popovers: rows, a gone workspace's hint, the popover search field, the open workspace's path.
    ...pairs(['--fg', '--fg-2', '--fg-3'], ['--bg-menu']),
    ['--fg-ph', '--bg-menu'],
    ['--fg-2', '--sel-bg over --bg-menu'],
    // The method picker: each method on its menu, the highlighted one mixed like a selected row (see below).
    ...pairs(family('--m-'), ['--bg-menu']),
    // An error status on a selected sidebar row (history: 4xx/5xx, failed send).
    ['--err', '--sel-bg over --bg-sidebar'],
    // The solid lead tags of a pop-up option (the A / B markers of a comparison).
    ['--bg', '--m-post'],
    ['--fg-on-accent', '--accent'],
    // A disabled toggle chip, off and pressed, on the assistant header (--bg-2 light, --bg-elev dark).
    ...pairs(['--badge-fg', '--sel-fg'], ['--bg-2', '--bg-elev']),
  ];
}

/**
 * Tokens drawn as decoration only (the border of a button that carries a text label, dividers), so they
 * are not held to the 3:1 non-text minimum. Closed list: an input or checkbox border is never on it.
 */
const NON_TEXT_EXEMPT: readonly string[] = ['--ctl-border', '--sep', '--sep-strong', '--sep-soft'];

/**
 * Borders that are not text; those outside `NON_TEXT_EXEMPT` must reach 3:1. The focus ring is the
 * translucent ring of the design and is pinned to its values instead.
 */
const NON_TEXT = ['--field-border', '--check-border', '--ctl-border', '--sep', '--sep-strong', '--sep-soft'];
const NON_TEXT_SURFACES = ['--bg', '--bg-2', '--bg-sheet', '--bg-menu'];
const nonTextPairs = (): Pair[] =>
  pairs(
    NON_TEXT.filter((name) => !NON_TEXT_EXEMPT.includes(name)),
    NON_TEXT_SURFACES,
  );

/**
 * The grounds the one selected style (D65) is drawn on: the panes (section and response tabs), the toolbar
 * strip (request tabs), the sidebar (rows) and the segmented track in the sidebar and in a pane.
 */
const SEL_GROUNDS = ['--bg', '--bg-2', '--bg-toolbar', '--bg-sidebar', '--fill-2 over --bg-sidebar', '--fill-2 over --bg', '--bg-menu'];
const selectionPairs = (): Pair[] => SEL_GROUNDS.map((g) => ['--sel-fg', `--sel-bg over ${g}`] as const);

/**
 * Failures of the selected style in state `s`: its text under 4.5:1 on the tint, a tint that does not stand
 * out from the window (1.1:1), or selected text that is the normal text colour.
 */
function selectionFailures(s: State, css = TOKENS_CSS): string[] {
  const vars = tokenVars(s, css);
  const out = failures(selectionPairs(), s, 4.5, css);
  const tint = contrast(ground('--sel-bg over --bg', vars), ground('--bg', vars));
  if (tint < 1.1) out.push(`${label(s)}: --sel-bg over --bg = ${tint.toFixed(2)} < 1.1 against --bg`);
  const sel = colorOf('--sel-fg', vars);
  const fg = colorOf('--fg', vars);
  if ((['r', 'g', 'b'] as const).every((k) => Math.abs(sel[k] - fg[k]) < 1 / 255)) out.push(`${label(s)}: --sel-fg is --fg`);
  return out;
}

/** Workspace avatars: white initials on every palette colour. */
const avatarPairs = (): Pair[] => family('--avatar-').filter((n) => n !== '--avatar-fg').map((bg) => ['--avatar-fg', bg] as const);

/** Pairs below `min` (or unresolvable) in state `s` of the sheet `css`, one line per pair naming it. */
function failures(list: readonly Pair[], s: State, min: number, css = TOKENS_CSS): string[] {
  const vars = tokenVars(s, css);
  return list.flatMap(([fg, bg]) => {
    try {
      const r = ratio(fg, bg, vars);
      return r >= min ? [] : [`${label(s)}: ${fg} on ${bg} = ${r.toFixed(2)} < ${min}`];
    } catch (e) {
      return [`${label(s)}: ${fg} on ${bg}: ${(e as Error).message}`];
    }
  });
}

const byState = (states: State[]) => states.map((s) => [label(s), s] as const);

/** Expects two colours to be the same (channels to 8-bit precision). */
function expectSameColour(actual: Rgba | null, expected: Rgba | null, what: string) {
  expect(actual, what).not.toBeNull();
  expect(expected, what).not.toBeNull();
  for (const k of ['r', 'g', 'b', 'a'] as const) expect(actual![k], `${what} ${k}`).toBeCloseTo(expected![k], 2);
}

describe('parseColor', () => {
  it('reads #RRGGBB', () => {
    expectSameColour(parseColor('#FFFFFF'), { r: 1, g: 1, b: 1, a: 1 }, '#FFFFFF');
    expectSameColour(parseColor('#000000'), { r: 0, g: 0, b: 0, a: 1 }, '#000000');
    const c = parseColor('#0A64D6');
    expect(c?.r).toBeCloseTo(10 / 255, 6);
    expect(c?.g).toBeCloseTo(100 / 255, 6);
    expect(c?.b).toBeCloseTo(214 / 255, 6);
    expect(c?.a).toBe(1);
  });

  it('reads rgba()', () => {
    const black = parseColor('rgba(0,0,0,.44)');
    expectSameColour(black, { r: 0, g: 0, b: 0, a: 0.44 }, 'black .44');
    const white = parseColor('rgba(255, 255, 255, 0.38)');
    expectSameColour(white, { r: 1, g: 1, b: 1, a: 0.38 }, 'white .38');
    const blue = parseColor('rgba(10,100,214,.16)');
    expect(blue?.g).toBeCloseTo(100 / 255, 6);
    expect(blue?.a).toBeCloseTo(0.16, 6);
  });

  it('reads transparent', () => {
    expect(parseColor('transparent')?.a).toBe(0);
  });

  it('reads color-mix(in srgb, …)', () => {
    const accent = parseColor('#0A64D6');
    // A colour mixed with itself is that colour, whatever the shares.
    expectSameColour(parseColor('color-mix(in srgb, #0A64D6 40%, #0A64D6)'), accent, 'self mix');
    // The whole share of the first colour gives the first colour.
    expectSameColour(parseColor('color-mix(in srgb, #0A64D6 100%, black)'), accent, 'full share');
    // Mixed with transparent, the alpha is the share of the opaque colour.
    expect(parseColor('color-mix(in srgb, #0A64D6 10%, transparent)')?.a).toBeCloseTo(0.1, 6);
    // Mixed with black, the result stays opaque and is darker than the colour.
    const press = parseColor('color-mix(in srgb, #0A64D6 76%, black)');
    expect(press?.a).toBeCloseTo(1, 6);
    expect(press!.b).toBeLessThan(accent!.b);
  });

  it('returns null for what is not a colour', () => {
    expect(parseColor('oops')).toBeNull();
    expect(parseColor('0 1px 2px rgba(0,0,0,.1)')).toBeNull();
    expect(parseColor('12px')).toBeNull();
  });
});

describe('contrast matrix', () => {
  it.each(byState(ALL_STATES))('text reaches 4.5:1 in %s', (_, s) => {
    expect(TOKENS_CSS).not.toBe('');
    expect(failures(textPairs(s), s, 4.5)).toEqual([]);
  });

  it.each(byState(ALL_STATES))('borders outside the exemption reach 3:1 in %s', (_, s) => {
    expect(TOKENS_CSS).not.toBe('');
    expect(failures(nonTextPairs(), s, 3)).toEqual([]);
  });

  it('the 3:1 exemption is exactly the button border and the separators', () => {
    expect([...NON_TEXT_EXEMPT].sort()).toEqual(['--ctl-border', '--sep', '--sep-soft', '--sep-strong']);
  });

  it('field and checkbox borders are never exempt', () => {
    for (const name of ['--field-border', '--check-border']) {
      expect(NON_TEXT_EXEMPT, name).not.toContain(name);
      expect(nonTextPairs().some(([fg]) => fg === name), name).toBe(true);
    }
  });

  it('with prefers-contrast: more the separator reaches 3:1 and the sidebar is opaque', () => {
    expect(TOKENS_CSS).not.toBe('');
    expect(MORE_STATES.flatMap((s) => failures(pairs(['--sep'], NON_TEXT_SURFACES), s, 3))).toEqual([]);
    for (const s of MORE_STATES) expect(colorOf('--bg-sidebar', tokenVars(s)).a, label(s)).toBe(1);
  });

  it.each(byState(ALL_STATES))('the selected style: text 4.5:1 on its tint, tint apart from the window, text not --fg in %s', (_, s) => {
    expect(TOKENS_CSS).not.toBe('');
    expect(selectionFailures(s)).toEqual([]);
  });

  it.each(byState(ALL_STATES))('the selection mark reaches 3:1 on every selection ground and on its tint in %s', (_, s) => {
    const grounds = SEL_GROUNDS.flatMap((g) => [g, `--sel-bg over ${g}`]);
    expect(failures(pairs(['--sel-mark'], grounds), s, 3)).toEqual([]);
  });

  it.each(byState(ALL_STATES))('selected section-tab text (no tint) reaches 4.5:1 on every selection ground in %s', (_, s) => {
    expect(failures(pairs(['--sel-fg'], SEL_GROUNDS), s, 4.5)).toEqual([]);
  });

  it('selected text as the normal text colour fails in light and dark', () => {
    const sheet = `${TOKENS_CSS}\n:root, :root[data-theme='dark'] { --sel-fg: var(--fg); }`;
    for (const s of [LIGHT, DARK]) expect(selectionFailures(s, sheet), label(s)).toContain(`${label(s)}: --sel-fg is --fg`);
  });

  it('the selected text and tint derive from --accent', () => {
    for (const s of [LIGHT, DARK]) {
      const raw = (name: string) => substituted(name, new Map([...tokenVars(s)].map(([k, v]) => [k, k === '--accent' ? 'ACCENT' : v])));
      expect(raw('--sel-bg'), label(s)).toContain('ACCENT');
      expect(raw('--sel-fg'), label(s)).toContain('ACCENT');
    }
  });

  it.each(byState(ALL_STATES))('workspace avatar initials reach 4.5:1 on every avatar colour in %s', (_, s) => {
    expect(avatarPairs().length).toBeGreaterThanOrEqual(6);
    expect(failures(avatarPairs(), s, 4.5)).toEqual([]);
  });

  it('a rename field in a selected row has --fg text on its own field background', () => {
    for (const s of ALL_STATES) expect(failures([['--fg', '--field-bg']], s, 4.5)).toEqual([]);
  });

  it('a dark --fg-3 of #98989F fails the matrix and names the pair --fg-3 on --bg-elev', () => {
    const sheet = `${TOKENS_CSS}\n:root[data-theme='dark'] { --fg-3: #98989F; }`;
    const found = failures(textPairs(DARK), DARK, 4.5, sheet);
    expect(found.some((line) => line.includes('--fg-3 on --bg-elev'))).toBe(true);
  });
});

describe('drop overlay', () => {
  /** As specified: title --fg and caption --fg-2 on the --accent-soft wash over the --bg/--bg-2 panes. */
  const overlayPairs = (): Pair[] => pairs(['--fg', '--fg-2'], ['--accent-soft over --bg', '--accent-soft over --bg-2']);

  it.each(byState([LIGHT, DARK]))('the overlay text reaches 4.5:1 on its background in %s', (_, s) => {
    expect(failures(overlayPairs(), s, 4.5)).toEqual([]);
  });
});

describe('environment pill', () => {
  const ENV_COLOURS = ['green', 'amber', 'red', 'gray'];
  /** Each status-bar environment pill: its text colour on its tint, painted on the window background. */
  const envPairs = (): Pair[] => ENV_COLOURS.map((c) => [`--env-${c}-fg`, `--env-${c}-tint over --bg`] as const);

  it.each(byState(ALL_STATES))('the text of every environment tint reaches 4.5:1 in %s', (_, s) => {
    expect(failures(envPairs(), s, 4.5)).toEqual([]);
  });

  it('a tint as strong as the environment colour itself fails the matrix', () => {
    const css = `${TOKENS_CSS}\n:root { --env-red-tint: var(--env-red); }`;
    expect(failures(envPairs(), LIGHT, 4.5, css)).toEqual([expect.stringContaining('--env-red-fg on --env-red-tint over --bg')]);
  });

  it.each(byState([LIGHT, DARK]))('the production tint stands out from the window in %s', (_, s) => {
    // The red pill must read as a coloured surface, not as the plain status bar.
    const vars = tokenVars(s);
    expect(contrast(ground('--env-red-tint', vars), ground('--bg', vars))).toBeGreaterThan(1.1);
  });
});

describe('adjusted values', () => {
  const expectToken = (name: string, s: State, hex: string) =>
    expectSameColour(colorOf(name, tokenVars(s)), parseColor(hex), `${label(s)} ${name}`);

  it('light --fg-3 and --fg-ph', () => {
    expectToken('--fg-3', LIGHT, '#6A6A6F');
    expectToken('--fg-ph', LIGHT, '#626268');
  });

  it('dark --fg-3, --fg-ph, --err and --link', () => {
    expectToken('--fg-3', DARK, '#A4A4AA');
    expectToken('--fg-ph', DARK, '#A4A4AA');
    expectToken('--err', DARK, '#FF7F75');
    expectToken('--link', DARK, '#7AACFF');
  });

  it('the theme focus ring is the translucent ring of the design in every state', () => {
    const ring = { light: 'rgba(10, 100, 214, 0.38)', dark: 'rgba(60, 140, 255, 0.5)' };
    for (const s of ALL_STATES) expectToken('--focus', s, ring[s.theme]);
  });
});

describe('response Tests tab', () => {
  // A failing count in the error tone on the selected Tests tab, drawn on the pane.
  it.each(byState(ALL_STATES))('--err on --sel-bg over --bg reaches 4.5:1 in %s', (_, s) => {
    expect(failures([['--err', '--sel-bg over --bg']], s, 4.5)).toEqual([]);
  });
});

describe('request kind badges', () => {
  // GQL / WS / SSE badges on a selected sidebar row or request tab.
  it.each(byState([LIGHT, DARK]))('--m-gql and --m-stream on --sel-bg reach 4.5:1 in %s', (_, s) => {
    expect(failures(pairs(['--m-gql', '--m-stream'], ['--sel-bg over --bg', '--sel-bg over --bg-sidebar']), s, 4.5)).toEqual([]);
  });
});

describe('protocol panes', () => {
  // The marked field of the GraphQL docs (a card in the aside) and the selected message of a session log
  // show their text, type references, arguments and direction marks in the selected text colour.
  it.each(byState(ALL_STATES))('selected text on a marked docs field and a selected log row reaches 4.5:1 in %s', (_, s) => {
    const grounds = ['--sel-bg over --card over --bg-2', '--sel-bg over --fill-1 over --bg-2', '--sel-bg over --bg'];
    expect(failures(pairs(['--sel-fg'], grounds), s, 4.5)).toEqual([]);
  });

  // Socket.IO log: the event chip and the ack label on a row (plain on the pane, every other row on
  // --bg-toolbar, the selected row in the selected text), and a listener chip off and pressed in the bar.
  it.each(byState(ALL_STATES))('the event chip, the ack label and the listener chips reach 4.5:1 in %s', (_, s) => {
    const rowGrounds = ['--bg', '--bg-toolbar'];
    expect(
      failures(
        [
          ...rowGrounds.map((g) => ['--badge-fg', `--badge-bg over ${g}`] as const),
          ['--sel-fg', '--badge-bg over --sel-bg over --bg'],
          ...rowGrounds.map((g) => ['--link', g] as const),
          ['--sel-fg', '--sel-bg over --bg'],
        ],
        s,
        4.5,
      ),
    ).toEqual([]);
    // The pressed listener's ring stands out from the bar and from its own tint.
    expect(failures([['--sel-mark', '--bg'], ['--sel-mark', '--sel-bg over --bg']], s, 3)).toEqual([]);
  });

  // The kind tag of a gRPC method (unary, server, client, bidi) in the Services aside.
  it.each(byState(ALL_STATES))('the method kind tag reaches 4.5:1 in the services aside in %s', (_, s) => {
    expect(failures([['--badge-fg', '--badge-bg over --bg-2']], s, 4.5)).toEqual([]);
  });

  // MQTT log: the topic, QoS and retained chips on a row (plain on the pane, every other row on
  // --bg-toolbar, the selected row in the selected text) and the packet id label beside them.
  it.each(byState(ALL_STATES))('the MQTT topic, QoS and retained chips and the packet id reach 4.5:1 in %s', (_, s) => {
    const rowGrounds = ['--bg', '--bg-toolbar'];
    expect(
      failures(
        [
          ...rowGrounds.map((g) => ['--badge-fg', `--badge-bg over ${g}`] as const),
          ['--sel-fg', '--badge-bg over --sel-bg over --bg'],
          ...rowGrounds.map((g) => ['--link', g] as const),
        ],
        s,
        4.5,
      ),
    ).toEqual([]);
  });

  // The SOAP version chip (SOAP 1.1 / SOAP 1.2) of a port in the Operations aside.
  it.each(byState(ALL_STATES))('the SOAP port version chip reaches 4.5:1 in the operations aside in %s', (_, s) => {
    expect(failures([['--badge-fg', '--badge-bg over --bg-2']], s, 4.5)).toEqual([]);
  });

  // The SOAP fault card over the response: its title and values in --fg, its labels in --fg-2, on --bg-3.
  it.each(byState(ALL_STATES))('the SOAP fault card text reaches 4.5:1 in %s', (_, s) => {
    expect(failures(pairs(['--fg', '--fg-2'], ['--bg-3']), s, 4.5)).toEqual([]);
  });
});

describe('spec lint marks', () => {
  // A warning or error line of the spec editor (its gutter number and glyph) on the soft tint of its
  // severity, painted on the editor pane.
  it.each(byState(ALL_STATES))('--warn on --warn-soft and --err on --err-soft over --bg reach 4.5:1 in %s', (_, s) => {
    expect(failures([['--warn', '--warn-soft over --bg'], ['--err', '--err-soft over --bg']], s, 4.5)).toEqual([]);
  });
});

describe('mock server', () => {
  // The mock bar's failed action on the window and toolbar backgrounds and an error status of Mock
  // traffic; the dim port of a Mock servers row on the sidebar; the latency and error rate fields.
  it.each(byState(ALL_STATES))('mock error, sidebar and field text reaches 4.5:1 in %s', (_, s) => {
    expect(
      failures(
        [
          ['--err', '--bg'],
          ['--err', '--bg-toolbar'],
          ['--fg-2', '--bg-2'],
          ['--fg', '--field-bg'],
        ],
        s,
        4.5,
      ),
    ).toEqual([]);
  });
});

describe('runner results', () => {
  // Pass / fail counts and reasons in the ok / err tones, plain and secondary text, on a hovered row
  // (--fill-1 over the table) and on the detail card (--fill-1 over --bg in dark, --bg-2 in light).
  const resultPairs = (): Pair[] => pairs(['--fg', '--fg-2', '--ok', '--err'], ['--fill-1 over --bg', '--fill-1 over --bg-toolbar']);

  it.each(byState(ALL_STATES))('result text reaches 4.5:1 on hovered rows and the detail card in %s', (_, s) => {
    expect(failures(resultPairs(), s, 4.5)).toEqual([]);
  });

  // The selected request row is an accent fill: its marks and text are --fg-on-accent.
  it.each(byState(ALL_STATES))('the selected row reaches 3:1 against the table and 4.5:1 for its text in %s', (_, s) => {
    expect(failures([['--accent', '--bg']], s, 3)).toEqual([]);
    expect(failures([['--fg-on-accent', '--accent']], s, 4.5)).toEqual([]);
  });
});

describe('assistant panel', () => {
  // On the panel surface (--bg-sidebar): the preview box (--fill-1) with its text, captions, detail labels
  // and the Show request JSON link; code blocks (--fill-2); the reply warning and error lines; the
  // assertions card (--card) with its plain and striped (--bg-toolbar) rows carrying the target, the
  // Pass / Fail verdicts and the muted "Not evaluated". The card's rows are read-only and do not tint under
  // the pointer: the hover tint would take --ok (light) and --err (dark) under 4.5:1.
  const panelPairs = (): Pair[] => [
    ...pairs(['--fg', '--fg-2', '--link'], ['--fill-1 over --bg-sidebar']),
    ['--fg', '--fill-2 over --bg-sidebar'],
    ...pairs(['--warn', '--err'], ['--bg-sidebar']),
    ...pairs(['--fg', '--fg-2', '--ok', '--err'], ['--card over --bg-sidebar', '--bg-toolbar']),
  ];

  it.each(byState(ALL_STATES))('panel text reaches 4.5:1 on its boxes, code blocks and the assertions card in %s', (_, s) => {
    expect(failures(panelPairs(), s, 4.5)).toEqual([]);
  });
});

describe('built-in Nord theme', () => {
  // The engine's built-in theme file; its dark colours are applied over the dark token block.
  const nordSheet = () => {
    const path = here.replace(/app\/ui\/src\/lib\/styles\/[^/]+$/, 'crates/engine/src/themes/builtin/nord.sendrook-theme.json');
    const nord = JSON.parse(fs.readFileSync(path, 'utf8')) as { dark: { colors: Record<string, string> } };
    const decls = Object.entries(nord.dark.colors).map(([key, value]) => `--${key}: ${value};`);
    const themed = `${TOKENS_CSS}\n:root[data-theme='dark'] { ${decls.join(' ')} }`;
    // The app runs the theme accent through applyAppearance at runtime: the tokens it writes inline
    // (text on the accent, tint, selected text, focus ring, …) are computed over the themed dark tokens.
    const accent = parseColor(nord.dark.colors.accent);
    if (!accent) throw new Error(`Nord accent is not a colour: ${nord.dark.colors.accent}`);
    const el = document.createElement('div');
    el.dataset.theme = 'dark';
    const vars = tokenVars(DARK, themed);
    for (const name of vars.keys()) el.style.setProperty(name, substituted(name, vars));
    const before = new Map([...vars.keys()].map((name) => [name, el.style.getPropertyValue(name)]));
    document.body.append(el);
    const rgba = { r: accent.r * 255, g: accent.g * 255, b: accent.b * 255, a: 1 };
    applyAppearance(el, { accent: rgba, focus_ring: rgba });
    el.remove();
    const written = Array.from({ length: el.style.length }, (_, i) => el.style.item(i))
      .filter((name) => el.style.getPropertyValue(name) !== before.get(name))
      .map((name) => `${name}: ${el.style.getPropertyValue(name)};`);
    return `${themed}\n:root[data-theme='dark'] { ${written.join(' ')} }`;
  };

  it('dark + Nord: every dark pair still reaches its threshold', () => {
    const sheet = nordSheet();
    expect(tokenVars(DARK, sheet).get('--bg')?.toLowerCase()).toBe('#2e3440');
    expect(failures(textPairs(DARK), DARK, 4.5, sheet)).toEqual([]);
    expect(failures(nonTextPairs(), DARK, 3, sheet)).toEqual([]);
    expect(selectionFailures(DARK, sheet)).toEqual([]);
    const grounds = SEL_GROUNDS.flatMap((g) => [g, `--sel-bg over ${g}`]);
    expect(failures(pairs(['--sel-mark'], grounds), DARK, 3, sheet)).toEqual([]);
    expect(failures(pairs(['--sel-fg'], SEL_GROUNDS), DARK, 4.5, sheet)).toEqual([]);
    expect(failures([['--accent', '--bg']], DARK, 3, sheet)).toEqual([]);
    expect(failures([['--fg-on-accent', '--accent']], DARK, 4.5, sheet)).toEqual([]);
  });
});
