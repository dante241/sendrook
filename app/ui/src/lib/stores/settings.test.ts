import { get } from 'svelte/store';
import { describe, expect, it } from 'vitest';
import type { UserSettings_Serialize } from '../bindings';
import { calls, mockCommands } from '../../test/ipc-mock';
import { settings } from './settings';

function initial(): UserSettings_Serialize {
  return {
    language: 'en',
    theme: 'Light',
    editor_font: null,
    editor_font_size: 12,
    ui_zoom_pct: 100,
    layout: { orientation: 'Horizontal', sidebar_visible: true, sidebar_px: 260, split_ratio: null },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2 * 1024 * 1024,
    allow_outside_workspace: false,
    recent_workspaces: ['/ws/old'],
  } as UserSettings_Serialize;
}

/** An engine whose `settings.json` also changes on its own (`workspace_open` records the workspace). */
async function engine() {
  let current = initial();
  mockCommands({
    settings_get: () => current,
    settings_set: (a) => {
      current = a.settings;
      return null;
    },
  });
  await settings.load(null);
  return {
    openWorkspace(path: string) {
      current = { ...current, recent_workspaces: [path, ...current.recent_workspaces] };
    },
    saved: () => current,
  };
}

describe('settings store', () => {
  it('a change keeps the recent workspaces the engine recorded after boot', async () => {
    const e = await engine();
    e.openWorkspace('/ws/new');

    await settings.update((s) => ({ ...s, theme: 'Dark' }));

    expect(e.saved()).toMatchObject({ theme: 'Dark', recent_workspaces: ['/ws/new', '/ws/old'] });
    expect(get(settings)).toMatchObject({ theme: 'Dark', recent_workspaces: ['/ws/new', '/ws/old'] });
  });

  it('shows a change at once and keeps every one of several quick changes', async () => {
    const e = await engine();
    e.openWorkspace('/ws/new');

    const first = settings.update((s) => ({ ...s, theme: 'Dark' }));
    expect(get(settings)?.theme).toBe('Dark');
    const second = settings.update((s) => ({ ...s, layout: { ...s.layout, sidebar_visible: false } }));
    await Promise.all([first, second]);

    expect(calls('settings_set')).toHaveLength(2);
    expect(e.saved()).toMatchObject({
      theme: 'Dark',
      layout: { sidebar_visible: false },
      recent_workspaces: ['/ws/new', '/ws/old'],
    });
    expect(get(settings)).toEqual(e.saved());
  });
});
