import type { ActiveTheme, Appearance, Theme, ThemeVariant } from '../bindings';
import type { UserSettings } from '../stores/settings';
import { applyAppearance } from './appearance';
import { parseColor } from './color';

/** Backend event carrying the theme catalog (with the theme in use) whenever it changes. */
export const THEMES_CHANGED = 'themes://changed';

/** The built-in color theme the engine uses when the settings name none (`color_theme` unset). */
export const DEFAULT_COLOR_THEME = 'builtin:sendrook-default';

/** Theme colours left to the token sheet when the system asks for more contrast. */
const SOFT_KEYS = new Set(['fg-2', 'fg-3', 'fg-ph', 'sep', 'bg-sidebar']);

/** A CSS font-family list of `names`, each quoted. */
const fontStack = (names: string[] | undefined) => (names?.length ? names.map((n) => JSON.stringify(n)).join(', ') : null);

/**
 * A window's look on `<html>`, so every region and CodeMirror inherit it: mode, editor font and zoom
 * from the user settings, colours and fonts from the color theme, accent and focus ring from the theme
 * or else the system appearance. Every change applies the whole look again, in one order: the mode
 * (`data-theme`: a theme's forced mode, else the settings, else the OS), then the theme's colours and
 * fonts of that mode in place of the previous ones, then the accent tokens derived for that surface.
 */
export function windowLook(root: HTMLElement) {
  let system: Appearance | null = null;
  let mode: Theme | 'System' = 'System';
  let active: ActiveTheme | null = null;
  /** Inline names the theme wrote last, cleared before the next apply. */
  let written: string[] = [];

  const scheme = window.matchMedia('(prefers-color-scheme: dark)');
  const contrast = window.matchMedia('(prefers-contrast: more)');

  function apply() {
    const effective = active?.forced ?? mode;
    const dark = effective === 'System' ? scheme.matches : effective === 'Dark';
    root.dataset.theme = dark ? 'dark' : 'light';

    for (const name of written) root.style.removeProperty(name);
    written = [];
    const set = (name: string, value: string) => {
      root.style.setProperty(name, value);
      written.push(name);
    };
    const variant: ThemeVariant | null | undefined = dark ? active?.def.dark : active?.def.light;
    const more = contrast.matches;
    for (const [key, value] of Object.entries(variant?.colors ?? {})) {
      if (key !== 'accent' && !(more && SOFT_KEYS.has(key))) set(`--${key}`, value);
    }
    const font = fontStack(variant?.fonts?.ui);
    if (font) set('--theme-font', font);
    const mono = fontStack(variant?.fonts?.mono);
    if (mono) set('--theme-mono', mono);

    const accent = variant?.colors?.accent ? parseColor(variant.colors.accent) : null;
    if (!accent) {
      applyAppearance(root, system);
      return;
    }
    const rgba = { r: accent.r * 255, g: accent.g * 255, b: accent.b * 255, a: accent.a };
    applyAppearance(root, { accent: rgba, focus_ring: system?.focus_ring ?? rgba });
  }

  return {
    /** The last system appearance (macOS accent and focus ring); a theme accent wins over it. */
    appearance(next: Appearance | null) {
      system = next;
      apply();
    },
    /** The color theme in use; until it loads (`null`) the look is the default one. */
    theme(next: ActiveTheme | null) {
      active = next;
      apply();
    },
    /**
     * Applies `s`; until the settings load (`null`), or when they fail to, the mode is the default:
     * following the system. While applied, the look follows the OS scheme (when the mode in effect is
     * `System`) and contrast; the returned function stops following them.
     */
    settings(s: UserSettings | null): () => void {
      if (s) {
        root.style.setProperty('--editor-font', s.editor_font ? `"${s.editor_font}", var(--mono)` : 'var(--mono)');
        root.style.setProperty('--editor-font-size', `${s.editor_font_size}px`);
        root.style.setProperty('--ui-zoom', String(s.ui_zoom_pct / 100));
      }
      mode = s?.theme ?? 'System';
      apply();
      scheme.addEventListener('change', apply);
      contrast.addEventListener('change', apply);
      return () => {
        scheme.removeEventListener('change', apply);
        contrast.removeEventListener('change', apply);
      };
    },
  };
}
