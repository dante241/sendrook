// The native menu seen from the UI: `menu://command` runs the command (AC-12.b), the effective
// bindings go to `menu_set_bindings` at start and on every settings change (AC-12.c), and Edit › Undo
// runs the status message Undo or else undoes the text in the focused field (AC-12.e).
// `run-collection` gets ⇧⌘R in the menu (AC-17.d). The Runner window's bridge (`startRunnerMenuBridge`):
// request commands are ignored (AC-27.a), app commands go to the main window through
// `window_run_command`, ⌘W (`close-tab`) closes the Runner through `window_close` (AC-27.b); it only
// listens to `menu://command` and never sends bindings. The API Design window's bridge
// (`startApiDesignMenuBridge`, AC-25.d, AC-25.f): `save` flushes the editor registered in the shared
// store, `undo` / `redo` run the editor's own, `close-tab` closes the window, app commands go to the
// main window like the Runner's. The Git window's bridge (`startGitMenuBridge`, AC-26.a): `close-tab`
// closes the window, app commands go to the main window, request commands do nothing there.

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, emitEvent, mockCommands, setWindowLabel } from '../test/ipc-mock';
import { defineCommands } from './commands';
import { startApiDesignMenuBridge, startExtensionsMenuBridge, startGitMenuBridge, startMenuBridge, startRunnerMenuBridge } from './menu-bridge';
import { registerEditor } from './stores/apidesign';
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

describe('ac17_d run-collection in the main menu', () => {
  it('ac17_d_main_bridge_sends_shift_mod_r_for_run_collection', async () => {
    mockMac(true);
    stop = await startMenuBridge();
    await flush();
    expect(sentAccelerator('run-collection')).toBe('CmdOrCtrl+Shift+R');
  });
});

describe('runner window menu bridge', () => {
  const RUNNER = 'runner-01HXMENURUN000000000000W1';
  /** Every app command invoked after the bridge started (event-plugin traffic excluded). */
  let invoked: string[] = [];
  const local = {
    send: vi.fn(),
    save: vi.fn(),
    duplicate: vi.fn(),
    'new-request': vi.fn(),
    'run-collection': vi.fn(),
  };

  async function menu(command: string) {
    await emitEvent('menu://command', { command }, RUNNER);
    await flush();
  }

  beforeEach(async () => {
    mockCommands({
      settings_get: () => snapshot(1),
      menu_set_bindings: () => null,
      window_run_command: () => null,
      window_close: () => null,
    });
    setWindowLabel(RUNNER);
    for (const f of Object.values(local)) f.mockReset();
    defineCommands(Object.fromEntries(Object.entries(local).map(([id, run]) => [id, { run }])));
    const internals = (window as any).__TAURI_INTERNALS__;
    const invoke = internals.invoke;
    internals.invoke = (cmd: string, ...rest: unknown[]) => {
      if (!cmd.startsWith('plugin:')) invoked.push(cmd);
      return invoke(cmd, ...rest);
    };
    stop = await startRunnerMenuBridge();
    await flush();
    invoked = [];
  });

  it('ac27_a_request_commands_are_ignored', async () => {
    for (const command of ['send', 'save', 'duplicate']) await menu(command);
    expect(invoked).toEqual([]);
    expect(local.send).not.toHaveBeenCalled();
    expect(local.save).not.toHaveBeenCalled();
    expect(local.duplicate).not.toHaveBeenCalled();
  });

  it('ac27_a_run_collection_in_the_runner_is_ignored', async () => {
    await menu('run-collection');
    expect(invoked).toEqual([]);
    expect(local['run-collection']).not.toHaveBeenCalled();
  });

  it('ac27_b_app_commands_go_to_the_main_window', async () => {
    await menu('new-request');
    await menu('open-settings');
    expect(calls('window_run_command')).toEqual([{ command: 'new-request' }, { command: 'open-settings' }]);
    expect(local['new-request']).not.toHaveBeenCalled();
  });

  it('ac27_b_close_tab_closes_the_runner', async () => {
    await menu('close-tab');
    expect(calls('window_close')).toHaveLength(1);
    expect(calls('window_run_command')).toEqual([]);
  });

  it('ac27_b_runner_never_sends_menu_bindings', async () => {
    await settings.load(null);
    await emitEvent('settings://changed', snapshot(2, { duplicate: [] }));
    await flush();
    expect(calls('menu_set_bindings')).toEqual([]);
  });

  it('ac27_b_stopped_runner_bridge_forwards_nothing', async () => {
    stop?.();
    stop = null;
    await menu('new-request');
    expect(calls('window_run_command')).toEqual([]);
  });
});

