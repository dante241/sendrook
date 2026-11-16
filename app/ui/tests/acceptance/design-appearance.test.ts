// System appearance on the root element: platform class, accent and focus ring
// from `app_info.appearance` as inline tokens, readable text on the accent, live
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

/** The on-accent token with the higher contrast against `accent` (light palette). */
function readableOn(accent: { r: number; g: number; b: number }): string {
  const p = new Palette(tokenRules(), { theme: 'light', platform: 'macos' });
  const bg = parseColor(`rgb(${accent.r} ${accent.g} ${accent.b} / 1)`);
  const light = contrast(p.color('--color-on-accent-light'), bg);
  const dark = contrast(p.color('--color-on-accent-dark'), bg);
  return light >= dark ? 'var(--color-on-accent-light)' : 'var(--color-on-accent-dark)';
}

describe('system appearance', () => {
  it('marks the root with platform-macos on macOS', async () => {
    await boot({ info: macInfo() });
    await waitFor(() => expect(html().classList.contains('platform-macos')).toBe(true));
  });

  it('writes the system accent and focus ring as inline root tokens', async () => {
    await boot({ info: macInfo() });
    await waitFor(() => expect(inline('--color-accent')).toBe('rgb(255 45 85 / 1)'));
    expect(inline('--color-focus-ring')).toBe('rgb(10 132 255 / 1)');
  });

  it('picks the on-accent colour with the higher contrast', async () => {
    await boot({ info: macInfo(rgba(255, 204, 0)) });
    await waitFor(() => expect(inline('--color-accent-text')).toBe('var(--color-on-accent-dark)'));
    expect(readableOn(rgba(255, 204, 0))).toBe('var(--color-on-accent-dark)');

    await boot({ info: macInfo(rgba(255, 45, 85)) });
    await waitFor(() => expect(inline('--color-accent-text')).toBe(readableOn(rgba(255, 45, 85))));
  });

  it('follows an accent change event without reloading', async () => {
    await boot({ info: macInfo() });
    await waitFor(() => expect(inline('--color-accent')).toBe('rgb(255 45 85 / 1)'));
    const marker = document.createElement('i');
    marker.dataset.marker = 'still-here';
    document.body.append(marker);
    await emitEvent('appearance://changed', { accent: rgba(52, 199, 89), focus_ring: rgba(0, 64, 221, 0.8) });
    await waitFor(() => expect(inline('--color-accent')).toBe('rgb(52 199 89 / 1)'));
    expect(inline('--color-focus-ring')).toBe('rgb(0 64 221 / 0.8)');
    expect(document.querySelector('[data-marker="still-here"]')).not.toBeNull();
    marker.remove();
  });

  it('a yellow system accent falls back to the theme focus ring on light and keeps the system ring on dark', async () => {
    const yellow = rgba(255, 204, 0);
    await boot({ settings: userSettings({ theme: 'Light' }), info: macInfo(yellow, yellow) });
    await waitFor(() => expect(inline('--color-accent')).toBe('rgb(255 204 0 / 1)'));
    expect(html().dataset.theme).toBe('light');
    expect(inline('--color-focus-ring')).toBe('');

    await boot({ settings: userSettings({ theme: 'Dark' }), info: macInfo(yellow, yellow) });
    await waitFor(() => expect(html().dataset.theme).toBe('dark'));
    await waitFor(() => expect(inline('--color-focus-ring')).toBe('rgb(255 204 0 / 1)'));

    for (const theme of ['light', 'dark'] as const) {
      const p = new Palette(tokenRules(), { theme, platform: 'macos' });
      expect(contrast(p.color('--color-focus-ring'), p.color('--color-surface')), theme).toBeGreaterThanOrEqual(3);
    }
  });

  it('accent-coloured text uses the theme link colour, never the runtime system accent', () => {
    const accentText: string[] = [];
    for (const [file, text] of sourcesMatching(/\.svelte$/)) {
      for (const m of text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) {
        for (const rule of parseCss(m[1])) {
          const usesAccent = rule.decls.some((d) => d.prop === 'color' && d.value.includes('var(--color-accent)'));
          if (usesAccent) accentText.push(`${file}: ${rule.selector}`);
        }
      }
    }
    expect(accentText).toEqual([]);

    for (const theme of ['light', 'dark'] as const) {
      for (const contrastMore of [false, true]) {
        const p = new Palette(tokenRules(), { theme, platform: 'macos', contrastMore });
        const label = `${theme}${contrastMore ? ' increased contrast' : ''}`;
        expect(contrast(p.color('--color-link'), p.color('--color-surface')), label).toBeGreaterThanOrEqual(4.5);
        expect(contrast(p.color('--color-link'), p.color('--color-surface-2')), label).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it('on Windows without appearance uses the token defaults', async () => {
    await boot({ info: appInfo({ platform: 'windows', appearance: null }) });
    await waitFor(() => expect(html().classList.contains('platform-windows')).toBe(true));
    expect(html().classList.contains('platform-macos')).toBe(false);
    expect(inline('--color-accent')).toBe('');
    expect(inline('--color-focus-ring')).toBe('');
  });

  it('an app_info without platform never turns on the macOS look', async () => {
    const info = appInfo();
    delete info.platform;
    delete info.appearance;
    await boot({ info });
    await waitFor(() => expect(document.querySelector('[data-testid="app-chrome"]')).not.toBeNull());
    expect(html().classList.contains('platform-macos')).toBe(false);
  });

  it('focus-visible draws the focus ring token and no component removes the outline without a ring', () => {
    const focus = baseRules().filter((r) => selectors(r).some((s) => s.includes(':focus-visible')));
    expect(focus.length).toBeGreaterThan(0);
    const outline = focus.flatMap((r) => r.decls).filter((d) => d.prop.startsWith('outline'));
    expect(outline.some((d) => d.value.includes('var(--color-focus-ring)'))).toBe(true);

    const bare: string[] = [];
    for (const [file, text] of sourcesMatching(/\.svelte$/)) {
      for (const m of text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) {
        for (const rule of parseCss(m[1])) {
          if (!/:focus/.test(rule.selector)) continue;
          const removes = rule.decls.some((d) => d.prop === 'outline' && /^(none|0)$/.test(d.value));
          const ring = rule.decls.some((d) => d.value.includes('var(--color-focus-ring)'));
          if (removes && !ring) bare.push(`${file}: ${rule.selector}`);
        }
      }
    }
    expect(bare).toEqual([]);

    const cm = source('lib/cm/index.ts');
    expect(cm).toMatch(/cm-focused['"]\s*:\s*\{[^}]*--color-focus-ring/);
  });
});
