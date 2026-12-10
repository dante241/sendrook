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

/** WCAG text contrast the selected text keeps on the selection tint. */
const SEL_TEXT_CONTRAST = 4.5;

/** Opaque grounds the selection tint is drawn on (panes, sidebar, toolbar), each also under `--fill-2` (tracks). */
const SEL_GROUNDS = ['--bg', '--bg-2', '--bg-3', '--bg-toolbar'];

/** Method colours, kept on a selected row or tab (see `--sel-meth-mix`). */
const METHOD_COLORS = ['--m-get', '--m-post', '--m-put', '--m-patch', '--m-del', '--m-gql', '--m-stream', '--m-other'];

const INLINE = ['--accent', '--focus', '--fg-on-accent', '--accent-tint', '--sel-fg', '--sel-meth-mix'];

const byte = (v: number) => Math.round(Math.min(255, Math.max(0, v)));
const rgb = ({ r, g, b }: Rgba) => `rgb(${byte(r)} ${byte(g)} ${byte(b)} / 1)`;

/** `top` painted over the opaque `under`. */
const over = (top: Color, under: Color): Color => {
  const mix = (t: number, u: number) => t * top.a + u * (1 - top.a);
  return { r: mix(top.r, under.r), g: mix(top.g, under.g), b: mix(top.b, under.b), a: 1 };
};

/** `color` at share `k` (0..1) mixed with `toward`. */
const mixed = (color: Color, toward: Color, k: number): Color => ({
  r: color.r * k + toward.r * (1 - k),
  g: color.g * k + toward.g * (1 - k),
  b: color.b * k + toward.b * (1 - k),
  a: 1,
});

/**
 * The largest share (in 5% steps) at which every one of `colors`, mixed with black (white in dark), reaches
 * 4.5:1 on the tint over every ground; 0 when even 5% falls short.
 */
function textShare(colors: Color[], tint: Color, grounds: Color[], dark: boolean): number {
  const toward = dark ? WHITE : BLACK;
  const backs = grounds.map((g) => over(tint, g));
  for (let share = 100; share > 0; share -= 5) {
    const k = share / 100;
    if (colors.every((c) => backs.every((b) => contrastRatio(mixed(c, toward, k), b) >= SEL_TEXT_CONTRAST))) return share;
  }
  return 0;
}

/** The selected text colour for `accent`: the accent mixed with black (white in dark) at its `textShare`. */
function selectedText(accent: Color, tint: Color, grounds: Color[], dark: boolean): Color {
  return mixed(accent, dark ? WHITE : BLACK, textShare([accent], tint, grounds, dark) / 100);
}

/**
 * Writes the system accent inline: `--accent`, the text on it (`--fg-on-accent`: white, black only on a light accent),
 * its translucent tint, the selected text on that tint (`--sel-fg`, see `selectedText`), and `--focus` (the accent at the theme's ring opacity) when the accent reaches 3:1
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
  const style = getComputedStyle(root);
  const bg = parseColor(style.getPropertyValue('--bg')) ?? (dark ? BLACK : WHITE);

  root.style.setProperty('--accent', rgb(accent));
  root.style.setProperty('--fg-on-accent', contrastRatio(WHITE, color) >= ON_ACCENT_WHITE_MIN ? '#ffffff' : '#000000');
  const theme = dark ? 'dark' : 'light';
  const channels = `${byte(accent.r)}, ${byte(accent.g)}, ${byte(accent.b)}`;
  root.style.setProperty('--accent-tint', `rgba(${channels}, ${TINT_ALPHA[theme]})`);
  const fill = parseColor(style.getPropertyValue('--fill-2'));
  const grounds = SEL_GROUNDS.map((name) => (name === '--bg' ? bg : parseColor(style.getPropertyValue(name))))
    .filter((g): g is Color => g !== null && g.a === 1)
    .flatMap((g) => (fill ? [g, over(fill, g)] : [g]));
  const tint = { ...color, a: TINT_ALPHA[theme] };
  const sel = selectedText(color, tint, grounds, dark);
  root.style.setProperty('--sel-fg', rgb({ r: sel.r * 255, g: sel.g * 255, b: sel.b * 255, a: 1 }));
  // A selected row or tab keeps its method colour, mixed toward black (white) as far as this tint needs.
  const methods = METHOD_COLORS.map((name) => parseColor(style.getPropertyValue(name))).filter((c): c is Color => c !== null);
  root.style.setProperty('--sel-meth-mix', `${textShare(methods, tint, grounds, dark)}%`);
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
