// Custom keyboard shortcuts: the editor, recording/disabling/resetting bindings,
// validation, one dispatcher for every command, and settings shared through a
// revisioned snapshot. The editor is the settings window's Shortcuts pane, rendered
// beside the booted app, which shares its settings store.

import { fireEvent, render, waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import SettingsScreen from '../../../src/lib/components/settings/SettingsScreen.svelte';
import { ariaKeyshortcuts, effectiveBindings, validateBinding } from '../../../src/lib/commands';
import { tabs as tabStore } from '../../../src/lib/stores/tabs';
import {
  ID,
  MAC,
  arg,
  bootWorkspace,
  byTestId,
  callCount,
  emitEvent,
  errorInfo,
  lastCall,
  one,
  openRequest,
  press,
  tabs,
  tabRequestId,
  toast,
  tr,
  userSettings,
  type Json,
  type World,
} from '../harness';
import { find, gone, settle, trCode } from './helpers';

type Binding = { key: string; code: string | null; mod_key: boolean; alt: boolean; shift: boolean };

const MOD_SHIFT_P: Binding = { key: 'p', code: 'KeyP', mod_key: true, alt: false, shift: true };

let editor: { unmount(): void } | null = null;

async function openEditor(): Promise<HTMLElement> {
  editor = render(SettingsScreen, { section: 'shortcuts' });
  return find('shortcut-editor');
}

function shortcutRow(id: string): HTMLElement {
  const el = byTestId('shortcut-row').find((r) => r.dataset.command === id);
  if (!el) throw new Error(`no shortcut-row for ${id}`);
  return el;
}

async function closeEditor() {
  editor?.unmount();
  editor = null;
  await gone('shortcut-editor');
}

/** Clicks Record in `id`'s row, then presses the combo on the focused element. */
async function record(id: string, key: string, mods: { mod?: boolean; alt?: boolean; shift?: boolean; code?: string } = {}) {
  await fireEvent.click(one('shortcut-record', shortcutRow(id))!);
  await settle();
  press(key, mods);
  await settle();
}

async function paletteOpens(): Promise<boolean> {
  await settle(30);
  const open = one('palette') !== null;
  if (open) {
    press('Escape', {}, one('palette-input') ?? undefined);
    await gone('palette');
  }
  return open;
}

describe('shortcut editor', () => {
  it('lists one row per bound command showing its current combo with standard aria-keyshortcuts', async () => {
    await bootWorkspace();
    await openEditor();
    const bound = [...effectiveBindings({}).entries()].filter(([, b]) => b.length > 0);
    expect(bound.length).toBeGreaterThan(0);
    for (const [id, bindings] of bound) {
      const r = shortcutRow(id);
      const shown = Array.from(r.querySelectorAll('[aria-keyshortcuts]')).map((e) => e.getAttribute('aria-keyshortcuts'));
      for (const b of bindings) expect(shown).toContain(ariaKeyshortcuts(b));
    }
    const palette = effectiveBindings({}).get('palette')!;
    expect(ariaKeyshortcuts(palette[0])).toBe(MAC ? 'Meta+K' : 'Control+K');
    expect(ariaKeyshortcuts(MOD_SHIFT_P)).toBe(MAC ? 'Meta+Shift+P' : 'Control+Shift+P');
  });

  it('recording a new combo saves it and the palette follows the new combo only', async () => {
    await bootWorkspace();
    await openEditor();
    await record('palette', 'P', { mod: true, shift: true, code: 'KeyP' });
    await waitFor(() => expect(lastCall('settings_set')?.settings.shortcuts?.palette).toEqual([MOD_SHIFT_P]));
    await closeEditor();

    press('P', { mod: true, shift: true, code: 'KeyP' });
    expect(await paletteOpens()).toBe(true);
    press('k', { mod: true, code: 'KeyK' });
    expect(await paletteOpens()).toBe(false);
  });

  it('disabling stores an empty list and reset removes the entry, restoring the default', async () => {
    await bootWorkspace();
    await openEditor();
    await fireEvent.click(one('shortcut-disable', shortcutRow('palette'))!);
    await waitFor(() => expect(lastCall('settings_set')?.settings.shortcuts?.palette).toEqual([]));
    await closeEditor();
    press('k', { mod: true, code: 'KeyK' });
    expect(await paletteOpens()).toBe(false);

    await openEditor();
    await fireEvent.click(one('shortcut-reset', shortcutRow('palette'))!);
    await waitFor(() => expect('palette' in (lastCall('settings_set')?.settings.shortcuts ?? {})).toBe(false));
    await closeEditor();
    press('k', { mod: true, code: 'KeyK' });
    expect(await paletteOpens()).toBe(true);
  });

  it('a combo already bound to another command is refused with a translated conflict', async () => {
    await bootWorkspace();
    await openEditor();
    const saves = callCount('settings_set');
    const combo: Binding = { key: 'k', code: 'KeyK', mod_key: true, alt: false, shift: false };
    const problem = validateBinding('send', combo, {});
    expect(problem?.code).toBe('settings.shortcut_conflict');
    await record('send', 'k', { mod: true, code: 'KeyK' });
    await waitFor(() => expect(one('shortcut-error')?.textContent).toContain(trCode('en', problem!.code, problem!.args)));
    expect(Object.keys(problem!.args).sort()).toEqual(['command', 'other']);
    expect(callCount('settings_set')).toBe(saves);
  });

  it.each([
    ['a modifier alone', 'Shift', { shift: true, code: 'ShiftLeft' }, { key: 'Shift', code: 'ShiftLeft', mod_key: false, alt: false, shift: true }],
    ['a printable key without Mod or Alt', 'a', { code: 'KeyA' }, { key: 'a', code: 'KeyA', mod_key: false, alt: false, shift: false }],
    ['Escape', 'Escape', { code: 'Escape' }, { key: 'Escape', code: 'Escape', mod_key: false, alt: false, shift: false }],
    ['Tab', 'Tab', { code: 'Tab' }, { key: 'Tab', code: 'Tab', mod_key: false, alt: false, shift: false }],
  ] as const)('%s is refused as an invalid shortcut', async (_name, key, mods, binding) => {
    await bootWorkspace();
    await openEditor();
    const saves = callCount('settings_set');
    const problem = validateBinding('send', binding, {});
    expect(problem?.code).toBe('settings.shortcut_invalid');
    expect(Object.keys(problem!.args)).toEqual(['command']);
    await record('send', key, mods);
    // A lone modifier is only refused once released: its keydown may still start a combination.
    if (key === 'Shift') await fireEvent.keyUp(document.activeElement ?? document.body, { key, code: mods.code, bubbles: true });
    await waitFor(() => expect(one('shortcut-error')?.textContent).toContain(trCode('en', problem!.code, problem!.args)));
    expect(callCount('settings_set')).toBe(saves);
  });
});

describe('shortcut dispatch', () => {
  it('Mod+9 activates the last tab through a single handler', async () => {
    await bootWorkspace();
    for (const id of [ID.login, ID.list, ID.stats]) await openRequest(id, true);
    await fireEvent.click(tabs()[0]);
    const spy = vi.spyOn(tabStore, 'activate');
    press('9', { mod: true, code: 'Digit9' });
    await waitFor(() => {
      const active = tabs().find((t) => t.hasAttribute('data-active'));
      expect(active && tabRequestId(active)).toBe(ID.stats);
    });
    await settle();
    expect(spy).toHaveBeenCalledTimes(1);
    spy.mockRestore();
  });

  it('nothing runs while composing text, and inside inputs only Mod combos run', async () => {
    const f2: Binding = { key: 'F2', code: 'F2', mod_key: false, alt: false, shift: false };
    await bootWorkspace({ settings: userSettings({ shortcuts: { palette: [f2] } }) });
    await openRequest(ID.list, true);

    fireEvent.keyDown(document.body, { key: 'Enter', code: 'Enter', ctrlKey: !MAC, metaKey: MAC, isComposing: true, bubbles: true });
    await settle();
    expect(callCount('request_send')).toBe(0);

    const url = await find('url-input');
    url.focus();
    press('F2', { code: 'F2' }, url);
    expect(await paletteOpens()).toBe(false);
    press('Enter', { mod: true, code: 'Enter' }, url);
    await waitFor(() => expect(callCount('request_send')).toBe(1));

    (document.activeElement as HTMLElement | null)?.blur();
    press('F2', { code: 'F2' }, document.body);
    expect(await paletteOpens()).toBe(true);
  });
});

describe('settings shared across windows', () => {
  it('a stale write is rebased on the latest snapshot so both changes survive', async () => {
    const box: { w?: World } = {};
    let raced = false;
    const booted = await bootWorkspace({
      handlers: {
        settings_set: (a: Json) => {
          const w = box.w!;
          if (!raced) {
            raced = true;
            w.settings = { ...w.settings, theme: 'Dark' };
            w.revision += 1;
            throw errorInfo('settings.stale_revision');
          }
          if (arg(a, 'expected_revision') !== w.revision) throw errorInfo('settings.stale_revision');
          w.settings = a.settings;
          w.revision += 1;
          return { settings: w.settings, revision: w.revision };
        },
      },
    });
    box.w = booted.world;
    await openEditor();
    await fireEvent.click(one('shortcut-disable', shortcutRow('palette'))!);
    await waitFor(() => expect(callCount('settings_set')).toBe(2));
    expect(booted.world.settings.theme).toBe('Dark');
    expect(booted.world.settings.shortcuts.palette).toEqual([]);
    expect(arg(lastCall('settings_set'), 'expected_revision')).toBe(1);
  });

  it('gives up after three rebases and reports the stale revision', async () => {
    await bootWorkspace({
      handlers: {
        settings_set: () => {
          throw errorInfo('settings.stale_revision');
        },
      },
    });
    await openEditor();
    await fireEvent.click(one('shortcut-disable', shortcutRow('palette'))!);
    await toast('settings.stale_revision');
    await settle(50);
    expect(callCount('settings_set')).toBeLessThanOrEqual(4);
    expect(callCount('settings_set')).toBeGreaterThan(1);
  });

  it('a settings change from another window applies theme, language and shortcuts at once', async () => {
    const booted = await bootWorkspace();
    const next = {
      settings: userSettings({ theme: 'Dark', language: 'vi', shortcuts: { palette: [] } }),
      revision: booted.world.revision + 5,
    };
    await emitEvent('settings://changed', next);
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('dark'));
    await waitFor(() => expect(one('tabbar')?.getAttribute('aria-label')).toBe(tr('vi', 'tabs-label')));
    press('k', { mod: true, code: 'KeyK' });
    expect(await paletteOpens()).toBe(false);
    expect(callCount('app_info')).toBe(1);
  });
});
