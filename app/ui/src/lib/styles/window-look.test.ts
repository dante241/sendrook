// The color theme on `<html>`: the variant of the mode in effect as inline tokens, its fonts as
// `--theme-font` / `--theme-mono`, its accent in place of the system one, a forced mode over the
// settings and the OS, and the soft keys left to the token sheet under `prefers-contrast: more`.

import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { ActiveTheme, Appearance, Theme } from '../bindings';
import type { UserSettings } from '../stores/settings';
import { applyAppearance } from './appearance';
import { parseColor } from './color';
import { windowLook } from './window-look';

type Listener = () => void;
const media = new Map<string, boolean>();
const listeners: Array<{ query: string; fn: Listener }> = [];

function installMedia(): void {
  media.clear();
  listeners.length = 0;
  window.matchMedia = ((query: string) => ({
    get matches() {
      return media.get(query) ?? false;
    },
    media: query,
    addEventListener: (_: string, fn: Listener) => void listeners.push({ query, fn }),
    removeEventListener: (_: string, fn: Listener) => {
      const i = listeners.findIndex((l) => l.query === query && l.fn === fn);
      if (i >= 0) listeners.splice(i, 1);
    },
  })) as never;
}

function setMedia(query: string, matches: boolean): void {
  media.set(query, matches);
  for (const l of listeners.filter((x) => x.query === query)) l.fn();
}

const SCHEME = '(prefers-color-scheme: dark)';
const CONTRAST = '(prefers-contrast: more)';

const root = document.documentElement;
const inline = (name: string) => root.style.getPropertyValue(name).trim().toLowerCase();
const channels = (name: string) => {
  const c = parseColor(inline(name));
  return c && [c.r, c.g, c.b].map((v) => Math.round(v * 255));
};

function theme(name: string, light: Record<string, string> | null, dark: Record<string, string> | null, forced: Theme | null = null, fonts = {}): ActiveTheme {
  const def = { schema: 'sendrook.theme/1', name, ...(light && { light: { colors: light, fonts } }), ...(dark && { dark: { colors: dark } }) };
  const info = { id: `file:${name}`, name, author: null, source: { type: 'builtin' }, light: !!light, dark: !!dark, swatch: { side: null, main: null } };
  return { info, def, forced } as unknown as ActiveTheme;
}

const FROST = theme(
  'Frost',
  { accent: '#0369a1', bg: '#f8fafc', 'bg-sidebar': '#e2e8f0', 'fg-2': '#444444', fg: '#0f172a' },
  { accent: '#38bdf8', bg: '#0f172a', fg: '#e2e8f0' },
  null,
  { ui: ['Inter', 'Helvetica Neue'], mono: ['JetBrains Mono'] },
);
const NORD = theme('Nord', null, { accent: '#88c0d0', bg: '#2e3440', 'bg-sidebar': '#3b4252' }, 'Dark');
const DEFAULT = theme('Sendrook Default', {}, {});
const SYSTEM: Appearance = { accent: { r: 52, g: 199, b: 89, a: 1 }, focus_ring: { r: 0, g: 64, b: 221, a: 0.8 } };
const NAMES = ['--bg', '--bg-sidebar', '--fg', '--fg-2', '--theme-font', '--theme-mono'];

const settings = (mode: Theme) => ({ theme: mode, editor_font: null, editor_font_size: 13, ui_zoom_pct: 100 }) as unknown as UserSettings;

/** What `applyAppearance` writes for `appearance` on an element carrying the root's theme and colours. */
function expected(appearance: Appearance): Record<string, string> {
  const ref = document.createElement('div');
  ref.dataset.theme = root.dataset.theme;
  ref.style.cssText = root.style.cssText;
  for (const n of ['--accent', '--focus', '--fg-on-accent', '--accent-tint', '--sel-fg', '--sel-meth-mix']) ref.style.removeProperty(n);
  document.body.append(ref);
  applyAppearance(ref, appearance);
  ref.remove();
  return Object.fromEntries(['--sel-fg', '--focus', '--fg-on-accent'].map((n) => [n, ref.style.getPropertyValue(n).trim().toLowerCase()]));
}

let look: ReturnType<typeof windowLook>;
let stop: (() => void) | undefined;
const use = (mode: Theme) => {
  stop?.();
  stop = look.settings(settings(mode));
};

