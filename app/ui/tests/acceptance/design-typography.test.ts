// Chrome typography: system font stack with Vietnamese/CJK fallbacks, 13px
// chrome size on <body>, and the editor font/size/zoom settings still applied.

import { waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { baseRules, declValue, rulesFor, tokenRules } from './design-css';
import { boot, userSettings } from './harness';

function rootValue(name: string): string {
  const v = declValue(rulesFor(tokenRules(), ':root'), name);
  if (v === undefined) throw new Error(`${name} missing on :root`);
  return v.replace(/'/g, '"').replace(/\s+/g, ' ').trim();
}

function htmlVar(name: string): string {
  return document.documentElement.style.getPropertyValue(name).trim().replace(/'/g, '"');
}

describe('typography', () => {
  it('chrome font starts with the theme font, then the macOS system font, and keeps Vietnamese and CJK fallbacks', () => {
    const font = rootValue('--font');
    expect(font.startsWith('var(--theme-font, -apple-system, BlinkMacSystemFont, "SF Pro Text", system-ui')).toBe(true);
    const end = font.indexOf('sans-serif');
    expect(end).toBeGreaterThan(-1);
    for (const fallback of ['"Segoe UI"', '"Noto Sans"', '"Noto Sans CJK SC"']) {
      const at = font.indexOf(fallback);
      expect(at, fallback).toBeGreaterThan(-1);
      expect(at, fallback).toBeLessThan(end);
    }
  });

  it('chrome text is 13px and body uses the chrome font tokens', () => {
    expect(rootValue('--fs-chrome')).toBe('13px');
    const body = rulesFor(baseRules(), 'body');
    expect(declValue(body, 'font-family')).toBe('var(--font)');
    expect(declValue(body, 'font-size')).toBe('var(--fs-chrome)');
  });

  it('editor font, size and zoom settings still reach the root element', async () => {
    await boot({ settings: userSettings({ editor_font: 'JetBrains Mono', editor_font_size: 15, ui_zoom_pct: 110 }) });
    await waitFor(() => expect(htmlVar('--editor-font-size')).toBe('15px'));
    expect(htmlVar('--ui-zoom')).toBe('1.1');
    expect(htmlVar('--editor-font').startsWith('"JetBrains Mono"')).toBe(true);
    expect(htmlVar('--editor-font')).toBe('"JetBrains Mono", var(--mono)');
  });

  it('the mono token starts with the theme mono font', () => {
    expect(rootValue('--mono').startsWith('var(--theme-mono, ')).toBe(true);
  });

  it('without an editor font the editor falls back to the mono token', async () => {
    await boot({ settings: userSettings({ editor_font: null }) });
    await waitFor(() => expect(htmlVar('--editor-font')).toBe('var(--mono)'));
  });
});
