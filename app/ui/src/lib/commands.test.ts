import { cleanup, render, waitFor } from '@testing-library/svelte';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { COMMAND_IDS, commandList, defineCommands, executeCommand, type CommandId } from './commands';
import Toasts from './components/common/Toasts.svelte';
import { setLang, t, tCode } from './i18n';
import { toasts } from './stores/toasts';

// Raw Fluent sources per language, to prove a key exists in that language itself (t() falls back to en).
const ftl = import.meta.glob('../../../../locales/*/*.ftl', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;
function hasKey(language: string, key: string): boolean {
  const line = new RegExp(`^${key.replace(/[-]/g, '\\-')}\\s*=\\s*\\S`, 'm');
  return Object.entries(ftl).some(([path, text]) => path.split('/').at(-2) === language && line.test(text));
}

const EXPECTED_IDS = [
  'send',
  'save',
  'new-request',
  'close-tab',
  'focus-url',
  'cancel',
  'cheatsheet',
  'toggle-orientation',
  'toggle-sidebar',
  'tab-1',
  'tab-2',
  'tab-3',
  'tab-4',
  'tab-5',
  'tab-6',
  'tab-7',
  'tab-8',
  'tab-9',
  'palette',
  'theme-light',
  'theme-dark',
  'theme-system',
  'open-settings',
  'edit-shortcuts',
  'toggle-console',
  'open-window',
  'detach-tab',
  'open-beside',
  'collection-docs',
  'compare-previous',
  'env-switch',
];

/** Every IPC command invoked since the last `trackIpc()`. */
let ipc: string[] = [];
function trackIpc() {
  ipc = [];
  mockIPC((cmd) => {
    ipc.push(cmd);
    return null;
  });
}

function deferred() {
  let resolve!: () => void;
  const promise = new Promise<void>((r) => (resolve = r));
  return { promise, resolve };
}

beforeEach(() => {
  defineCommands({});
  trackIpc();
});

afterEach(() => {
  cleanup();
  toasts.clear();
  setLang('en');
  clearMocks();
});

describe('ac02_b catalog', () => {
  it('ac02_b_command_ids_are_exactly_the_catalog', () => {
    expect([...COMMAND_IDS].sort()).toEqual([...EXPECTED_IDS].sort());
    expect(new Set(COMMAND_IDS).size).toBe(COMMAND_IDS.length);
  });

  it('ac02_b_command_list_has_every_id_once', () => {
    const ids = commandList().map((c) => c.id);
    expect([...ids].sort()).toEqual([...EXPECTED_IDS].sort());
  });

  it('ac02_b_label_key_is_palette_cmd_id_in_en_and_vi', () => {
    for (const command of commandList()) {
      expect(command.labelKey).toBe(`palette-cmd-${command.id}`);
      expect(hasKey('en', command.labelKey), `en ${command.labelKey}`).toBe(true);
      expect(hasKey('vi', command.labelKey), `vi ${command.labelKey}`).toBe(true);
    }
  });

  it('ac02_b_define_commands_wires_handlers_executed_by_id', async () => {
    const run = vi.fn();
    defineCommands({ 'toggle-sidebar': { run } });
    await executeCommand('toggle-sidebar');
    expect(run).toHaveBeenCalledTimes(1);
  });
});

describe('AC-04.c env-switch follows its handler', () => {
  it('env_switch_is_enabled_and_runs_when_the_app_handler_allows_it', async () => {
    const run = vi.fn();
    defineCommands({ 'env-switch': { run } });
    const env = commandList().find((c) => c.id === 'env-switch')!;
    expect(env.available()).toEqual({ enabled: true });
    await executeCommand('env-switch');
    expect(run).toHaveBeenCalledTimes(1);
  });

  it('env_switch_disabled_by_its_handler_does_not_run', async () => {
    const run = vi.fn();
    defineCommands({ 'env-switch': { run, available: () => ({ enabled: false, reasonKey: 'app-cmd-no-workspace' }) } });
    const env = commandList().find((c) => c.id === 'env-switch')!;
    expect(env.available()).toEqual({ enabled: false, reasonKey: 'app-cmd-no-workspace' });
    expect(hasKey('en', 'app-cmd-no-workspace')).toBe(true);
    expect(hasKey('vi', 'app-cmd-no-workspace')).toBe(true);
    await executeCommand('env-switch');
    expect(run).not.toHaveBeenCalled();
    expect(ipc).toEqual([]);
  });
});

describe('ac02_f running guard and errors', () => {
  it('ac02_f_async_command_running_is_not_started_again', async () => {
    const gate = deferred();
    const run = vi.fn(() => gate.promise);
    defineCommands({ save: { run } });
    const first = executeCommand('save');
    const second = executeCommand('save');
    expect(run).toHaveBeenCalledTimes(1);
    gate.resolve();
    await Promise.all([first, second]);
    expect(run).toHaveBeenCalledTimes(1);
    // Finished: the command runs again.
    await executeCommand('save');
    expect(run).toHaveBeenCalledTimes(2);
  });

  it('ac02_f_running_guard_is_per_command', async () => {
    const gate = deferred();
    const save = vi.fn(() => gate.promise);
    const sidebar = vi.fn();
    defineCommands({ save: { run: save }, 'toggle-sidebar': { run: sidebar } });
    const pending = executeCommand('save');
    await executeCommand('toggle-sidebar');
    expect(sidebar).toHaveBeenCalledTimes(1);
    gate.resolve();
    await pending;
  });

  it('ac02_f_rejected_code_becomes_tcode_toast', async () => {
    render(Toasts);
    defineCommands({ save: { run: () => Promise.reject({ code: 'workspace.read_only' }) } });
    await executeCommand('save').catch(() => {});
    const toast = await waitFor(() => {
      const el = document.querySelector('[data-testid="toast"]');
      expect(el).not.toBeNull();
      return el!;
    });
    expect(toast.textContent).toContain(tCode('workspace.read_only'));
  });

  it('ac02_f_thrown_code_becomes_tcode_toast', async () => {
    render(Toasts);
    defineCommands({
      save: {
        run: () => {
          throw { code: 'workspace.read_only' };
        },
      },
    });
    await executeCommand('save').catch(() => {});
    const toast = await waitFor(() => {
      const el = document.querySelector('[data-testid="toast"]');
      expect(el).not.toBeNull();
      return el!;
    });
    expect(toast.textContent).toContain(tCode('workspace.read_only'));
  });

  it('ac02_f_failed_command_can_run_again', async () => {
    const run = vi.fn(() => Promise.reject({ code: 'workspace.read_only' }));
    defineCommands({ save: { run } });
    await executeCommand('save').catch(() => {});
    await executeCommand('save').catch(() => {});
    expect(run).toHaveBeenCalledTimes(2);
  });
});

describe('ac02_g unavailable command', () => {
  it('ac02_g_disabled_command_does_not_run_or_call_ipc', async () => {
    const run = vi.fn();
    defineCommands({ send: { run, available: () => ({ enabled: false, reasonKey: 'palette-test-no-tab' }) } });
    const send = commandList().find((c) => c.id === 'send')!;
    expect(send.available()).toEqual({ enabled: false, reasonKey: 'palette-test-no-tab' });
    await executeCommand('send').catch(() => {});
    expect(run).not.toHaveBeenCalled();
    expect(ipc).toEqual([]);
  });

  it('ac02_g_availability_is_read_at_execution_time', async () => {
    let enabled = false;
    const run = vi.fn();
    defineCommands({ send: { run, available: () => ({ enabled }) } });
    await executeCommand('send').catch(() => {});
    expect(run).not.toHaveBeenCalled();
    enabled = true;
    await executeCommand('send');
    expect(run).toHaveBeenCalledTimes(1);
  });
});

// Type-level: CommandId covers the catalog literals.
const _typed: CommandId[] = ['tab-9', 'env-switch', 'palette'];
void _typed;
