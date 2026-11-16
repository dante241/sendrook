// Settings saved with compare-and-set on the snapshot revision: a stale save is rebased onto the
// latest snapshot and retried (at most 3 times), and `settings://changed` refreshes every window.

import { get } from 'svelte/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../test/ipc-mock';
import type { UserSettings_Serialize } from '../bindings';

type Json = any;
type SettingsModule = typeof import('./settings');

function initial(): UserSettings_Serialize {
  return {
    language: 'en',
    theme: 'Light',
    editor_font: null,
    editor_font_size: 13,
    ui_zoom_pct: 100,
    layout: {
      orientation: 'Vertical',
      sidebar_visible: true,
      sidebar_px: 260,
      split_ratio: 0.5,
    },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2097152,
    allow_outside_workspace: false,
    recent_workspaces: ['/w'],
  } as UserSettings_Serialize;
}

const CONSOLE_KEY = {
  key: 'p',
  code: 'KeyP',
  mod_key: false,
  alt: true,
  shift: false,
};

function arg(a: Json, snake: string): Json {
  const camel = snake.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
  return a?.[snake] ?? a?.[camel];
}

/** The engine's `settings.json` with its revision; `settings_set` is compare-and-set on it. */
function engine(opts: { alwaysStale?: boolean } = {}) {
  const file = { settings: initial(), revision: 0 };
  mockCommands({
    settings_get: () => ({ settings: file.settings, revision: file.revision }),
    settings_set: async (a: Json) => {
      // Answer after the other window had a chance to read, like a real round trip.
      await new Promise((r) => setTimeout(r, 1));
      if (opts.alwaysStale || arg(a, 'expected_revision') !== file.revision) {
        throw { code: 'settings.stale_revision', message: 'stale', detail: {} };
      }
      file.settings = a.settings;
      file.revision += 1;
      return { settings: file.settings, revision: file.revision };
    },
  });
  return {
    file,
    /** Another window saved meanwhile. */
    bump(change: (s: UserSettings_Serialize) => UserSettings_Serialize) {
      file.settings = change(file.settings);
      file.revision += 1;
    },
  };
}

/** A fresh settings store, as a second window has its own module instance. */
async function windowStore(): Promise<SettingsModule['settings']> {
  vi.resetModules();
  return (await import('./settings')).settings;
}

afterEach(() => {
  vi.resetModules();
});

describe('settings revision (AC-04.e)', () => {
  it('ac04_e_a_stale_save_is_rebased_onto_the_latest_snapshot_and_sent_again', async () => {
    const e = engine();
    const settings = await windowStore();
    await settings.load(null);
    e.bump(
      (s) =>
        ({
          ...s,
          shortcuts: { 'toggle-console': [CONSOLE_KEY] },
        }) as UserSettings_Serialize,
    );

    await settings.update((s) => ({ ...s, theme: 'Dark' }));

    expect(e.file.revision).toBe(2);
    expect(e.file.settings).toMatchObject({
      theme: 'Dark',
      shortcuts: { 'toggle-console': [CONSOLE_KEY] },
    });
    const sets = calls('settings_set') as Json[];
    expect(sets.length).toBe(2);
    expect(arg(sets[0], 'expected_revision')).toBe(0);
    expect(arg(sets[1], 'expected_revision')).toBe(1);
    expect(get(settings)).toMatchObject({
      theme: 'Dark',
      shortcuts: { 'toggle-console': [CONSOLE_KEY] },
    });
  });

  it('ac04_e_two_windows_changing_theme_and_shortcut_at_once_both_land_in_the_file', async () => {
    const e = engine();
    const first = await windowStore();
    await first.load(null);
    const second = await windowStore();
    await second.load(null);
    expect(first).not.toBe(second);

    await Promise.all([
      first.update((s) => ({ ...s, theme: 'Dark' })),
      second.update(
        (s) =>
          ({
            ...s,
            shortcuts: { 'toggle-console': [CONSOLE_KEY] },
          }) as UserSettings_Serialize,
      ),
    ]);

    expect(e.file.settings).toMatchObject({
      theme: 'Dark',
      shortcuts: { 'toggle-console': [CONSOLE_KEY] },
    });
    expect(e.file.revision).toBe(2);
  });

  it('ac04_e_rebasing_gives_up_after_three_retries', async () => {
    engine({ alwaysStale: true });
    const settings = await windowStore();
    await settings.load(null);

    await settings.update((s) => ({ ...s, theme: 'Dark' })).catch(() => {});

    const sent = calls('settings_set').length;
    expect(sent).toBeGreaterThanOrEqual(3);
    expect(sent).toBeLessThanOrEqual(4);
  });
});

// D55: applying the theme to the page is App.svelte's `$effect` (T20); here only the store, language and shortcuts.
describe('settings changed in another window (AC-04.f)', () => {
  it('ac04_f_settings_changed_updates_the_store_theme_language_and_shortcuts_at_once', async () => {
    engine();
    const settings = await windowStore();
    await settings.load(null);
    const i18n = await import('../i18n');
    expect(i18n.currentLang()).toBe('en');

    const next = {
      settings: {
        ...initial(),
        theme: 'Dark',
        language: 'vi',
        shortcuts: { 'toggle-console': [CONSOLE_KEY] },
      },
      revision: 7,
    };
    await emitEvent('settings://changed', next);
    await new Promise((r) => setTimeout(r, 10));

    expect(get(settings)).toMatchObject({ theme: 'Dark', language: 'vi' });
    expect(settings.snapshot()).toMatchObject({
      revision: 7,
      settings: { theme: 'Dark' },
    });
    expect(i18n.currentLang()).toBe('vi');
    const overrides = (get(settings) as Json).shortcuts;
    const shortcuts = await import('../shortcuts');
    const press = new KeyboardEvent('keydown', {
      key: 'p',
      code: 'KeyP',
      altKey: true,
    });
    expect(shortcuts.commandFor(press, overrides)).toBe('toggle-console');
  });

  it('ac04_f_the_next_save_after_a_change_event_uses_the_new_revision', async () => {
    const e = engine();
    const settings = await windowStore();
    await settings.load(null);
    e.bump((s) => ({ ...s, editor_font_size: 15 }));
    await emitEvent('settings://changed', {
      settings: e.file.settings,
      revision: e.file.revision,
    });
    await new Promise((r) => setTimeout(r, 10));

    await settings.update((s) => ({ ...s, theme: 'Dark' }));

    const sets = calls('settings_set') as Json[];
    expect(sets.length).toBe(1);
    expect(arg(sets[0], 'expected_revision')).toBe(1);
    expect(e.file.settings).toMatchObject({
      theme: 'Dark',
      editor_font_size: 15,
    });
  });
});
