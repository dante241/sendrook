// Window material per platform: the macOS class gives the sidebar the native translucent material;
// every other platform paints it with the solid second background.

import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { parseColor } from './color';

type Fs = { readFileSync(path: string, encoding: 'utf8'): string };
// Vitest blanks CSS imports (even `?raw`), so the token sheet is read from disk.
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(
  'node:fs',
) as Fs;
const here = decodeURIComponent(new URL(import.meta.url).pathname).replace(/^\/([A-Za-z]:)/, '$1');
const tokens = fs.readFileSync(here.replace(/[^/]+$/, 'tokens.css'), 'utf8');

const root = document.documentElement;
let sheet: HTMLStyleElement;

beforeEach(() => {
  sheet = document.createElement('style');
  sheet.textContent = tokens;
  document.head.append(sheet);
});

afterEach(() => {
  sheet.remove();
  root.removeAttribute('data-theme');
  root.removeAttribute('class');
});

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
function computed(name: string) {
  const value = tokenValue(root, name);
  const color = parseColor(value);
  expect(color, `${name}: ${value}`).not.toBeNull();
  return color!;
}

describe('sidebar material', () => {
  it.each(['light', 'dark'])('on macOS the %s sidebar is translucent', (theme) => {
    root.dataset.theme = theme;
    root.classList.add('platform-macos');
    expect(computed('--bg-sidebar').a).toBeLessThan(1);
  });

  it.each([
    ['light', 'platform-windows'],
    ['dark', 'platform-windows'],
    ['light', 'platform-linux'],
    ['dark', 'platform-linux'],
    ['light', null],
    ['dark', null],
  ])('in %s outside macOS (%s) the sidebar is the solid --bg-2', (theme, platform) => {
    root.dataset.theme = theme;
    if (platform) root.classList.add(platform);
    const sidebar = computed('--bg-sidebar');
    const bg2 = computed('--bg-2');
    for (const k of ['r', 'g', 'b'] as const) expect(sidebar[k], k).toBeCloseTo(bg2[k], 2);
    expect(sidebar.a).toBe(1);
  });
});
