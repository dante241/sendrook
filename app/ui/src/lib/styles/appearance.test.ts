import { mockWindows } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../test/ipc-mock';
import type { Appearance, Platform, Rgba } from '../bindings';
import type { CommandName } from '../ipc';

interface AppearanceModule {
  applyPlatform(root: HTMLElement, platform: Platform | undefined): void;
  applyAppearance(root: HTMLElement, appearance: Appearance | null): void;
  revealWindow(): Promise<void>;
}

// Loaded through a glob so an absent module fails each test on its contract, not the whole file.
const loaded = Object.values(import.meta.glob<AppearanceModule>('./appearance.ts', { eager: true }))[0];

function api(): AppearanceModule {
  expect(loaded?.applyPlatform, 'styles/appearance exports applyPlatform').toBeTypeOf('function');
  expect(loaded?.applyAppearance, 'styles/appearance exports applyAppearance').toBeTypeOf('function');
  expect(loaded?.revealWindow, 'styles/appearance exports revealWindow').toBeTypeOf('function');
  return loaded!;
}

const applyPlatform: AppearanceModule['applyPlatform'] = (root, platform) => api().applyPlatform(root, platform);
const applyAppearance: AppearanceModule['applyAppearance'] = (root, appearance) => api().applyAppearance(root, appearance);
const revealWindow: AppearanceModule['revealWindow'] = () => api().revealWindow();

type Fs = { readFileSync(path: string, encoding: 'utf8'): string };
// Vitest blanks CSS imports (even `?raw`), so the token sheet is read from disk.
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(
  'node:fs',
) as Fs;
const here = decodeURIComponent(new URL(import.meta.url).pathname);
const tokens = fs.readFileSync(here.replace(/[^/]+$/, 'tokens.css'), 'utf8');

const SHOW = 'plugin:window|show' as CommandName;

const rgba = (r: number, g: number, b: number, a = 1): Rgba => ({ r, g, b, a });
const look = (accent: Rgba, focus_ring: Rgba = rgba(10, 132, 255)): Appearance => ({ accent, focus_ring });

function freshRoot(): HTMLElement {
  return document.createElement('div');
}

const inline = (root: HTMLElement, name: string) => root.style.getPropertyValue(name).trim();

// ---------------------------------------------------------------- contrast (WCAG 2), as the token contrast tests

/** First `name: oklch(l c h)` declared in tokens.css (the light palette on :root). */
function tokenLuminance(name: string): number {
  const m = new RegExp(`${name}:\\s*(oklch\\([^)]*\\))`).exec(tokens);
  if (!m) throw new Error(`token ${name} is not an oklch colour in tokens.css`);
  return oklchLuminance(m[1]);
}

