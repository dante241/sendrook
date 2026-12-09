// The native menu seen from the UI: `menu://command` runs the command (AC-12.b), the effective
// bindings go to `menu_set_bindings` at start and on every settings change (AC-12.c), and Edit › Undo
// runs the status message Undo or else undoes the text in the focused field (AC-12.e).

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, emitEvent, mockCommands, setWindowLabel } from '../test/ipc-mock';
import { defineCommands } from './commands';
import { startMenuBridge } from './menu-bridge';
import { notify } from './stores/notify';
import { settings } from './stores/settings';

type Sent = { command: string; accelerator: string | null };

function mockMac(mac: boolean) {
  vi.spyOn(navigator, 'platform', 'get').mockReturnValue(mac ? 'MacIntel' : 'Win32');
  vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue(
    mac ? 'Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)' : 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)',
  );
}

const flush = () => new Promise((r) => setTimeout(r, 0));

function snapshot(revision: number, shortcuts: Record<string, unknown[]> = {}) {
  return { revision, settings: { language: 'en', shortcuts } };
}

/** `accelerator` the last `menu_set_bindings` call gave `command` (null = none or not sent). */
function sentAccelerator(command: string): string | null {
  const all = calls('menu_set_bindings');
  expect(all.length).toBeGreaterThan(0);
  const last = all.at(-1) as { bindings: Sent[] };
  return last.bindings.find((b) => b.command === command)?.accelerator ?? null;
}

let stop: (() => void) | null = null;

beforeEach(() => {
  mockMac(false);
  mockCommands({
    settings_get: () => snapshot(1),
    menu_set_bindings: () => null,
  });
  setWindowLabel('main');
  settings.reset();
  notify.clear();
  defineCommands({});
});

afterEach(() => {
  stop?.();
  stop = null;
  settings.reset();
  notify.clear();
  document.body.innerHTML = '';
  vi.restoreAllMocks();
});

describe('ac12_b menu command', () => {
  it('ac12_b_menu_event_runs_the_command_once', async () => {
    const run = vi.fn();
    defineCommands({ duplicate: { run } });
    stop = await startMenuBridge();
    await emitEvent('menu://command', { command: 'duplicate' }, 'main');
    await flush();
    expect(run).toHaveBeenCalledTimes(1);
  });

  it('ac12_b_stopped_bridge_runs_nothing', async () => {
    const run = vi.fn();
    defineCommands({ duplicate: { run } });
    const off = await startMenuBridge();
    off();
    await emitEvent('menu://command', { command: 'duplicate' }, 'main');
    await flush();
    expect(run).not.toHaveBeenCalled();
  });
});

describe('ac12_c bindings sent to the menu', () => {
  it('ac12_c_start_sends_the_effective_bindings', async () => {
    mockMac(true);
    stop = await startMenuBridge();
    await flush();
    expect(sentAccelerator('duplicate')).toBe('CmdOrCtrl+D');
  });

  it('ac12_c_ctrl_binding_becomes_a_ctrl_accelerator', async () => {
    mockMac(true);
    mockCommands({
      settings_get: () => snapshot(1, { 'toggle-environments': [{ key: 'e', code: 'KeyE', mod_key: false, alt: false, shift: false, ctrl: true }] }),
      menu_set_bindings: () => null,
    });
    stop = await startMenuBridge();
    await settings.load(null);
    await flush();
    expect(sentAccelerator('toggle-environments')).toBe('Ctrl+E');
  });

  it('ac12_c_settings_change_sends_the_new_bindings', async () => {
    stop = await startMenuBridge();
    await settings.load(null);
    await flush();
    expect(sentAccelerator('duplicate')).toBe('CmdOrCtrl+D');
    await emitEvent('settings://changed', snapshot(2, { duplicate: [] }));
    await flush();
    expect(sentAccelerator('duplicate')).toBeNull();
    await emitEvent(
      'settings://changed',
      snapshot(3, { duplicate: [{ key: 'u', code: 'KeyU', mod_key: true, alt: false, shift: false }] }),
    );
    await flush();
    expect(sentAccelerator('duplicate')).toBe('CmdOrCtrl+U');
  });
});

describe('ac12_e undo', () => {
  /** A focused text field the user typed `typed` into, one input event per character. */
  function typedField(typed: string) {
    const input = document.createElement('input');
    document.body.append(input);
    input.focus();
    for (const ch of typed) {
      input.value += ch;
      input.dispatchEvent(new Event('input', { bubbles: true }));
    }
    return input;
  }

  async function menuUndo() {
    await emitEvent('menu://command', { command: 'undo' }, 'main');
    await flush();
  }

  it('ac12_e_undo_runs_the_status_message_undo', async () => {
    const undo = vi.fn(async () => {});
    notify.status('notify-test', {}, { undo });
    stop = await startMenuBridge();
    await menuUndo();
    expect(undo).toHaveBeenCalledTimes(1);
  });

  it('ac12_e_status_message_undo_wins_over_a_focused_field', async () => {
    const undo = vi.fn(async () => {});
    notify.status('notify-test', {}, { undo });
    const input = typedField('ab');
    stop = await startMenuBridge();
    await menuUndo();
    expect(undo).toHaveBeenCalledTimes(1);
    expect(input.value).toBe('ab');
  });

  it('ac12_e_undo_without_a_status_undo_undoes_the_field_text', async () => {
    const input = typedField('ab');
    stop = await startMenuBridge();
    await menuUndo();
    expect(input.value).toBe('a');
  });
});