beforeEach(() => {
  installMedia();
  look = windowLook(root);
  stop = undefined;
});

afterEach(() => {
  stop?.();
  for (const attr of ['style', 'data-theme']) root.removeAttribute(attr);
});

describe('windowLook.theme', () => {
  it('writes the light variant colours and quoted font stacks inline', () => {
    use('Light');
    look.theme(FROST);
    expect(root.dataset.theme).toBe('light');
    expect(inline('--bg')).toBe('#f8fafc');
    expect(inline('--bg-sidebar')).toBe('#e2e8f0');
    expect(inline('--theme-font')).toBe('"inter", "helvetica neue"');
    expect(inline('--theme-mono')).toBe('"jetbrains mono"');
  });

  it('the theme accent wins over the system one, with the system focus ring', () => {
    use('Light');
    look.theme(FROST);
    look.appearance(SYSTEM);
    expect(channels('--accent')).toEqual([3, 105, 161]);
    const want = expected({ accent: { r: 3, g: 105, b: 161, a: 1 }, focus_ring: SYSTEM.focus_ring });
    for (const n of ['--sel-fg', '--focus', '--fg-on-accent']) expect(inline(n), n).toBe(want[n]);
  });

  it('without a system appearance the theme accent is also the focus ring', () => {
    use('Light');
    look.theme(FROST);
    const accent = { r: 3, g: 105, b: 161, a: 1 };
    const want = expected({ accent, focus_ring: accent });
    for (const n of ['--sel-fg', '--focus', '--fg-on-accent']) expect(inline(n), n).toBe(want[n]);
  });

  it('switching to dark writes the dark variant and drops light-only keys', () => {
    use('Light');
    look.theme(FROST);
    use('Dark');
    expect(root.dataset.theme).toBe('dark');
    expect(inline('--bg')).toBe('#0f172a');
    expect(inline('--bg-sidebar')).toBe('');
    expect(inline('--theme-font')).toBe('');
    expect(channels('--accent')).toEqual([0x38, 0xbd, 0xf8]);
  });

  it.each([
    ['Default', DEFAULT],
    ['null', null],
  ])('%s clears every theme name and brings back the system accent', (_, next) => {
    look.appearance(SYSTEM);
    use('Light');
    look.theme(FROST);
    look.theme(next);
    for (const n of NAMES) expect(inline(n), n).toBe('');
    expect(channels('--accent')).toEqual([52, 199, 89]);
    expect(root.dataset.theme).toBe('light');
  });

  it('Default without a system appearance leaves no inline accent', () => {
    use('Light');
    look.theme(FROST);
    look.theme(DEFAULT);
    expect(inline('--accent')).toBe('');
  });

  it('a forced mode wins over the settings; a free theme follows them again', () => {
    use('Light');
    look.theme(NORD);
    expect(root.dataset.theme).toBe('dark');
    expect(inline('--bg')).toBe('#2e3440');
    use('Light');
    expect(root.dataset.theme).toBe('dark');
    look.theme(FROST);
    expect(root.dataset.theme).toBe('light');
    expect(inline('--bg')).toBe('#f8fafc');
  });

  it('more contrast leaves the soft keys to the token sheet, and a change applies again', () => {
    use('Light');
    look.theme(FROST);
    setMedia(CONTRAST, true);
    expect(inline('--fg-2')).toBe('');
    expect(inline('--bg-sidebar')).toBe('');
    expect(inline('--bg')).toBe('#f8fafc');
    expect(inline('--fg')).toBe('#0f172a');
    setMedia(CONTRAST, false);
    expect(inline('--fg-2')).toBe('#444444');
    expect(inline('--bg-sidebar')).toBe('#e2e8f0');
  });

  it('follows the OS scheme only while the mode in effect is System', () => {
    use('System');
    look.theme(NORD);
    setMedia(SCHEME, false);
    expect(root.dataset.theme).toBe('dark');
    look.theme(FROST);
    expect(root.dataset.theme).toBe('light');
    setMedia(SCHEME, true);
    expect(root.dataset.theme).toBe('dark');
    expect(inline('--bg')).toBe('#0f172a');
    setMedia(SCHEME, false);
    expect(root.dataset.theme).toBe('light');
    expect(inline('--bg')).toBe('#f8fafc');
  });
});
