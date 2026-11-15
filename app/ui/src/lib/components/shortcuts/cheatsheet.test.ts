import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import App from '../../../App.svelte';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { CommandName } from '../../ipc';
import { SHORTCUTS } from '../../shortcuts';

// ---------------------------------------------------------------- mocked world

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

function world(): Handlers {
  const settings = {
    language: 'en',
    theme: 'Light',
    editor_font: null,
    editor_font_size: 13,
    ui_zoom_pct: 100,
    layout: { orientation: 'Vertical', sidebar_visible: true, sidebar_px: 260, split_ratio: 0.5 },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2097152,
    allow_outside_workspace: false,
    recent_workspaces: [],
  };
  return {
    app_info: () => ({ version: '0.1.0', system_locale: 'en-US', settings_path: '/data/settings.json', data_dir: '/data', startup_ms: 1 }),
    settings_get: () => settings,
    settings_set: () => null,
    workspace_recent: () => [],
  };
}

async function boot() {
  cleanup();
  mockCommands(world());
  render(App);
  await waitFor(() => expect(calls('settings_get').length).toBeGreaterThan(0));
}

function cheatsheet(): HTMLElement | null {
  return document.querySelector<HTMLElement>('[data-testid="cheatsheet"]');
}

/** Shortcut ids listed by the open cheat sheet. */
function listed(): string[] {
  return Array.from(cheatsheet()?.querySelectorAll<HTMLElement>('[data-shortcut-id]') ?? []).map(
    (el) => el.dataset.shortcutId ?? '',
  );
}

const ALL = SHORTCUTS.map((s) => s.id);

afterEach(() => cleanup());

describe('cheat sheet', () => {
  it('? opens it listing every shortcut id', async () => {
    await boot();
    expect(cheatsheet()).toBeNull();
    fireEvent.keyDown(document.body, { key: '?', code: 'Slash', shiftKey: true, bubbles: true });
    await waitFor(() => expect(cheatsheet()).not.toBeNull());
    expect([...listed()].sort()).toEqual([...ALL].sort());
  });

  it('Mod+/ opens it listing every shortcut id', async () => {
    await boot();
    expect(cheatsheet()).toBeNull();
    fireEvent.keyDown(document.body, { key: '/', code: 'Slash', ctrlKey: true, bubbles: true });
    await waitFor(() => expect(cheatsheet()).not.toBeNull());
    expect([...listed()].sort()).toEqual([...ALL].sort());
  });
});
