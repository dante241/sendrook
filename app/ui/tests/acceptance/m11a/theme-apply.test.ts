// Theme colours and fonts on `<html>`. `windowLook(root).theme(active)` writes the variant's colours of
// the effective mode as inline `--<key>`, the fonts as `--theme-font` / `--theme-mono`, and the theme
// accent in place of the system one. A forced mode wins over the settings and the OS. `prefers-contrast:
// more` drops the five soft keys. Default (or `null`) clears it all. Each of the 8 window entries applies
// `AppInfo.color_theme` before it reveals itself and follows `themes://changed`.
//
// | Clause  | Tests |
// | AC-20.a | ac20_a_* |
// | AC-20.b | ac20_b_* |
// | AC-20.c | ac20_c_* |
// | AC-20.d | ac20_d_* |
// | AC-20.e | ac20_e_* |
// | AC-20.f | ac20_f_* |
// | AC-20.g | ac20_g_* |
// | AC-20.h | ac20_h_* (`design-typography.test.ts` pins the editor font prefix in the gate) |
// | AC-20.i | ac20_i_* |
// | AC-21.a | ac21_a_* |
// | AC-21.b | ac21_b_* |

import { cleanup, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { applyAppearance } from '../../../src/lib/styles/appearance';
import { parseColor } from '../../../src/lib/styles/color';
import { declValue, rulesFor, tokenRules } from '../design-css';
import { appInfo, boot, userSettings, type Json } from '../harness';
import {
  DEFAULT_ACTIVE,
  FROST_ACTIVE,
  NORD_ACTIVE,
  THEME_INLINE,
  activeTheme,
  backendHandlers,
  callsOf,
  catalog,
  entry,
  lookModule,
  resetBackend,
  settle,
  themeDef,
  themeInfo,
  themesChanged,
  variant,
  type WindowLook,
} from './helpers';

// ---------------------------------------------------------------- media queries

type MediaListener = (e: { matches: boolean; media: string }) => void;
const media = new Map<string, boolean>();
const mediaListeners: Array<{ query: string; fn: MediaListener }> = [];

/** `window.matchMedia` whose answers tests set; `change` reaches every listener of that query. */
function installMedia(state: { dark?: boolean; contrastMore?: boolean } = {}): void {
  media.clear();
  mediaListeners.length = 0;
  media.set('(prefers-color-scheme: dark)', Boolean(state.dark));
  media.set('(prefers-contrast: more)', Boolean(state.contrastMore));
  const norm = (q: string) => q.replace(/\s+/g, ' ').trim();
  window.matchMedia = ((query: string) => {
    const q = norm(query);
    const list = {
      get matches() {
        return media.get(q) ?? false;
      },
      media: q,
      onchange: null,
      addEventListener: (_type: string, fn: MediaListener) => void mediaListeners.push({ query: q, fn }),
      removeEventListener: (_type: string, fn: MediaListener) => {
        const i = mediaListeners.findIndex((l) => l.query === q && l.fn === fn);
        if (i >= 0) mediaListeners.splice(i, 1);
      },
      addListener: (fn: MediaListener) => void mediaListeners.push({ query: q, fn }),
      removeListener: (fn: MediaListener) => {
        const i = mediaListeners.findIndex((l) => l.query === q && l.fn === fn);
        if (i >= 0) mediaListeners.splice(i, 1);
      },
      dispatchEvent: () => false,
    };
    return list;
  }) as never;
}

/** The OS changes `query` to `matches` and tells its listeners. */
function setMedia(query: string, matches: boolean): void {
  media.set(query, matches);
  for (const l of mediaListeners.filter((x) => x.query === query)) l.fn({ matches, media: query });
}

const SCHEME = '(prefers-color-scheme: dark)';
const CONTRAST = '(prefers-contrast: more)';

// ---------------------------------------------------------------- root

const root = () => document.documentElement;
const inline = (name: string) => root().style.getPropertyValue(name).trim();
const inlineLower = (name: string) => inline(name).toLowerCase();
const theme = () => root().dataset.theme;

function resetRoot(): void {
  for (const attr of ['class', 'style', 'data-theme', 'data-theme-ready']) root().removeAttribute(attr);
}

const SYSTEM = { accent: { r: 52, g: 199, b: 89, a: 1 }, focus_ring: { r: 0, g: 64, b: 221, a: 0.8 } };
const FROST_ACCENT = { r: 3, g: 105, b: 161, a: 1 };
/** Names `applyAppearance` writes. */
const APPEARANCE_INLINE = ['--accent', '--focus', '--fg-on-accent', '--accent-tint', '--sel-fg', '--sel-meth-mix'];

/** RGB channels (0–255) of inline `name`, read with `parseColor`. */
function channels(name: string): number[] {
  const c = parseColor(inline(name));
  if (!c) throw new Error(`${name} = ${JSON.stringify(inline(name))} is not a colour`);
  return [c.r, c.g, c.b].map((v) => Math.round(v * 255));
}

/**
 * What `applyAppearance(appearance)` writes for the root's current theme and inline colours: an element
 * with the same `data-theme` and inline tokens (minus the appearance ones) takes the call.
 */
function expectedAppearance(appearance: Json): Record<string, string> {
  const ref = document.createElement('div');
  ref.dataset.theme = root().dataset.theme ?? 'light';
  ref.style.cssText = root().style.cssText;
  for (const n of APPEARANCE_INLINE) ref.style.removeProperty(n);
  document.body.appendChild(ref);
  applyAppearance(ref, appearance);
  const out = Object.fromEntries(['--accent', '--sel-fg', '--focus', '--fg-on-accent'].map((n) => [n, ref.style.getPropertyValue(n).trim()]));
  ref.remove();
  return out;
}

let look: WindowLook;
let stopSettings: (() => void) | undefined;

async function newLook(): Promise<WindowLook> {
  return (await lookModule()).windowLook(root());
}

const settings = (mode: 'System' | 'Light' | 'Dark') => {
  stopSettings?.();
  stopSettings = look.settings(userSettings({ theme: mode }));
};

/** A light-only theme setting every key that `prefers-contrast: more` leaves to the token sheet. */
const SOFT = activeTheme(
  themeInfo('file:soft', 'Soft', { type: 'file', file: 'soft.sendrook-theme.json' }, true, false, { side: '#dddddd', main: '#fafafa' }),
  themeDef('Soft', variant({ bg: '#fafafa', 'bg-sidebar': '#dddddd', 'fg-2': '#444444', 'fg-3': '#555555', 'fg-ph': '#666666', sep: '#cccccc', fg: '#111111' }), null),
  'Light',
);
const SOFT_KEYS = ['--fg-2', '--fg-3', '--fg-ph', '--sep', '--bg-sidebar'];

describe('AC-20 windowLook.theme', () => {
  beforeEach(async () => {
    resetRoot();
    installMedia();
    stopSettings = undefined;
    look = await newLook();
  });
  afterEach(() => {
    stopSettings?.();
    resetRoot();
  });

  it('ac20_a_frost_light_sets_colours_and_font_stacks_inline', () => {
    settings('Light');
    look.theme(FROST_ACTIVE);
    expect(theme()).toBe('light');
    expect(inlineLower('--bg')).toBe('#f8fafc');
    expect(inlineLower('--bg-sidebar')).toBe('#e2e8f0');
    expect(inline('--theme-font')).toBe('"Inter", "Helvetica Neue"');
    expect(inline('--theme-mono')).toBe('"JetBrains Mono"');
  });

  it('ac20_a_theme_before_settings_gives_the_same_result', () => {
    look.theme(FROST_ACTIVE);
    settings('Light');
    expect(inlineLower('--bg')).toBe('#f8fafc');
    expect(inline('--theme-font')).toBe('"Inter", "Helvetica Neue"');
  });

  it('ac20_b_theme_accent_wins_over_a_later_system_appearance', () => {
    settings('Light');
    look.theme(FROST_ACTIVE);
    look.appearance(SYSTEM);
    expect(channels('--accent')).toEqual([3, 105, 161]);
    const want = expectedAppearance({ accent: FROST_ACCENT, focus_ring: SYSTEM.focus_ring });
    for (const n of ['--sel-fg', '--focus', '--fg-on-accent']) expect(inline(n), n).toBe(want[n]);
  });

  it('ac20_b_theme_accent_wins_over_an_earlier_system_appearance', () => {
    look.appearance(SYSTEM);
    settings('Light');
    look.theme(FROST_ACTIVE);
    expect(channels('--accent')).toEqual([3, 105, 161]);
    const want = expectedAppearance({ accent: FROST_ACCENT, focus_ring: SYSTEM.focus_ring });
    for (const n of ['--sel-fg', '--focus', '--fg-on-accent']) expect(inline(n), n).toBe(want[n]);
  });

  it('ac20_b_without_system_appearance_the_theme_accent_is_also_the_focus_ring', () => {
    look.appearance(null);
    settings('Light');
    look.theme(FROST_ACTIVE);
    expect(channels('--accent')).toEqual([3, 105, 161]);
    const want = expectedAppearance({ accent: FROST_ACCENT, focus_ring: FROST_ACCENT });
    for (const n of ['--sel-fg', '--focus', '--fg-on-accent']) expect(inline(n), n).toBe(want[n]);
  });

  it('ac20_c_switching_settings_to_dark_uses_the_dark_variant_and_drops_light_only_keys', () => {
    settings('Light');
    look.theme(FROST_ACTIVE);
    expect(inlineLower('--bg-sidebar')).toBe('#e2e8f0');
    settings('Dark');
    expect(theme()).toBe('dark');
    expect(inlineLower('--bg')).toBe('#0f172a');
    expect(inline('--bg-sidebar')).toBe('');
    expect(channels('--accent')).toEqual([0x38, 0xbd, 0xf8]);
  });

  it('ac20_d_default_clears_every_theme_name_and_brings_back_the_system_accent', () => {
    look.appearance(SYSTEM);
    settings('Light');
    look.theme(FROST_ACTIVE);
    look.theme(DEFAULT_ACTIVE);
    for (const n of THEME_INLINE.filter((x) => x !== '--accent')) expect(inline(n), n).toBe('');
    expect(channels('--accent')).toEqual([52, 199, 89]);
    const want = expectedAppearance(SYSTEM);
    for (const n of ['--sel-fg', '--fg-on-accent']) expect(inline(n), n).toBe(want[n]);
  });

  it('ac20_d_default_without_system_appearance_leaves_no_inline_accent', () => {
    settings('Light');
    look.theme(FROST_ACTIVE);
    look.theme(DEFAULT_ACTIVE);
    for (const n of THEME_INLINE) expect(inline(n), n).toBe('');
  });

  it('ac20_e_forced_dark_wins_over_light_settings_and_null_follows_settings', () => {
    settings('Light');
    look.theme(NORD_ACTIVE);
    expect(theme()).toBe('dark');
    expect(inlineLower('--bg')).toBe('#2e3440');
    look.theme(FROST_ACTIVE);
    expect(theme()).toBe('light');
    expect(inlineLower('--bg')).toBe('#f8fafc');
  });

  it('ac20_e_forced_dark_holds_when_settings_change', () => {
    look.theme(NORD_ACTIVE);
    settings('Light');
    expect(theme()).toBe('dark');
    settings('Dark');
    expect(theme()).toBe('dark');
  });

  it('ac20_f_contrast_more_leaves_the_soft_keys_to_the_token_sheet', async () => {
    resetRoot();
    installMedia({ contrastMore: true });
    look = await newLook();
    settings('Light');
    look.theme(SOFT);
    expect(inlineLower('--bg')).toBe('#fafafa');
    expect(inlineLower('--fg')).toBe('#111111');
    for (const n of SOFT_KEYS) expect(inline(n), n).toBe('');
  });

  it('ac20_f_a_contrast_change_applies_the_theme_again', () => {
    settings('Light');
    look.theme(SOFT);
    expect(inlineLower('--fg-2')).toBe('#444444');
    setMedia(CONTRAST, true);
    for (const n of SOFT_KEYS) expect(inline(n), n).toBe('');
    expect(inlineLower('--bg')).toBe('#fafafa');
    setMedia(CONTRAST, false);
    expect(inlineLower('--fg-2')).toBe('#444444');
    expect(inlineLower('--sep')).toBe('#cccccc');
    expect(inlineLower('--bg-sidebar')).toBe('#dddddd');
  });

  it('ac20_g_theme_null_is_like_default', () => {
    look.appearance(SYSTEM);
    settings('Light');
    look.theme(FROST_ACTIVE);
    look.theme(null);
    for (const n of THEME_INLINE.filter((x) => x !== '--accent')) expect(inline(n), n).toBe('');
    expect(channels('--accent')).toEqual([52, 199, 89]);
    expect(theme()).toBe('light');
  });

  it('ac20_i_forced_theme_ignores_os_scheme_and_a_free_theme_follows_it_again', () => {
    settings('System');
    look.theme(NORD_ACTIVE);
    expect(theme()).toBe('dark');
    setMedia(SCHEME, false);
    expect(theme()).toBe('dark');
    look.theme(FROST_ACTIVE);
    expect(theme()).toBe('light');
    setMedia(SCHEME, true);
    expect(theme()).toBe('dark');
    expect(inlineLower('--bg')).toBe('#0f172a');
    setMedia(SCHEME, false);
    expect(theme()).toBe('light');
    expect(inlineLower('--bg')).toBe('#f8fafc');
  });

  it('ac20_i_os_scheme_is_followed_even_when_the_theme_came_before_the_settings', () => {
    look.theme(FROST_ACTIVE);
    settings('System');
    setMedia(SCHEME, true);
    expect(theme()).toBe('dark');
    setMedia(SCHEME, false);
    expect(theme()).toBe('light');
  });
});

describe('AC-20 token sheet', () => {
  it('ac20_h_font_and_mono_tokens_fall_back_from_the_theme_names', () => {
    const rootRules = rulesFor(tokenRules(), ':root');
    const font = declValue(rootRules, '--font') ?? '';
    const mono = declValue(rootRules, '--mono') ?? '';
    expect(font.replace(/\s+/g, ' ')).toMatch(/^var\(--theme-font, -apple-system/);
    expect(mono.replace(/\s+/g, ' ')).toMatch(/^var\(--theme-mono, /);
  });
});

// ---------------------------------------------------------------- window entries

interface Entry {
  name: string;
  file: string;
  view: string | null;
  label: string;
}

const ENTRIES: Entry[] = [
  { name: 'app', file: 'App.svelte', view: null, label: 'main' },
  { name: 'settings', file: 'SettingsWindow.svelte', view: 'settings', label: 'settings' },
  { name: 'workspaces', file: 'WorkspacesWindow.svelte', view: 'workspaces', label: 'workspaces' },
  { name: 'runner', file: 'RunnerWindow.svelte', view: 'runner', label: 'runner-01HXACCEPTM11A000000000RUN' },
  { name: 'loadtest', file: 'LoadTestWindow.svelte', view: 'loadtest', label: 'loadtest-01HXACCEPTM11A0000000LOAD' },
  { name: 'apidesign', file: 'ApiDesignWindow.svelte', view: 'apidesign', label: 'apidesign-01HXACCEPTM11A00000000AD' },
  { name: 'git', file: 'GitWindow.svelte', view: 'git', label: 'git-01HXACCEPTM11A0000000000GIT' },
  { name: 'extensions', file: 'ExtensionsWindow.svelte', view: 'extensions', label: 'extensions' },
];

/** `--bg` inline on `<html>` at each `show` of the native window. */
let bgAtShow: string[] = [];

/** Boots `e` with `AppInfo.color_theme` = Frost and waits until it shows its window. */
async function bootEntry(e: Entry): Promise<void> {
  resetBackend({ catalog: catalog(undefined, FROST_ACTIVE) });
  bgAtShow = [];
  window.history.replaceState(null, '', e.view ? `/?view=${e.view}` : '/');
  const app = await entry(e.file);
  await boot(
    {
      label: e.label,
      windowKey: e.label,
      bootWorkspace: e.view === null ? null : '/w',
      settings: userSettings({ theme: 'Light', onboarding_seen: true }),
      info: appInfo({ platform: 'macos', color_theme: FROST_ACTIVE }),
      handlers: {
        ...backendHandlers(),
        settings_get: () => ({ settings: userSettings({ theme: 'Light', onboarding_seen: true }), revision: 0 }),
        git_status: () => ({ available: true, repo: null, files: [], items: [] }),
        'plugin:window|show': () => {
          bgAtShow.push(document.documentElement.style.getPropertyValue('--bg').trim().toLowerCase());
          return null;
        },
      },
    },
    { app },
  );
  await waitFor(() => expect(bgAtShow.length, `${e.file} showed its window`).toBeGreaterThan(0), { timeout: 3000 });
}

describe('AC-21 every window entry', () => {
  afterEach(async () => {
    cleanup();
    window.history.replaceState(null, '', '/');
    await settle(30);
  });

  for (const e of ENTRIES) {
    it(`ac21_a_${e.name}_has_the_theme_on_html_before_it_reveals_the_window`, async () => {
      await bootEntry(e);
      expect(bgAtShow[0]).toBe('#f8fafc');
    });

    it(`ac21_b_${e.name}_follows_themes_changed_without_calling_theme_list`, async () => {
      await bootEntry(e);
      await settle(50);
      const lists = callsOf('theme_list').length;
      await themesChanged(catalog(undefined, NORD_ACTIVE));
      await waitFor(() => expect(document.documentElement.style.getPropertyValue('--bg').trim().toLowerCase()).toBe('#2e3440'));
      expect(document.documentElement.dataset.theme).toBe('dark');
      await settle(50);
      expect(callsOf('theme_list').length).toBe(lists);
    });
  }
});
