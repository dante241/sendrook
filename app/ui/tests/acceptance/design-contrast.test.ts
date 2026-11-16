// WCAG contrast of the token palette, computed independently from tokens.css:
// OKLCH → linear sRGB (gamut clipped), alpha composited on the pair's
// background, in light, dark and Increase Contrast.

import { describe, expect, it } from 'vitest';
import {
  METHODS,
  Palette,
  STATUSES,
  SYNTAX,
  cascade,
  contrast,
  parseColor,
  parseCss,
  resolveToken,
  tokenRules,
  type Ctx,
} from './design-css';

const TEXT_PAIRS: [string, string][] = [
  ['text', 'bg'],
  ['text', 'surface'],
  ['text', 'surface-2'],
  ['text-muted', 'bg'],
  ['text-muted', 'surface'],
  ['accent-text', 'accent'],
  ['danger', 'surface'],
  ...METHODS.map((m): [string, string] => [`method-${m}`, 'surface']),
  ...STATUSES.map((s): [string, string] => [`status-${s}`, 'surface']),
  ...SYNTAX.map((s): [string, string] => [`syntax-${s}`, 'surface']),
  ['text', 'selection'],
  ['text', 'search'],
  ['text', 'search-current'],
];

const UI_PAIRS: [string, string][] = [
  ['border-strong', 'surface'],
  ['focus-ring', 'surface'],
  ['focus-ring', 'bg'],
  ['accent', 'surface'],
];

const SIDEBAR_PAIRS: [string, string][] = [
  ['text', 'sidebar'],
  ['text-muted', 'sidebar'],
  ...METHODS.map((m): [string, string] => [`method-${m}`, 'sidebar']),
];

function failures(ctx: Ctx, pairs: [string, string][], min: number): string[] {
  const p = new Palette(tokenRules(), ctx);
  return pairs
    .map(([fg, bg]) => [fg, bg, p.ratio(`--color-${fg}`, `--color-${bg}`)] as const)
    .filter(([, , r]) => r < min)
    .map(([fg, bg, r]) => `${fg}/${bg} ${r.toFixed(2)} < ${min}`);
}

const THEMES = ['light', 'dark'] as const;
const PLATFORMS = ['linux', 'macos'] as const;

describe('contrast', () => {
  for (const theme of THEMES) {
    for (const platform of PLATFORMS) {
      it(`body text pairs reach 4.5:1 in ${theme} on ${platform}`, () => {
        expect(failures({ theme, platform }, TEXT_PAIRS, 4.5)).toEqual([]);
      });

      it(`control borders, focus ring and accent reach 3:1 in ${theme} on ${platform}`, () => {
        expect(failures({ theme, platform }, UI_PAIRS, 3)).toEqual([]);
      });

      it(`every pair holds under Increase Contrast in ${theme} on ${platform}, with an opaque sidebar`, () => {
        const ctx: Ctx = { theme, platform, contrastMore: true };
        expect(failures(ctx, TEXT_PAIRS, 4.5)).toEqual([]);
        expect(failures(ctx, UI_PAIRS, 3)).toEqual([]);
        expect(new Palette(tokenRules(), ctx).color('--color-sidebar').a).toBe(1);
      });
    }

    it(`text on a solid sidebar reaches 4.5:1 in ${theme} off macOS and under Increase Contrast`, () => {
      expect(failures({ theme, platform: 'windows' }, SIDEBAR_PAIRS, 4.5)).toEqual([]);
      expect(failures({ theme, platform: 'linux' }, SIDEBAR_PAIRS, 4.5)).toEqual([]);
      expect(failures({ theme, platform: 'macos', contrastMore: true }, SIDEBAR_PAIRS, 4.5)).toEqual([]);
    });
  }

  it('black on white is 21:1 and a colour on itself is 1:1', () => {
    expect(contrast(parseColor('oklch(0 0 0)'), parseColor('oklch(1 0 0)'))).toBeCloseTo(21, 2);
    expect(Math.abs(contrast(parseColor('black'), parseColor('white')) - 21)).toBeLessThanOrEqual(0.01);
    const x = parseColor('oklch(0.6 0.12 250)');
    expect(contrast(x, x)).toBeCloseTo(1, 6);
  });

  it('an undefined or circular colour token fails with its name', () => {
    const missing = cascade(parseCss(':root { --color-text: var(--color-ghost); }'), { theme: 'light' });
    expect(() => resolveToken(missing, '--color-text')).toThrow(/--color-ghost/);
    const loop = cascade(parseCss(':root { --color-a: var(--color-b); --color-b: var(--color-a); }'), { theme: 'light' });
    expect(() => resolveToken(loop, '--color-a')).toThrow(/--color-a/);
  });

  it('every colour token resolves in every theme, platform and contrast setting', () => {
    const unresolved: string[] = [];
    for (const theme of THEMES)
      for (const platform of PLATFORMS)
        for (const contrastMore of [false, true]) {
          const p = new Palette(tokenRules(), { theme, platform, contrastMore });
          for (const name of p.map.keys()) {
            if (!name.startsWith('--color-')) continue;
            try {
              p.color(name);
            } catch (e) {
              unresolved.push(`${theme}/${platform}/${contrastMore ? 'more' : 'normal'}: ${(e as Error).message}`);
            }
          }
        }
    expect(unresolved).toEqual([]);
  });
});