describe('api design window menu bridge', () => {
  const APIDESIGN = 'apidesign-01HXMENUAPIDESIGN00000000W1';
  const editor = { flush: vi.fn(async () => {}), undo: vi.fn(), redo: vi.fn() };
  const local = { save: vi.fn(), send: vi.fn(), 'new-request': vi.fn() };
  let unregister: (() => void) | null = null;

  async function menu(command: string) {
    await emitEvent('menu://command', { command }, APIDESIGN);
    await flush();
  }

  beforeEach(async () => {
    mockCommands({
      settings_get: () => snapshot(1),
      menu_set_bindings: () => null,
      window_run_command: () => null,
      window_close: () => null,
    });
    setWindowLabel(APIDESIGN);
    for (const f of [...Object.values(editor), ...Object.values(local)]) f.mockClear();
    defineCommands(Object.fromEntries(Object.entries(local).map(([id, run]) => [id, { run }])));
    unregister = registerEditor(editor);
    stop = await startApiDesignMenuBridge();
    await flush();
  });

  afterEach(() => {
    unregister?.();
    unregister = null;
  });

  it('ac25_d_save_flushes_the_registered_editor', async () => {
    await menu('save');
    expect(editor.flush).toHaveBeenCalledTimes(1);
    expect(local.save).not.toHaveBeenCalled();
  });

  it('ac25_f_undo_and_redo_run_the_editor_history', async () => {
    await menu('undo');
    expect(editor.undo).toHaveBeenCalledTimes(1);
    await menu('redo');
    expect(editor.redo).toHaveBeenCalledTimes(1);
  });

  it('ac25_f_close_tab_closes_the_window', async () => {
    await menu('close-tab');
    expect(calls('window_close')).toHaveLength(1);
    expect(calls('window_run_command')).toEqual([]);
  });

  it('ac25_f_app_commands_go_to_the_main_window_and_request_commands_are_ignored', async () => {
    await menu('new-request');
    await menu('send');
    expect(calls('window_run_command')).toEqual([{ command: 'new-request' }]);
    expect(local['new-request']).not.toHaveBeenCalled();
    expect(local.send).not.toHaveBeenCalled();
  });

  it('ac25_f_never_sends_menu_bindings_and_stops_when_asked', async () => {
    await settings.load(null);
    await flush();
    expect(calls('menu_set_bindings')).toEqual([]);
    stop?.();
    stop = null;
    await menu('save');
    expect(editor.flush).not.toHaveBeenCalled();
  });
});

describe('git window menu bridge', () => {
  const GIT = 'git-01HXMENUGIT00000000000000W1';
  const local = { save: vi.fn(), send: vi.fn(), 'open-settings': vi.fn() };

  async function menu(command: string) {
    await emitEvent('menu://command', { command }, GIT);
    await flush();
  }

  beforeEach(async () => {
    mockCommands({
      settings_get: () => snapshot(1),
      menu_set_bindings: () => null,
      window_run_command: () => null,
      window_close: () => null,
    });
    setWindowLabel(GIT);
    for (const f of Object.values(local)) f.mockClear();
    defineCommands(Object.fromEntries(Object.entries(local).map(([id, run]) => [id, { run }])));
    stop = await startGitMenuBridge();
    await flush();
  });

  it('ac26_a_close_tab_closes_the_window', async () => {
    await menu('close-tab');
    expect(calls('window_close')).toHaveLength(1);
    expect(calls('window_run_command')).toEqual([]);
  });

  it('ac26_a_app_commands_go_to_the_main_window_and_request_commands_are_ignored', async () => {
    await menu('open-settings');
    await menu('save');
    await menu('send');
    expect(calls('window_run_command')).toEqual([{ command: 'open-settings' }]);
    expect(Object.values(local).every((f) => f.mock.calls.length === 0)).toBe(true);
  });

  it('ac26_a_never_sends_menu_bindings_and_stops_when_asked', async () => {
    await settings.load(null);
    await flush();
    expect(calls('menu_set_bindings')).toEqual([]);
    stop?.();
    stop = null;
    await menu('close-tab');
    expect(calls('window_close')).toEqual([]);
  });
});

describe('extensions window menu bridge', () => {
  const local = { save: vi.fn(), send: vi.fn() };

  async function menu(command: string) {
    await emitEvent('menu://command', { command }, 'extensions');
    await flush();
  }

  beforeEach(async () => {
    mockCommands({ window_run_command: () => null, window_close: () => null });
    setWindowLabel('extensions');
    for (const f of Object.values(local)) f.mockClear();
    defineCommands(Object.fromEntries(Object.entries(local).map(([id, run]) => [id, { run }])));
    stop = await startExtensionsMenuBridge();
    await flush();
  });

  it('closes on close-tab, hands app commands to the main window, undoes text and ignores request commands', async () => {
    const exec = vi.spyOn(document, 'execCommand').mockReturnValue(true);
    await menu('close-tab');
    await menu('new-request');
    await menu('save');
    await menu('redo');
    expect(calls('window_close')).toHaveLength(1);
    expect(calls('window_run_command')).toEqual([{ command: 'new-request' }]);
    expect(Object.values(local).every((f) => f.mock.calls.length === 0)).toBe(true);
    expect(exec).toHaveBeenCalledWith('redo');
    exec.mockRestore();
  });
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