/** Relative luminance of an `oklch(l c h)` value. */
function oklchLuminance(value: string): number {
  const m = /oklch\(([\d.]+)\s+([\d.]+)\s+([\d.]+)\)/.exec(value);
  if (!m) throw new Error(`${value} is not an oklch colour`);
  const [l, c, hue] = m.slice(1).map(Number);
  const h = (hue * Math.PI) / 180;
  const A = c * Math.cos(h);
  const B = c * Math.sin(h);
  const L = (l + 0.3963377774 * A + 0.2158037573 * B) ** 3;
  const M = (l - 0.1055613458 * A - 0.0638541728 * B) ** 3;
  const S = (l - 0.0894841775 * A - 1.291485548 * B) ** 3;
  const clip = (x: number) => Math.min(1, Math.max(0, x));
  const r = clip(4.0767416621 * L - 3.3077115913 * M + 0.2309699292 * S);
  const g = clip(-1.2684380046 * L + 2.6097574011 * M - 0.3413193965 * S);
  const b = clip(-0.0041960863 * L - 0.7034186147 * M + 1.707614701 * S);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function srgbLuminance({ r, g, b }: Rgba): number {
  const lin = (v: number) => {
    const x = v / 255;
    return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

function contrast(a: number, b: number): number {
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

/** The on-accent token with the higher contrast against `accent`. */
function readableOn(accent: Rgba): string {
  const bg = srgbLuminance(accent);
  const light = contrast(tokenLuminance('--color-on-accent-light'), bg);
  const dark = contrast(tokenLuminance('--color-on-accent-dark'), bg);
  return light >= dark ? 'var(--color-on-accent-light)' : 'var(--color-on-accent-dark)';
}

// ---------------------------------------------------------------- platform

describe('platform class', () => {
  it('macOS marks the root with platform-macos', () => {
    const root = freshRoot();
    applyPlatform(root, 'macos');
    expect(root.classList.contains('platform-macos')).toBe(true);
  });

  it('Windows and Linux get their own class and never the macOS one', () => {
    for (const os of ['windows', 'linux'] as const) {
      const root = freshRoot();
      applyPlatform(root, os);
      expect(root.classList.contains(`platform-${os}`)).toBe(true);
      expect(root.classList.contains('platform-macos')).toBe(false);
    }
  });

  it('an unknown platform never turns on the macOS look', () => {
    const root = freshRoot();
    applyPlatform(root, undefined);
    expect(root.classList.contains('platform-macos')).toBe(false);
  });
});

// ---------------------------------------------------------------- accent

describe('system accent', () => {
  it('writes the accent and focus ring as inline rgb tokens', () => {
    const root = freshRoot();
    applyAppearance(root, look(rgba(255, 45, 85), rgba(10, 132, 255)));
    expect(inline(root, '--color-accent')).toBe('rgb(255 45 85 / 1)');
    expect(inline(root, '--color-focus-ring')).toBe('rgb(10 132 255 / 1)');
  });

  it('keeps the alpha of a translucent focus ring', () => {
    const root = freshRoot();
    applyAppearance(root, look(rgba(52, 199, 89), rgba(0, 64, 221, 0.8)));
    expect(inline(root, '--color-accent')).toBe('rgb(52 199 89 / 1)');
    expect(inline(root, '--color-focus-ring')).toBe('rgb(0 64 221 / 0.8)');
  });

  it('a yellow accent takes the dark on-accent text', () => {
    const root = freshRoot();
    applyAppearance(root, look(rgba(255, 204, 0)));
    expect(inline(root, '--color-accent-text')).toBe('var(--color-on-accent-dark)');
  });

  it('text on the accent is the on-accent token with the higher contrast', () => {
    for (const accent of [rgba(255, 45, 85), rgba(255, 204, 0), rgba(0, 64, 221), rgba(52, 199, 89)]) {
      const root = freshRoot();
      applyAppearance(root, look(accent));
      expect(inline(root, '--color-accent-text'), JSON.stringify(accent)).toBe(readableOn(accent));
    }
  });

  it('no appearance leaves no inline accent or focus ring', () => {
    const root = freshRoot();
    applyAppearance(root, null);
    expect(inline(root, '--color-accent')).toBe('');
    expect(inline(root, '--color-focus-ring')).toBe('');
  });

  it('clearing the appearance removes the inline accent, focus ring and accent text', () => {
    const root = freshRoot();
    applyAppearance(root, look(rgba(255, 45, 85)));
    applyAppearance(root, null);
    expect(inline(root, '--color-accent')).toBe('');
    expect(inline(root, '--color-focus-ring')).toBe('');
    expect(inline(root, '--color-accent-text')).toBe('');
  });
});

// ---------------------------------------------------------------- contrast of the runtime accent

describe('system accent contrast', () => {
  const YELLOW = rgba(255, 204, 0);
  const root = document.documentElement;
  let sheet: HTMLStyleElement;

  beforeEach(() => {
    sheet = document.createElement('style');
    sheet.textContent = tokens;
    document.head.append(sheet);
  });

  afterEach(() => {
    sheet.remove();
    root.removeAttribute('style');
    root.removeAttribute('data-theme');
  });

  const computed = (name: string) => getComputedStyle(root).getPropertyValue(name).trim();
  const surface = () => oklchLuminance(computed('--color-surface'));
  /** Luminance of the inline `rgb(r g b / a)` focus ring composited on the surface colour. */
  function ringOnSurface(): number {
    const m = /rgb\((\d+) (\d+) (\d+) \/ ([\d.]+)\)/.exec(inline(root, '--color-focus-ring'));
    if (!m) throw new Error(`no inline rgb focus ring: ${inline(root, '--color-focus-ring')}`);
    const [r, g, b, a] = m.slice(1).map(Number);
    expect(a).toBe(1);
    return srgbLuminance(rgba(r, g, b));
  }

  it('a yellow accent on the light theme falls back to the theme focus ring, which reaches 3:1', () => {
    root.dataset.theme = 'light';
    applyAppearance(root, look(YELLOW, YELLOW));
    expect(inline(root, '--color-accent')).toBe('rgb(255 204 0 / 1)');
    expect(inline(root, '--color-focus-ring')).toBe('');
    expect(contrast(oklchLuminance(computed('--color-focus-ring')), surface())).toBeGreaterThanOrEqual(3);
  });

  it('a yellow accent on the dark theme keeps the system focus ring at 3:1 or more', () => {
    root.dataset.theme = 'dark';
    applyAppearance(root, look(YELLOW, YELLOW));
    expect(inline(root, '--color-focus-ring')).toBe('rgb(255 204 0 / 1)');
    expect(contrast(ringOnSurface(), surface())).toBeGreaterThanOrEqual(3);
  });

  it('a translucent focus ring too faint on the surface is drawn opaque', () => {
    for (const theme of ['light', 'dark']) {
      root.dataset.theme = theme;
      applyAppearance(root, look(rgba(255, 45, 85), rgba(0, 122, 255, 0.5)));
      expect(inline(root, '--color-focus-ring'), theme).toBe('rgb(0 122 255 / 1)');
      expect(contrast(ringOnSurface(), surface()), theme).toBeGreaterThanOrEqual(3);
    }
  });

  it('accent-coloured text keeps the theme link colour at 4.5:1 whatever the system accent', () => {
    for (const theme of ['light', 'dark']) {
      root.dataset.theme = theme;
      const before = computed('--color-link');
      applyAppearance(root, look(YELLOW, YELLOW));
      expect(computed('--color-link'), theme).toBe(before);
      expect(computed('--color-link'), theme).not.toContain('rgb');
      expect(contrast(oklchLuminance(computed('--color-link')), surface()), theme).toBeGreaterThanOrEqual(4.5);
    }
  });

  it('switching theme and applying again moves the focus ring between system and theme colour', () => {
    root.dataset.theme = 'dark';
    applyAppearance(root, look(YELLOW, YELLOW));
    expect(inline(root, '--color-focus-ring')).toBe('rgb(255 204 0 / 1)');
    root.dataset.theme = 'light';
    applyAppearance(root, look(YELLOW, YELLOW));
    expect(inline(root, '--color-focus-ring')).toBe('');
  });
});

// ---------------------------------------------------------------- reveal

describe('reveal window', () => {
  let frames: FrameRequestCallback[] = [];

  // The frame clock is held so the test decides when the next animation frame runs.
  const realFrame = window.requestAnimationFrame;

  beforeEach(() => {
    frames = [];
    document.documentElement.removeAttribute('data-theme-ready');
    const hold = (cb: FrameRequestCallback) => {
      frames.push(cb);
      return frames.length;
    };
    vi.stubGlobal('requestAnimationFrame', hold);
    window.requestAnimationFrame = hold;
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    window.requestAnimationFrame = realFrame;
    document.documentElement.removeAttribute('data-theme-ready');
  });

  async function settle() {
    for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0));
  }

  function nextFrame() {
    const pending = frames;
    frames = [];
    for (const cb of pending) cb(performance.now());
  }

  it('shows the window after one animation frame, then marks the theme ready', async () => {
    let readyAtShow: boolean | null = null;
    mockCommands({
      [SHOW]: () => {
        readyAtShow = document.documentElement.hasAttribute('data-theme-ready');
        return null;
      },
    });
    mockWindows('main');
    const done = revealWindow();
    await settle();
    expect(calls(SHOW)).toHaveLength(0);
    expect(document.documentElement.hasAttribute('data-theme-ready')).toBe(false);
    expect(frames.length).toBeGreaterThan(0);
    nextFrame();
    await done;
    expect(calls(SHOW)).toHaveLength(1);
    expect(readyAtShow).toBe(false);
    expect(document.documentElement.hasAttribute('data-theme-ready')).toBe(true);
  });

  it('a failing show is swallowed', async () => {
    mockCommands({
      [SHOW]: () => {
        throw { code: 'engine.internal', message: 'no window', detail: {} };
      },
    });
    mockWindows('main');
    const done = revealWindow();
    await settle();
    nextFrame();
    await expect(done).resolves.toBeUndefined();
    expect(calls(SHOW)).toHaveLength(1);
  });

  it('a hidden document (no animation frames) still shows the window, once', async () => {
    vi.spyOn(document, 'hidden', 'get').mockReturnValue(true);
    mockCommands({ [SHOW]: () => null });
    mockWindows('main');
    await revealWindow();
    expect(frames).toHaveLength(0);
    expect(calls(SHOW)).toHaveLength(1);
    expect(document.documentElement.hasAttribute('data-theme-ready')).toBe(true);
  });
});
