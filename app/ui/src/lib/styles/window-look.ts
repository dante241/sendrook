import type { Appearance } from '../bindings';
import type { UserSettings } from '../stores/settings';
import { applyAppearance } from './appearance';

/**
 * A window's look on `<html>`, so every region and CodeMirror inherit it: theme, editor font and zoom
 * from the user settings, accent and focus ring from the system appearance. The system appearance is
 * applied again on every theme change: the focus ring falls back to the theme accent when the system
 * one lacks contrast on that theme's surface.
 */
export function windowLook(root: HTMLElement) {
  let look: Appearance | null = null;

  function applyTheme(theme: 'dark' | 'light') {
    root.dataset.theme = theme;
    applyAppearance(root, look);
  }

  return {
    /** The last system appearance (macOS accent and focus ring). */
    appearance(next: Appearance | null) {
      look = next;
      applyAppearance(root, look);
    },
    /**
     * Applies `s`; until the settings load (`null`), or when they fail to, the theme is the default:
     * following the system. The returned function stops following the system theme.
     */
    settings(s: UserSettings | null): (() => void) | undefined {
      if (s) {
        root.style.setProperty('--editor-font', s.editor_font ? `"${s.editor_font}", var(--mono)` : 'var(--mono)');
        root.style.setProperty('--editor-font-size', `${s.editor_font_size}px`);
        root.style.setProperty('--ui-zoom', String(s.ui_zoom_pct / 100));
      }
      const theme = s?.theme ?? 'System';
      if (theme !== 'System') {
        applyTheme(theme === 'Dark' ? 'dark' : 'light');
        return;
      }
      const dark = window.matchMedia('(prefers-color-scheme: dark)');
      const apply = () => applyTheme(dark.matches ? 'dark' : 'light');
      apply();
      dark.addEventListener('change', apply);
      return () => dark.removeEventListener('change', apply);
    },
  };
}
