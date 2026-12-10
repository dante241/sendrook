// System appearance on the root element: platform class, accent and focus ring
// from `app_info.appearance` as inline tokens, white or black text on the accent, live
// updates from `appearance://changed`, and the focus-visible ring token.

import { waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { Palette, baseRules, contrast, parseColor, parseCss, selectors, sourcesMatching, source, tokenRules } from './design-css';
import { appInfo, boot, emitEvent, userSettings, type Json } from './harness';

const html = () => document.documentElement;
const inline = (name: string) => html().style.getPropertyValue(name).trim();

function rgba(r: number, g: number, b: number, a = 1) {
  return { r, g, b, a };
}

function macInfo(accent = rgba(255, 45, 85), focus = rgba(10, 132, 255)): Json {
  return appInfo({ platform: 'macos', appearance: { accent, focus_ring: focus } });
}

/** White while white keeps 3:1 on `accent` (as macOS and the design draw it), else black. */
function readableOn(accent: { r: number; g: number; b: number }) {
  const bg = parseColor(`rgb(${accent.r} ${accent.g} ${accent.b} / 1)`);
  const white = parseColor('white');
  return contrast(white, bg) >= 3 ? white : parseColor('black');
}

describe('system appearance', () => {
  it('marks the root with platform-macos on macOS', async () => {
    await boot({ info: macInfo() });
    await waitFor(() => expect(html().classList.contains('platform-macos')).toBe(true));
  });

  it('writes the system accent inline, and as the focus ring (at the theme ring opacity) when it reaches 3:1 on the background', async () => {
    await boot({ info: macInfo() });
    await waitFor(() => expect(inline('--accent')).toBe('rgb(255 45 85 / 1)'));
    expect(inline('--focus')).toBe('rgba(255, 45, 85, 0.38)');
  });

  it('puts white text on the accent while white keeps 3:1 on it (system blue included), black on a light accent', async () => {
    await boot({ info: macInfo(rgba(255, 204, 0)) });
    await waitFor(() => expect(inline('--fg-on-accent')).not.toBe(''));
    expect(parseColor(inline('--fg-on-accent'))).toEqual(parseColor('black'));
    expect(readableOn(rgba(255, 204, 0))).toEqual(parseColor('black'));

    await boot({ info: macInfo(rgba(0, 64, 221)) });
    await waitFor(() => expect(parseColor(inline('--fg-on-accent'))).toEqual(readableOn(rgba(0, 64, 221))));
    expect(parseColor(inline('--fg-on-accent'))).toEqual(parseColor('white'));

    await boot({ info: macInfo(rgba(0, 122, 255)) });
    await waitFor(() => expect(parseColor(inline('--fg-on-accent'))).toEqual(readableOn(rgba(0, 122, 255))));
    expect(parseColor(inline('--fg-on-accent'))).toEqual(parseColor('white'));
  });

  it('follows an accent change event without reloading', async () => {
    await boot({ info: macInfo() });
    await waitFor(() => expect(inline('--accent')).toBe('rgb(255 45 85 / 1)'));
    const marker = document.createElement('i');
    marker.dataset.marker = 'still-here';
    document.body.append(marker);
    await emitEvent('appearance://changed', { accent: rgba(52, 199, 89), focus_ring: rgba(0, 64, 221, 0.8) });
    await waitFor(() => expect(inline('--accent')).toBe('rgb(52 199 89 / 1)'));
    // The green accent is under 3:1 on the light background: the theme focus ring stays.
    expect(inline('--focus')).toBe('');
    expect(document.querySelector('[data-marker="still-here"]')).not.toBeNull();
    marker.remove();
  });

  it('a yellow system accent falls back to the theme focus ring on light and keeps the system ring on dark', async () => {
    const yellow = rgba(255, 204, 0);
    await boot({ settings: userSettings({ theme: 'Light' }), info: macInfo(yellow, yellow) });
    await waitFor(() => expect(inline('--accent')).toBe('rgb(255 204 0 / 1)'));
    expect(html().dataset.theme).toBe('light');
    expect(inline('--focus')).toBe('');

    await boot({ settings: userSettings({ theme: 'Dark' }), info: macInfo(yellow, yellow) });
    await waitFor(() => expect(html().dataset.theme).toBe('dark'));
    await waitFor(() => expect(inline('--focus')).toBe('rgba(255, 204, 0, 0.5)'));

    // The theme ring it falls back to is the design's translucent accent ring (D53).
    const ring = { light: [10, 100, 214, 0.38], dark: [60, 140, 255, 0.5] } as const;
    for (const theme of ['light', 'dark'] as const) {
      const c = new Palette(tokenRules(), { theme, platform: 'macos' }).color('--focus');
      const [r, g, b, a] = ring[theme];
      expect([c.r, c.g, c.b].map((x) => Math.round(x * 255)), theme).toEqual([r, g, b]);
      expect(c.a, theme).toBeCloseTo(a, 2);
    }
  });

  it('accent-coloured text uses the theme link colour, never the runtime system accent', () => {
    const accentText: string[] = [];
    for (const [file, text] of sourcesMatching(/\.svelte$/)) {
      for (const m of text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) {
        for (const rule of parseCss(m[1])) {
          const usesAccent = rule.decls.some((d) => d.prop === 'color' && d.value.includes('var(--accent)'));
          if (usesAccent) accentText.push(`${file}: ${rule.selector}`);
        }
      }
    }
    expect(accentText).toEqual([]);

    for (const theme of ['light', 'dark'] as const) {
      for (const contrastMore of [false, true]) {
        const p = new Palette(tokenRules(), { theme, platform: 'macos', contrastMore });
        const label = `${theme}${contrastMore ? ' increased contrast' : ''}`;
        expect(contrast(p.color('--link'), p.color('--bg-2')), label).toBeGreaterThanOrEqual(4.5);
        expect(contrast(p.color('--link'), p.color('--bg-3')), label).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it('on Windows without appearance uses the token defaults', async () => {
    await boot({ info: appInfo({ platform: 'windows', appearance: null }) });
    await waitFor(() => expect(html().classList.contains('platform-windows')).toBe(true));
    expect(html().classList.contains('platform-macos')).toBe(false);
    expect(inline('--accent')).toBe('');
    expect(inline('--focus')).toBe('');
  });

  it('an app_info without platform never turns on the macOS look', async () => {
    const info = appInfo();
    delete info.platform;
    delete info.appearance;
    await boot({ info });
    await waitFor(() => expect(document.querySelector('[data-testid="window"]')).not.toBeNull());
    expect(html().classList.contains('platform-macos')).toBe(false);
  });

  it('focus-visible draws the focus ring token and no component removes the outline without a ring', () => {
    const focus = baseRules().filter((r) => selectors(r).some((s) => s.includes(':focus-visible')));
    expect(focus.length).toBeGreaterThan(0);
    // M4R (D11): the ring is a 3px shadow in the focus colour instead of the outline.
    const ring = focus.flatMap((r) => r.decls).filter((d) => d.prop.startsWith('outline') || d.prop === 'box-shadow');
    expect(ring.some((d) => d.value.includes('var(--focus)'))).toBe(true);

    const bare: string[] = [];
    for (const [file, text] of sourcesMatching(/\.svelte$/)) {
      for (const m of text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) {
        for (const rule of parseCss(m[1])) {
          if (!/:focus/.test(rule.selector)) continue;
          const removes = rule.decls.some((d) => d.prop === 'outline' && /^(none|0)$/.test(d.value));
          const ring = rule.decls.some((d) => d.value.includes('var(--focus)'));
          if (removes && !ring) bare.push(`${file}: ${rule.selector}`);
        }
      }
    }
    expect(bare).toEqual([]);

    const cm = source('lib/cm/index.ts');
    expect(cm).toMatch(/cm-focused['"]\s*:\s*\{[^}]*--focus/);
  });
});
