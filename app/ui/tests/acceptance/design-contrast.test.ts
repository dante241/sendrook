// WCAG contrast of the token palette, computed independently from tokens.css:
// hex, rgba(), color-mix() and OKLCH → sRGB, alpha composited on the pair's
// background, in light, dark and Increase Contrast.

import { describe, expect, it } from 'vitest';
import {
  METHODS,
  Palette,
  STATUSES,
  SYNTAX,
  cascade,
  contrast,
  over,
  parseColor,
  parseCss,
  resolveToken,
  tokenRules,
  type Ctx,
} from './design-css';

const TEXT_PAIRS: [string, string][] = [
  ['--fg', '--bg'],
  ['--fg', '--bg-2'],
  ['--fg', '--bg-3'],
  ['--fg-2', '--bg'],
  ['--fg-2', '--bg-2'],
  ['--fg-on-accent', '--accent'],
  ['--err', '--bg-2'],
  ['--link', '--bg'],
  ...METHODS.map((m): [string, string] => [`--m-${m}`, '--bg-2']),
  ...STATUSES.map((s): [string, string] => [s, '--bg-2']),
  ...SYNTAX.map((s): [string, string] => [`--c-${s}`, '--bg']),
  ['--fg', '--accent-tint'],
  ['--fg', '--find'],
  ['--fg', '--find-current'],
];

// The focus ring is the design's translucent accent ring (D53), not part of the 3:1 matrix.
const UI_PAIRS: [string, string][] = [
  ['--field-border', '--bg-2'],
  ['--check-border', '--bg-2'],
  ['--field-border', '--bg'],
  ['--accent', '--bg-2'],
];

const SIDEBAR_PAIRS: [string, string][] = [
  ['--fg', '--bg-sidebar'],
  ['--fg-2', '--bg-sidebar'],
  ...METHODS.map((m): [string, string] => [`--m-${m}`, '--bg-sidebar']),
];

function failures(ctx: Ctx, pairs: [string, string][], min: number): string[] {
  const p = new Palette(tokenRules(), ctx);
  return pairs
    .map(([fg, bg]) => [fg, bg, p.ratio(fg, bg)] as const)
    .filter(([, , r]) => r < min)
    .map(([fg, bg, r]) => `${fg}/${bg} ${r.toFixed(2)} < ${min}`);
}

/** Tokens that hold colours (not sizes, fonts, shadows, durations or layers). */
const isColourToken = (name: string) =>
  /^--(bg|fg|sep|fill|accent|focus|link|ok|warn|err|m|st|c|var|badge|find|diff|env|glass|card|tile|toast|dim|knob)(-|$)/.test(name) ||
  /^--(ctl|field|check)-(bg|border)$/.test(name);

const THEMES = ['light', 'dark'] as const;
const PLATFORMS = ['linux', 'macos'] as const;

describe('contrast', () => {
  for (const theme of THEMES) {
    for (const platform of PLATFORMS) {
      it(`body text pairs reach 4.5:1 in ${theme} on ${platform}`, () => {
        expect(failures({ theme, platform }, TEXT_PAIRS, 4.5)).toEqual([]);
      });

      it(`control borders and accent reach 3:1 in ${theme} on ${platform}`, () => {
        expect(failures({ theme, platform }, UI_PAIRS, 3)).toEqual([]);
      });

      it(`every pair holds under Increase Contrast in ${theme} on ${platform}, with an opaque sidebar`, () => {
        const ctx: Ctx = { theme, platform, contrastMore: true };
        expect(failures(ctx, TEXT_PAIRS, 4.5)).toEqual([]);
        expect(failures(ctx, UI_PAIRS, 3)).toEqual([]);
        expect(new Palette(tokenRules(), ctx).color('--bg-sidebar').a).toBe(1);
      });
    }

    it(`text on a solid sidebar reaches 4.5:1 in ${theme} off macOS and under Increase Contrast`, () => {
      expect(failures({ theme, platform: 'windows' }, SIDEBAR_PAIRS, 4.5)).toEqual([]);
      expect(failures({ theme, platform: 'linux' }, SIDEBAR_PAIRS, 4.5)).toEqual([]);
      expect(failures({ theme, platform: 'macos', contrastMore: true }, SIDEBAR_PAIRS, 4.5)).toEqual([]);
    });
  }

  // The spec editor's warning and error lines: the severity colour on its soft tint, painted on --bg.
  it.each(THEMES)('--warn on --warn-soft and --err on --err-soft over --bg reach 4.5:1 in %s', (theme) => {
    const p = new Palette(tokenRules(), { theme });
    const pairs: [string, string][] = [
      ['--warn', '--warn-soft'],
      ['--err', '--err-soft'],
    ];
    const low = pairs
      .map(([fg, tint]) => [fg, tint, contrast(p.color(fg), over(p.color(tint), p.color('--bg')))] as const)
      .filter(([, , r]) => r < 4.5)
      .map(([fg, tint, r]) => `${fg} on ${tint} over --bg ${r.toFixed(2)} < 4.5`);
    expect(low).toEqual([]);
  });

  it('black on white is 21:1 and a colour on itself is 1:1', () => {
    expect(contrast(parseColor('oklch(0 0 0)'), parseColor('oklch(1 0 0)'))).toBeCloseTo(21, 2);
    expect(Math.abs(contrast(parseColor('black'), parseColor('white')) - 21)).toBeLessThanOrEqual(0.01);
    const x = parseColor('oklch(0.6 0.12 250)');
    expect(contrast(x, x)).toBeCloseTo(1, 6);
  });

  it('an undefined or circular colour token fails with its name', () => {
    const missing = cascade(parseCss(':root { --fg: var(--ghost); }'), { theme: 'light' });
    expect(() => resolveToken(missing, '--fg')).toThrow(/--ghost/);
    const loop = cascade(parseCss(':root { --a: var(--b); --b: var(--a); }'), { theme: 'light' });
    expect(() => resolveToken(loop, '--a')).toThrow(/--a/);
  });

  it('every colour token resolves in every theme, platform and contrast setting', () => {
    const unresolved: string[] = [];
    for (const theme of THEMES)
      for (const platform of PLATFORMS)
        for (const contrastMore of [false, true]) {
          const p = new Palette(tokenRules(), { theme, platform, contrastMore });
          for (const name of p.map.keys()) {
            if (!isColourToken(name)) continue;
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
