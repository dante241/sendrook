// The system accent written inline on the root element over the token sheet, in light and dark.

import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { Appearance, Rgba as Rgba255 } from '../bindings';
import { applyAppearance } from './appearance';
import { parseColor } from './color';

type Fs = { readFileSync(path: string, encoding: 'utf8'): string };
// Vitest blanks CSS imports (even `?raw`), so the token sheet is read from disk.
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(
  'node:fs',
) as Fs;
const here = decodeURIComponent(new URL(import.meta.url).pathname).replace(/^\/([A-Za-z]:)/, '$1');
const tokens = fs.readFileSync(here.replace(/[^/]+$/, 'tokens.css'), 'utf8');

/** sRGB channels and alpha in [0, 1], as `parseColor` returns them. */
type Rgba = { r: number; g: number; b: number; a: number };

const rgba = (r: number, g: number, b: number, a = 1): Rgba255 => ({ r, g, b, a });
/** The system appearance with `accent` as both the accent and the focus colour. */
const look = (accent: Rgba255): Appearance => ({ accent, focus_ring: accent });
const unit = ({ r, g, b, a }: Rgba255): Rgba => ({ r: r / 255, g: g / 255, b: b / 255, a: a ?? 1 });

const PINK = rgba(255, 45, 85);
const YELLOW = rgba(255, 204, 0);
const BLUE = rgba(0, 64, 221);
/** macOS system blue: black has the higher contrast on it, yet macOS and the design put white text on it. */
const SYSTEM_BLUE = rgba(0, 122, 255);
const GREEN = rgba(52, 199, 89);
const ACCENTS = [PINK, YELLOW, BLUE, SYSTEM_BLUE, GREEN];

const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const luminance = (c: Rgba) => 0.2126 * toLinear(c.r) + 0.7152 * toLinear(c.g) + 0.0722 * toLinear(c.b);
function contrast(a: Rgba, b: Rgba): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const WHITE = unit(rgba(255, 255, 255));
const BLACK = unit(rgba(0, 0, 0));

/** The retired colour token prefix, built so that this file does not contain it. */
const OLD_PREFIX = ['--', 'color-'].join('');

const root = document.documentElement;
let sheet: HTMLStyleElement;

beforeEach(() => {
  sheet = document.createElement('style');
  sheet.textContent = tokens;
  document.head.append(sheet);
  root.dataset.theme = 'light';
});

afterEach(() => {
  sheet.remove();
  root.removeAttribute('style');
  root.removeAttribute('data-theme');
});

const inline = (name: string) => root.style.getPropertyValue(name).trim();
const inlineNames = () => Array.from({ length: root.style.length }, (_, i) => root.style.item(i));
/**
 * Value of custom property `name` on `el` after the cascade, with every `var(--x)` replaced by the value of `--x`.
 * The substitution is done here, so the result does not depend on whether the DOM already substitutes var().
 */
function tokenValue(el: Element, name: string, seen: string[] = []): string {
  if (seen.includes(name)) throw new Error(`${name}: alias cycle`);
  const raw = getComputedStyle(el).getPropertyValue(name).trim();
  return raw.replace(/var\(\s*(--[\w-]+)\s*\)/g, (_, ref: string) => tokenValue(el, ref, [...seen, name]));
}

/** Colour of a custom property on the root after the cascade (var() references substituted). */
function computed(name: string): Rgba {
  const value = tokenValue(root, name);
  const color = parseColor(value);
  expect(color, `${name}: ${value}`).not.toBeNull();
  return color as Rgba;
}

/** Expects two colours to be the same (channels to 8-bit precision). */
function expectSameColour(actual: Rgba | null, expected: Rgba, what: string) {
  expect(actual, what).not.toBeNull();
  for (const k of ['r', 'g', 'b', 'a'] as const) expect(actual![k], `${what} ${k}`).toBeCloseTo(expected[k], 2);
}

describe('system accent', () => {
  it('writes the system accent inline as --accent', () => {
    for (const accent of ACCENTS) {
      applyAppearance(root, look(accent));
      expectSameColour(parseColor(inline('--accent')), unit(accent), JSON.stringify(accent));
    }
  });

  it('text on the accent is white while white keeps 3:1 on it, else black', () => {
    for (const accent of ACCENTS) {
      applyAppearance(root, look(accent));
      const expected = contrast(WHITE, unit(accent)) >= 3 ? WHITE : BLACK;
      expectSameColour(parseColor(inline('--fg-on-accent')), expected, JSON.stringify(accent));
    }
  });

  it('the macOS system blue and a deep blue take white text, a yellow accent black text', () => {
    applyAppearance(root, look(SYSTEM_BLUE));
    expectSameColour(parseColor(inline('--fg-on-accent')), WHITE, 'system blue');
    applyAppearance(root, look(BLUE));
    expectSameColour(parseColor(inline('--fg-on-accent')), WHITE, 'blue');
    applyAppearance(root, look(YELLOW));
    expectSameColour(parseColor(inline('--fg-on-accent')), BLACK, 'yellow');
  });

  it('writes an accent tint that follows the system accent', () => {
    applyAppearance(root, look(PINK));
    expect(inline('--accent-tint')).not.toBe('');
    const pink = computed('--accent-tint');
    applyAppearance(root, look(GREEN));
    expect(inline('--accent-tint')).not.toBe('');
    const green = computed('--accent-tint');
    expect(green).not.toEqual(pink);
  });

  it('writes exactly the accent, focus, on-accent, tint, selected-text and selected-method variables, never a retired colour token', () => {
    applyAppearance(root, look(PINK));
    expect(inlineNames().sort()).toEqual(['--accent', '--accent-tint', '--fg-on-accent', '--focus', '--sel-fg', '--sel-meth-mix']);
    expect(inlineNames().filter((name) => name.startsWith(OLD_PREFIX))).toEqual([]);
  });
});

