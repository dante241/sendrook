// System look on the root element: platform class, the macOS accent and focus ring as inline
// tokens, and the flash-free reveal of the hidden window once the first frame is themed.

import { getCurrentWindow } from '@tauri-apps/api/window';
import type { Appearance, Platform, Rgba } from '../bindings';

/** Backend event carrying a new `Appearance` when the system accent or focus colour changes. */
export const APPEARANCE_CHANGED = 'appearance://changed';

const PLATFORMS: Platform[] = ['macos', 'windows', 'linux'];

/** Marks `root` with `platform-<os>`; an unknown platform gets no class (never the macOS look). */
export function applyPlatform(root: HTMLElement, platform: Platform | undefined): void {
  for (const p of PLATFORMS) root.classList.toggle(`platform-${p}`, p === platform);
}

const rgb = ({ r, g, b, a }: Rgba) => `rgb(${r} ${g} ${b} / ${a})`;

type Srgb = [number, number, number];

/** WCAG relative luminance of an sRGB channel triple in [0, 1]. */
function luminance([r, g, b]: Srgb): number {
  const lin = (x: number) => (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4);
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

/** sRGB triple in [0, 1] (gamut clipped) of an `oklch(L C H)` token value, or `null` when not readable. */
function tokenColor(value: string): Srgb | null {
  const m = /oklch\(\s*([\d.]+)(%?)\s+([\d.]+)\s+([\d.]+)/.exec(value);
  if (!m) return null;
  const l = Number(m[1]) / (m[2] ? 100 : 1);
  const h = (Number(m[4]) * Math.PI) / 180;
  const A = Number(m[3]) * Math.cos(h);
  const B = Number(m[3]) * Math.sin(h);
  const L = (l + 0.3963377774 * A + 0.2158037573 * B) ** 3;
  const M = (l - 0.1055613458 * A - 0.0638541728 * B) ** 3;
  const S = (l - 0.0894841775 * A - 1.291485548 * B) ** 3;
  const encode = (x: number) => {
    const c = Math.min(1, Math.max(0, x));
    return c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055;
  };
  return [
    encode(4.0767416621 * L - 3.3077115913 * M + 0.2309699292 * S),
    encode(-1.2684380046 * L + 2.6097574011 * M - 0.3413193965 * S),
    encode(-0.0041960863 * L - 0.7034186147 * M + 1.707614701 * S),
  ];
}

const contrast = (a: number, b: number) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);

const WHITE: Srgb = [1, 1, 1];
const BLACK: Srgb = [0, 0, 0];

/** The on-accent token (light or dark text) with the higher contrast against `accent`. */
function readableOn(root: HTMLElement, accent: Rgba): string {
  const tokens = getComputedStyle(root);
  const light = luminance(tokenColor(tokens.getPropertyValue('--color-on-accent-light')) ?? WHITE);
  const dark = luminance(tokenColor(tokens.getPropertyValue('--color-on-accent-dark')) ?? BLACK);
  const bg = luminance([accent.r / 255, accent.g / 255, accent.b / 255]);
  return contrast(light, bg) >= contrast(dark, bg) ? 'var(--color-on-accent-light)' : 'var(--color-on-accent-dark)';
}

/** WCAG 2.2 non-text contrast a focus indicator needs against the surface it is drawn on. */
const FOCUS_CONTRAST = 3;

/**
 * The system focus ring when it reaches 3:1 on the active theme's surface (composited at its own
 * alpha), else the same colour opaque, else `null`: the theme's focus ring token. Without readable
 * tokens the surface is taken as white, or black under the dark theme.
 */
function focusRing(root: HTMLElement, ring: Rgba): string | null {
  const surface =
    tokenColor(getComputedStyle(root).getPropertyValue('--color-surface')) ??
    (root.dataset.theme === 'dark' ? BLACK : WHITE);
  const bg = luminance(surface);
  const channels = [ring.r, ring.g, ring.b];
  const meets = (a: number) =>
    contrast(luminance(channels.map((c, i) => (c / 255) * a + surface[i] * (1 - a)) as Srgb), bg) >= FOCUS_CONTRAST;
  if (meets(ring.a ?? 1)) return rgb({ ...ring, a: ring.a ?? 1 });
  if (meets(1)) return rgb({ ...ring, a: 1 });
  return null;
}

const INLINE = ['--color-accent', '--color-focus-ring', '--color-accent-text', '--color-selection'];

/** Text selection tint: the accent, translucent so selected text stays readable on it. */
const SELECTION_ALPHA = 0.3;

/**
 * Writes the system accent, focus ring, readable accent text and selection tint inline; `null`
 * restores the token defaults. Text never takes the system accent (it uses `--color-link`), and the
 * focus ring depends on the theme, so this runs again whenever `data-theme` changes.
 */
export function applyAppearance(root: HTMLElement, appearance: Appearance | null): void {
  if (!appearance) {
    for (const name of INLINE) root.style.removeProperty(name);
    return;
  }
  root.style.setProperty('--color-accent', rgb(appearance.accent));
  const ring = focusRing(root, appearance.focus_ring);
  if (ring) root.style.setProperty('--color-focus-ring', ring);
  else root.style.removeProperty('--color-focus-ring');
  root.style.setProperty('--color-accent-text', readableOn(root, appearance.accent));
  root.style.setProperty('--color-selection', rgb({ ...appearance.accent, a: SELECTION_ALPHA }));
}

/**
 * Shows the hidden window once the first frame can carry theme, platform and accent, then enables
 * theme transitions with `data-theme-ready`. A visible document waits one animation frame; a hidden
 * one (the window starts hidden) gets no animation frames in WKWebView, so it waits one task instead —
 * the first frame is painted on show with the styles already applied. Without a Tauri window (tests,
 * fixture) `show` fails and is ignored.
 */
export async function revealWindow(): Promise<void> {
  await new Promise<void>((resolve) =>
    document.hidden ? setTimeout(resolve, 0) : requestAnimationFrame(() => resolve()),
  );
  try {
    await getCurrentWindow().show();
  } catch {
    // No native window to show.
  }
  document.documentElement.setAttribute('data-theme-ready', '');
}
