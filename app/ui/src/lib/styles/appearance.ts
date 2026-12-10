// System look on the root element: platform class, the macOS accent and focus ring as inline
// tokens, and the flash-free reveal of the hidden window once the first frame is themed.

import { getCurrentWindow } from '@tauri-apps/api/window';
import type { Appearance, Platform, Rgba } from '../bindings';
import { type Color, contrastRatio, parseColor } from './color';

/** Backend event carrying a new `Appearance` when the system accent or focus colour changes. */
export const APPEARANCE_CHANGED = 'appearance://changed';

const PLATFORMS: Platform[] = ['macos', 'windows', 'linux'];

/** Marks `root` with `platform-<os>`; an unknown platform gets no class (never the macOS look). */
export function applyPlatform(root: HTMLElement, platform: Platform | undefined): void {
  for (const p of PLATFORMS) root.classList.toggle(`platform-${p}`, p === platform);
}

/** WCAG 2.2 non-text contrast a focus indicator needs against the surface it is drawn on. */
const FOCUS_CONTRAST = 3;

/** Share of the accent in the translucent tint (selection, highlighted rows), per theme as in tokens.css. */
const TINT_ALPHA = { light: 0.16, dark: 0.24 };

/** Share of the accent in the translucent focus ring, per theme as in tokens.css. */
const FOCUS_ALPHA = { light: 0.38, dark: 0.5 };

const WHITE: Color = { r: 1, g: 1, b: 1, a: 1 };
const BLACK: Color = { r: 0, g: 0, b: 0, a: 1 };

/** Text on the accent is white, as macOS and the design draw it, unless white drops under this ratio on the accent. */
const ON_ACCENT_WHITE_MIN = 3;

const INLINE = ['--accent', '--focus', '--fg-on-accent', '--accent-tint'];

const byte = (v: number) => Math.round(Math.min(255, Math.max(0, v)));
const rgb = ({ r, g, b }: Rgba) => `rgb(${byte(r)} ${byte(g)} ${byte(b)} / 1)`;

/**
 * Writes the system accent inline: `--accent`, the text on it (`--fg-on-accent`: white, black only on a light accent),
 * its translucent tint, and `--focus` (the accent at the theme's ring opacity) when the accent reaches 3:1
 * on the theme background (else the theme ring stays). `null` restores the token defaults. Text never
 * takes the system accent (it uses `--link`), and the focus ring and tint depend on the theme, so this
 * runs again whenever `data-theme` changes.
 */
export function applyAppearance(root: HTMLElement, appearance: Appearance | null): void {
  if (!appearance) {
    for (const name of INLINE) root.style.removeProperty(name);
    return;
  }
  const { accent } = appearance;
  const color: Color = { r: byte(accent.r) / 255, g: byte(accent.g) / 255, b: byte(accent.b) / 255, a: 1 };
  const dark = root.dataset.theme === 'dark';
  const bg = parseColor(getComputedStyle(root).getPropertyValue('--bg')) ?? (dark ? BLACK : WHITE);

  root.style.setProperty('--accent', rgb(accent));
  root.style.setProperty('--fg-on-accent', contrastRatio(WHITE, color) >= ON_ACCENT_WHITE_MIN ? '#ffffff' : '#000000');
  const theme = dark ? 'dark' : 'light';
  const channels = `${byte(accent.r)}, ${byte(accent.g)}, ${byte(accent.b)}`;
  root.style.setProperty('--accent-tint', `rgba(${channels}, ${TINT_ALPHA[theme]})`);
  if (contrastRatio(color, bg) >= FOCUS_CONTRAST) root.style.setProperty('--focus', `rgba(${channels}, ${FOCUS_ALPHA[theme]})`);
  else root.style.removeProperty('--focus');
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