describe('selected text', () => {
  /** `top` painted over the opaque `under`. */
  const over = (top: Rgba, under: Rgba): Rgba => {
    const mix = (t: number, u: number) => t * top.a + u * (1 - top.a);
    return { r: mix(top.r, under.r), g: mix(top.g, under.g), b: mix(top.b, under.b), a: 1 };
  };

  it.each(['light', 'dark'])('--sel-fg reaches 4.5:1 on the tint over every pane, toolbar and track ground for each system accent (%s)', (theme) => {
    root.dataset.theme = theme;
    for (const accent of ACCENTS) {
      applyAppearance(root, look(accent));
      const fg = computed('--sel-fg');
      const tint = computed('--sel-bg');
      const fill = computed('--fill-2');
      for (const name of ['--bg', '--bg-2', '--bg-3', '--bg-toolbar']) {
        const ground = computed(name);
        for (const [what, back] of [[name, ground], [`--fill-2 over ${name}`, over(fill, ground)]] as const) {
          expect(contrast(fg, over(tint, back)), `${JSON.stringify(accent)} on --sel-bg over ${what}`).toBeGreaterThanOrEqual(4.5);
        }
      }
      // Still the accent's hue, not the normal text colour.
      expect(contrast(fg, computed('--fg')), JSON.stringify(accent)).toBeGreaterThan(1.1);
    }
  });

  it('without a system accent the theme --sel-fg comes back', () => {
    applyAppearance(root, look(YELLOW));
    applyAppearance(root, null);
    expect(inline('--sel-fg')).toBe('');
  });

  /** Every method colour on a selected row or tab: its token mixed toward --sel-meth-toward at --sel-meth-mix. */
  const METHODS = ['--m-get', '--m-post', '--m-put', '--m-patch', '--m-del', '--m-gql', '--m-stream', '--m-other', '--m-head', '--m-options'];
  function selectedMethod(name: string): Rgba {
    const color = computed(name);
    const toward = computed('--sel-meth-toward');
    const k = parseFloat(tokenValue(root, '--sel-meth-mix')) / 100;
    return { r: color.r * k + toward.r * (1 - k), g: color.g * k + toward.g * (1 - k), b: color.b * k + toward.b * (1 - k), a: 1 };
  }

  it.each(['light', 'dark'])('a method keeps its colour on the selected tint and reaches 4.5:1 there, with the theme accent and each system accent (%s)', (theme) => {
    root.dataset.theme = theme;
    for (const accent of [null, ...ACCENTS]) {
      applyAppearance(root, accent && look(accent));
      const tint = computed('--sel-bg');
      const fill = computed('--fill-2');
      for (const m of METHODS) {
        const fg = selectedMethod(m);
        for (const name of ['--bg', '--bg-2', '--bg-3', '--bg-toolbar']) {
          const ground = computed(name);
          for (const back of [ground, over(fill, ground)]) {
            expect(contrast(fg, over(tint, back)), `${m} ${JSON.stringify(accent)} on --sel-bg over ${name}`).toBeGreaterThanOrEqual(4.5);
          }
        }
      }
      // Still the method's own colour: at least a fifth of it stays in the mix, even on the brightest system accent (not plain black or white).
      expect(parseFloat(tokenValue(root, '--sel-meth-mix')), JSON.stringify(accent)).toBeGreaterThanOrEqual(20);
    }
  });
});

describe('focus ring', () => {
  it('takes the accent at the mockup ring opacity (.38 light, .5 dark) when it reaches 3:1 on --bg', () => {
    for (const [theme, alpha] of [['light', 0.38], ['dark', 0.5]] as const) {
      root.dataset.theme = theme;
      for (const accent of ACCENTS) {
        if (contrast(unit(accent), computed('--bg')) < 3) continue;
        applyAppearance(root, look(accent));
        expectSameColour(parseColor(inline('--focus')), { ...unit(accent), a: alpha }, `${theme} ${JSON.stringify(accent)}`);
      }
    }
  });

  it('an accent under 3:1 on the light --bg writes no --focus and the theme ring stays', () => {
    const theme = computed('--focus');
    expect(contrast(unit(YELLOW), computed('--bg'))).toBeLessThan(3);
    applyAppearance(root, look(YELLOW));
    expect(inline('--focus')).toBe('');
    expectSameColour(computed('--focus'), theme, '--focus');
  });

  it('the same accent on the dark --bg reaches 3:1 and becomes the focus ring', () => {
    root.dataset.theme = 'dark';
    expect(contrast(unit(YELLOW), computed('--bg'))).toBeGreaterThanOrEqual(3);
    applyAppearance(root, look(YELLOW));
    expectSameColour(parseColor(inline('--focus')), { ...unit(YELLOW), a: 0.5 }, 'dark yellow');
  });

  it('applying again after a theme switch moves the ring between the accent and the theme value', () => {
    root.dataset.theme = 'dark';
    applyAppearance(root, look(YELLOW));
    expect(inline('--focus')).not.toBe('');
    root.dataset.theme = 'light';
    applyAppearance(root, look(YELLOW));
    expect(inline('--focus')).toBe('');
  });
});

describe('link colour', () => {
  it('keeps the theme link colour whatever the system accent', () => {
    for (const theme of ['light', 'dark']) {
      root.dataset.theme = theme;
      const before = computed('--link');
      applyAppearance(root, look(YELLOW));
      expectSameColour(computed('--link'), before, `${theme} --link`);
      root.removeAttribute('style');
    }
  });
});
