// Motion: every duration token is at most 200ms, and Reduce Motion zeroes the
// tokens and every animation/transition on the page.

import { describe, expect, it } from 'vitest';
import { Palette, baseRules, cascade, ms, parseCss, rulesFor, tokenRules, declValue, type Rule } from './design-css';

const LIMIT_MS = 200;

/** Whether a token value is a CSS time (a duration token). */
const isTime = (value: string) => /^\d*\.?\d+m?s$/.test(value.trim());

/** Duration tokens above the limit in any non-reduced context. */
function slowDurations(rules: Rule[]): string[] {
  const slow: string[] = [];
  for (const theme of ['light', 'dark'] as const)
    for (const contrastMore of [false, true]) {
      const map = cascade(rules, { theme, contrastMore });
      for (const [name, raw] of map) {
        if (!isTime(raw)) continue;
        const value = new Palette(rules, { theme, contrastMore }).value(name);
        if (ms(value) > LIMIT_MS) slow.push(`${name}: ${value}`);
      }
    }
  return [...new Set(slow)];
}

describe('motion', () => {
  it('duration tokens stay at or under 200ms, fast 150ms and normal 200ms', () => {
    const rules = tokenRules();
    expect(slowDurations(rules)).toEqual([]);
    const p = new Palette(rules, { theme: 'light' });
    expect(ms(p.value('--fast'))).toBe(150);
    expect(ms(p.value('--normal'))).toBe(200);
  });

  it('Reduce Motion sets every duration token to 0ms', () => {
    for (const theme of ['light', 'dark'] as const) {
      const p = new Palette(tokenRules(), { theme, reducedMotion: true });
      const names = [...new Palette(tokenRules(), { theme }).map].filter(([, v]) => isTime(v)).map(([n]) => n);
      expect(names.length).toBeGreaterThan(1);
      for (const name of names) expect(ms(p.value(name)), name).toBe(0);
    }
  });

  it('Reduce Motion stops every animation, transition and smooth scroll', () => {
    const reduced = rulesFor(baseRules(), '*', /prefers-reduced-motion:\s*reduce/);
    const all = reduced.filter((r) => ['*', '*::before', '*::after'].every((s) => r.selector.replace(/\s+/g, '').split(',').includes(s)));
    expect(all.length).toBeGreaterThan(0);
    expect(ms(declValue(all, 'animation-duration') ?? 'x')).toBe(0);
    expect(ms(declValue(all, 'transition-duration') ?? 'x')).toBe(0);
    expect(declValue(all, 'scroll-behavior')).toBe('auto');
  });

  it('a duration token over 200ms is caught', () => {
    const rules = parseCss(':root { --fast: 150ms; --normal: 200ms; --slow: 250ms; }');
    expect(slowDurations(rules)).toEqual(['--slow: 250ms']);
  });
});
