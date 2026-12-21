import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ID,
  boot,
  bootWorkspace,
  callCount,
  defaultRequests,
  lastCall,
  one,
  openRequest,
  row,
  treeOf,
  userSettings,
} from '../../tests/acceptance/harness';
import {
  COMMAND_IDS,
  availability,
  commandList,
  defineCommands,
  effectiveBindings,
  executeCommand,
  registerCommands,
  type CommandId,
} from './commands';
import ErrorCard from './ui/ErrorCard.svelte';
import { setLang, t, tCode } from './i18n';
import { notify } from './stores/notify';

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
  'new-request-graphql',
  'new-request-websocket',
  'new-request-sse',
  'new-request-grpc',
  'new-request-mcp',
  'new-request-socketio',
  'new-request-mqtt',
  'new-request-soap',
  'close-tab',
  'focus-url',
  'cancel',
  'cheatsheet',
  'toggle-orientation',
  'toggle-sidebar',
  'toggle-inspector',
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
  'cookies-open',
  'import-open',
  'request-code',
  'undo',
  'duplicate',
  'copy-curl',
  'save-example',
  'toggle-environments',
  'toggle-history',
  'expand-all',
  'collapse-all',
  'new-workspace',
  'open-folder',
  'open-workspaces',
  'run-collection',
  'load-test',
  'monitors',
  'api-design',
  'git-open',
  'extensions-open',
  'template-save',
  'snippet-save-body',
  'snippet-insert',
  'toggle-assistant',
  'update-check',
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
  notify.clear();
  setLang('en');
  clearMocks();
});

// AC-08.a-c: `load-test` "Load Test…" and `monitors` "Monitors…" in the palette, without a default shortcut,
// open the load test window on the selected node itself (a request → that request, a folder or collection →
// itself, nothing → the first collection); a workspace without a collection leaves both disabled, no IPC.
describe('ac08 load test and monitors commands', () => {
  const LOADTEST = 'loadtest-01HXLOADCMD00000000000000W1';
  const EMPTY_TREE = { root: '/w', name: 'Demo WS', read_only: false, nodes: [] };

  /** Selects `rowId` in the sidebar (none when null), runs `id`, returns the `window_open_load_test` args. */
  async function openFrom(id: 'load-test' | 'monitors', rowId: string | null) {
    await bootWorkspace({ handlers: { window_open_load_test: () => LOADTEST } });
    await executeCommand('expand-all');
    if (rowId) await fireEvent.click(await row(rowId));
    await waitFor(() => expect(availability(id).enabled).toBe(true), { timeout: 3000 });
    await executeCommand(id);
    await waitFor(() => expect(callCount('window_open_load_test')).toBe(1));
    return lastCall('window_open_load_test');
  }

  afterEach(async () => {
    cleanup();
    await new Promise((r) => setTimeout(r, 50));
  });

  it('ac08_a_in_the_palette_with_labels_and_no_default_shortcut', () => {
    const ids = commandList().map((c) => c.id);
    expect(ids).toContain('load-test');
    expect(ids).toContain('monitors');
    expect(t('palette-cmd-load-test')).toBe('Load Test…');
    expect(t('palette-cmd-monitors')).toBe('Monitors…');
    for (const key of ['palette-cmd-load-test', 'palette-cmd-monitors']) {
      expect(hasKey('en', key), `en ${key}`).toBe(true);
      expect(hasKey('vi', key), `vi ${key}`).toBe(true);
    }
    expect(effectiveBindings({}).get('load-test') ?? []).toEqual([]);
    expect(effectiveBindings({}).get('monitors') ?? []).toEqual([]);
  });

  it('ac08_b_selected_request_opens_load_on_that_request', async () => {
    expect(await openFrom('load-test', ID.list)).toEqual({
      open: { target: { kind: 'item', id: ID.list }, section: 'load', monitor_id: null, run_id: null },
    });
  });

  it('ac08_b_monitors_opens_the_monitors_section', async () => {
    expect(await openFrom('monitors', ID.list)).toEqual({
      open: { target: { kind: 'item', id: ID.list }, section: 'monitors', monitor_id: null, run_id: null },
    });
  });

  it('ac08_b_selected_folder_and_collection_target_themselves', async () => {
    expect((await openFrom('load-test', ID.auth)).open.target).toEqual({ kind: 'item', id: ID.auth });
    expect((await openFrom('load-test', ID.admin)).open.target).toEqual({ kind: 'item', id: ID.admin });
  });

  it('ac08_c_nothing_selected_targets_the_first_collection', async () => {
    expect((await openFrom('load-test', null)).open.target).toEqual({ kind: 'item', id: ID.users });
  });

  it('ac08_c_workspace_without_a_collection_disables_both_and_calls_nothing', async () => {
    await bootWorkspace({
      handlers: { workspace_tree: () => EMPTY_TREE, window_open_load_test: () => LOADTEST },
    });
    await waitFor(() => expect(availability('expand-all').enabled).toBe(true), { timeout: 3000 });
    await waitFor(() => expect(callCount('workspace_tree')).toBeGreaterThan(0));
    await new Promise((r) => setTimeout(r, 50));
    const listed = commandList().filter((c) => c.id === 'load-test' || c.id === 'monitors');
    expect(listed.map((c) => c.id).sort()).toEqual(['load-test', 'monitors']);
    for (const c of listed) expect(c.available().enabled).toBe(false);
    expect(availability('load-test').enabled).toBe(false);
    expect(availability('monitors').enabled).toBe(false);
    await executeCommand('load-test');
    await executeCommand('monitors');
    await new Promise((r) => setTimeout(r, 50));
    expect(callCount('window_open_load_test')).toBe(0);
  });
});

// AC-23.f: `api-design` "API Design…" in the palette, without a default shortcut, opens the API Design
// window with no spec chosen.
describe('ac23_f api-design command', () => {
  const APIDESIGN = 'apidesign-01HXAPIDESIGNCMD000000000W1';

  afterEach(async () => {
    cleanup();
    await new Promise((r) => setTimeout(r, 50));
  });

  it('ac23_f_in_the_palette_with_its_label_and_no_default_shortcut', () => {
    expect(commandList().map((c) => c.id)).toContain('api-design');
    expect(t('palette-cmd-api-design')).toBe('API Design…');
    expect(hasKey('en', 'palette-cmd-api-design')).toBe(true);
    expect(hasKey('vi', 'palette-cmd-api-design')).toBe(true);
    expect(effectiveBindings({}).get('api-design')).toEqual([]);
  });

  it('ac23_f_runs_window_open_api_design_without_a_spec', async () => {
    await bootWorkspace({ handlers: { window_open_api_design: () => APIDESIGN } });
    await waitFor(() => expect(availability('api-design').enabled).toBe(true), { timeout: 3000 });
    await executeCommand('api-design');
    await waitFor(() => expect(callCount('window_open_api_design')).toBe(1));
    expect(lastCall('window_open_api_design')).toEqual({ open: { spec: null } });
  });
});

// AC-26.b: `git-open` "Open Git" (⌃⇧G) opens the Git window of the open workspace; without one it is
// disabled with a reason and calls nothing.
describe('ac26 git-open command', () => {
  const GIT = 'git-01HXGITOPENCMD00000000000W1';
  const NO_REPO = { available: true, repo: null, files: [], items: [] };

  afterEach(async () => {
    cleanup();
    await new Promise((r) => setTimeout(r, 50));
  });

  it('ac26_b_in_the_palette_with_its_label_and_ctrl_shift_g', () => {
    expect(commandList().map((c) => c.id)).toContain('git-open');
    expect(t('palette-cmd-git-open')).toBe('Open Git');
    expect(hasKey('vi', 'palette-cmd-git-open')).toBe(true);
    expect(effectiveBindings({}).get('git-open')).toEqual([{ key: 'g', code: 'KeyG', mod_key: false, alt: false, shift: true, ctrl: true }]);
  });

  it('ac26_b_runs_window_open_git_with_a_workspace', async () => {
    await bootWorkspace({ handlers: { git_status: () => NO_REPO, window_open_git: () => GIT } });
    await waitFor(() => expect(availability('git-open').enabled).toBe(true), { timeout: 3000 });
    await executeCommand('git-open');
    await waitFor(() => expect(callCount('window_open_git')).toBe(1));
  });

  it('ac26_b_is_disabled_with_a_reason_without_a_workspace', async () => {
    await boot({
      settings: userSettings({ recent_workspaces: [], onboarding_seen: true }),
      handlers: { git_status: () => NO_REPO, window_open_git: () => GIT },
    });
    await waitFor(() => expect(one('welcome')).not.toBeNull(), { timeout: 3000 });
    const state = availability('git-open');
    expect(state.enabled).toBe(false);
    expect(state.reasonKey).toBe('app-cmd-no-workspace');
    await executeCommand('git-open');
    expect(callCount('window_open_git')).toBe(0);
  });
});

// AC-17.a: `run-collection` "Run Collection…" ⇧⌘R in the palette opens the Runner on the selected node's
// container: a request → its folder or collection, a folder or collection → itself, nothing → the first
// collection. Default tree: Users → [Auth → [Đăng nhập, Logout, Refresh], List users, Delete]; Admin → [Stats].
describe('ac17_a run-collection command', () => {
  const RUNNER = 'runner-01HXRUNCMD00000000000000W1';

  /** Selects `rowId` in the sidebar (none when null), runs `run-collection`, returns the Runner target. */
  async function targetFrom(rowId: string | null) {
    await bootWorkspace({ handlers: { window_open_runner: () => RUNNER } });
    await executeCommand('expand-all');
    if (rowId) await fireEvent.click(await row(rowId));
    await waitFor(() => expect(availability('run-collection').enabled).toBe(true), { timeout: 3000 });
    await executeCommand('run-collection');
    await waitFor(() => expect(callCount('window_open_runner')).toBe(1));
    return lastCall('window_open_runner').target;
  }

  afterEach(async () => {
    cleanup();
    await new Promise((r) => setTimeout(r, 50));
  });

  it('ac17_a_in_the_palette_as_run_collection_with_shift_mod_r', () => {
    expect(commandList().find((c) => c.id === 'run-collection')?.labelKey).toBe('palette-cmd-run-collection');
    expect(t('palette-cmd-run-collection')).toBe('Run Collection…');
    const keys = effectiveBindings({}).get('run-collection') ?? [];
    const shiftModR = (b: (typeof keys)[number]) =>
      b.mod_key && b.shift && !b.alt && !b.ctrl && (b.code === 'KeyR' || b.key.toLowerCase() === 'r');
    expect(keys.some(shiftModR)).toBe(true);
  });

  it('ac17_a_request_in_a_folder_targets_the_folder', async () => {
    expect(await targetFrom(ID.login)).toEqual({ kind: 'item', id: ID.auth });
  });

  it('ac17_a_request_in_a_collection_targets_the_collection', async () => {
    expect(await targetFrom(ID.list)).toEqual({ kind: 'item', id: ID.users });
  });

  it('ac17_a_selected_folder_and_collection_target_themselves', async () => {
    expect(await targetFrom(ID.auth)).toEqual({ kind: 'item', id: ID.auth });
    expect(await targetFrom(ID.admin)).toEqual({ kind: 'item', id: ID.admin });
  });

  it('ac17_a_nothing_selected_targets_the_first_collection', async () => {
    expect(await targetFrom(null)).toEqual({ kind: 'item', id: ID.users });
  });
});

// AC-07.a / AC-07.h: `update-check` "Check for Updates…" is a catalog command labelled in en and vi; a
// window that registers no handler for it (any window but `main`) lists it in the palette disabled, and
// running it there does nothing and calls no IPC.
describe('ac07 update-check command', () => {
  it('ac07_a_update_check_is_in_the_catalog_with_en_vi_labels', () => {
    expect(COMMAND_IDS).toContain('update-check');
    const command = commandList().find((c) => c.id === 'update-check');
    expect(command?.labelKey).toBe('palette-cmd-update-check');
    for (const lang of ['en', 'vi']) {
      expect(hasKey(lang, 'palette-cmd-update-check'), `${lang} palette-cmd-update-check`).toBe(true);
      expect(hasKey(lang, 'shortcuts-cmd-update-check'), `${lang} shortcuts-cmd-update-check`).toBe(true);
    }
    expect(t('palette-cmd-update-check').trim()).not.toBe('');
    expect(t('palette-cmd-update-check')).not.toBe('palette-cmd-update-check');
  });

  it('ac07_h_without_a_handler_it_is_listed_disabled_and_runs_nothing', async () => {
    const command = commandList().find((c) => c.id === 'update-check');
    expect(command).toBeDefined();
    expect(command?.available().enabled).toBe(false);
    expect(availability('update-check').enabled).toBe(false);
    await executeCommand('update-check');
    expect(ipc).toEqual([]);
  });

  it('ac07_h_a_registered_handler_enables_and_runs_it', async () => {
    const run = vi.fn();
    const off = registerCommands({ 'update-check': { run } });
    expect(availability('update-check').enabled).toBe(true);
    await executeCommand('update-check');
    expect(run).toHaveBeenCalledTimes(1);
    off();
    expect(availability('update-check').enabled).toBe(false);
  });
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

const NEW_IDS = [
  'duplicate',
  'copy-curl',
  'save-example',
  'toggle-environments',
  'toggle-history',
  'expand-all',
  'collapse-all',
  'new-workspace',
  'open-folder',
  'open-workspaces',
] as const;

describe('menu and sidebar commands', () => {
  it('new_commands_without_handler_are_listed_disabled', () => {
    for (const id of NEW_IDS) {
      expect(availability(id), id).toEqual({ enabled: false });
      expect(commandList().find((c) => c.id === id)?.available(), id).toEqual({ enabled: false });
    }
  });

  it('register_commands_adds_handlers_over_define_commands', async () => {
    const defined = vi.fn();
    const registered = vi.fn();
    defineCommands({ 'toggle-sidebar': { run: defined } });
    const off = registerCommands({ duplicate: { run: registered } });
    expect(availability('duplicate').enabled).toBe(true);
    await executeCommand('duplicate');
    await executeCommand('toggle-sidebar');
    expect(registered).toHaveBeenCalledTimes(1);
    expect(defined).toHaveBeenCalledTimes(1);
    off();
    expect(availability('duplicate')).toEqual({ enabled: false });
  });

  it('register_commands_later_registration_wins_and_removal_restores', async () => {
    const defined = vi.fn();
    const first = vi.fn();
    const second = vi.fn();
    defineCommands({ duplicate: { run: defined } });
    const offFirst = registerCommands({ duplicate: { run: first } });
    const offSecond = registerCommands({ duplicate: { run: second } });
    await executeCommand('duplicate');
    expect(second).toHaveBeenCalledTimes(1);
    expect(first).not.toHaveBeenCalled();
    offSecond();
    await executeCommand('duplicate');
    expect(first).toHaveBeenCalledTimes(1);
    offFirst();
    await executeCommand('duplicate');
    expect(defined).toHaveBeenCalledTimes(1);
  });

  it('register_commands_availability_comes_from_the_registered_handler', async () => {
    const run = vi.fn();
    const off = registerCommands({
      'copy-curl': { run, available: () => ({ enabled: false, reasonKey: 'palette-test-no-tab' }) },
    });
    expect(availability('copy-curl')).toEqual({ enabled: false, reasonKey: 'palette-test-no-tab' });
    await executeCommand('copy-curl');
    expect(run).not.toHaveBeenCalled();
    off();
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
    render(ErrorCard);
    defineCommands({ save: { run: () => Promise.reject({ code: 'workspace.read_only' }) } });
    await executeCommand('save').catch(() => {});
    const toast = await waitFor(() => {
      const el = document.querySelector('[data-testid="error-card"]');
      expect(el).not.toBeNull();
      return el!;
    });
    expect(toast.textContent).toContain(tCode('workspace.read_only'));
  });

  it('ac02_f_thrown_code_becomes_tcode_toast', async () => {
    render(ErrorCard);
    defineCommands({
      save: {
        run: () => {
          throw { code: 'workspace.read_only' };
        },
      },
    });
    await executeCommand('save').catch(() => {});
    const toast = await waitFor(() => {
      const el = document.querySelector('[data-testid="error-card"]');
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

describe('ac16_a cookies-open command', () => {
  it('ac16_a_cookies_open_in_catalog_with_en_vi_label', () => {
    expect(COMMAND_IDS).toContain('cookies-open');
    const command = commandList().find((c) => c.id === 'cookies-open');
    expect(command).toBeDefined();
    expect(hasKey('en', 'palette-cmd-cookies-open')).toBe(true);
    expect(hasKey('vi', 'palette-cmd-cookies-open')).toBe(true);
  });

  it('ac16_a_cookies_open_runs_by_id_only_when_available', async () => {
    let enabled = false;
    const run = vi.fn();
    defineCommands({ 'cookies-open': { run, available: () => ({ enabled }) } });
    await executeCommand('cookies-open');
    expect(run).not.toHaveBeenCalled();
    enabled = true;
    await executeCommand('cookies-open');
    expect(run).toHaveBeenCalledTimes(1);
  });
});

// The real registry, as App installs it: cookies-open needs a workspace and opens the Cookies dialog.
describe('ac16_a app wiring', () => {
  const JAR = {
    revision: 1,
    cookies: [
      {
        domain: 'a.test',
        path: '/',
        name: 'sid',
        value: 'x',
        expires: null,
        secure: false,
        http_only: false,
        same_site: null,
        host_only: true,
        persistent: false,
      },
    ],
  };

  const engine = () => ({
    cookie_list: () => JAR,
    request_inherited_auth: () => ({ auth: { type: 'none' }, owner: null }),
  });

  async function shows(testid: string): Promise<HTMLElement> {
    return waitFor(
      () => {
        const el = one(testid);
        expect(el, testid).not.toBeNull();
        return el!;
      },
      { timeout: 3000 },
    );
  }

  afterEach(async () => {
    // Unmount the app and let its event unlistens finish before the outer hook clears the IPC mocks.
    cleanup();
    await new Promise((r) => setTimeout(r, 50));
  });

  it('ac16_a_cookies_button_beside_send_opens_dialog', async () => {
    await bootWorkspace({ handlers: engine() });
    await openRequest(ID.list, true);
    const send = await shows('send-button');
    const open = await shows('cookies-open');
    // Beside Send: rendered in the same request editor.
    expect(send.closest('[data-testid="request-editor"]')!.contains(open)).toBe(true);
    await fireEvent.click(open);
    await shows('cookies-dialog');
    await waitFor(() => expect(callCount('cookie_list')).toBeGreaterThan(0));
  });

  it('ac16_a_palette_command_opens_dialog_with_workspace', async () => {
    await bootWorkspace({ handlers: engine() });
    await waitFor(() => expect(availability('cookies-open').enabled).toBe(true));
    await executeCommand('cookies-open');
    await shows('cookies-dialog');
  });

  it('ac16_a_command_disabled_without_workspace', async () => {
    await boot({ handlers: engine(), settings: userSettings({ recent_workspaces: [] }) });
    await waitFor(() => expect(commandList().some((c) => c.id === 'cookies-open')).toBe(true));
    await new Promise((r) => setTimeout(r, 50));
    expect(availability('cookies-open').enabled).toBe(false);
    await executeCommand('cookies-open');
    await new Promise((r) => setTimeout(r, 50));
    expect(one('cookies-dialog')).toBeNull();
    expect(callCount('cookie_list')).toBe(0);
  });
});

// AC-14.b: import-open is a palette command; from the palette the import goes into the workspace root.
describe('ac14_b import-open command', () => {
  const PREVIEW = {
    id: '01HXCMDIMP0000000000000P01',
    inputs: 1,
    sources: [
      {
        path: '',
        name: 'Pasted text',
        files: 0,
        format: 'curl',
        error: null,
        items: [{ key: 'i-x', kind: 'collection', name: 'cURL', rename: null, folders: 0, requests: 1, variables: 0, included_default: true }],
        examples: 0,
        scripts: 0,
        secrets: 0,
        warnings: [],
      },
    ],
    secret_names: [],
    warnings: [],
  };

  afterEach(async () => {
    cleanup();
    await new Promise((r) => setTimeout(r, 50));
  });

  it('ac14_b_import_open_is_in_the_catalog', () => {
    expect(COMMAND_IDS).toContain('import-open');
    expect(commandList().find((c) => c.id === 'import-open')).toBeDefined();
  });

  it('ac14_b_palette_import_opens_dialog_and_commits_into_workspace', async () => {
    await bootWorkspace({
      handlers: {
        import_preview_text: () => PREVIEW,
        import_commit: () => ({
          created: ['01HXCMDIMR0000000000000R01'],
          environments: [],
          tree: treeOf(defaultRequests()),
          warnings: [],
        }),
      },
    });
    await waitFor(() => expect(availability('import-open').enabled).toBe(true), { timeout: 3000 });
    await executeCommand('import-open');
    const dialog = await waitFor(
      () => {
        const el = one('import-dialog');
        expect(el).not.toBeNull();
        return el!;
      },
      { timeout: 3000 },
    );
    await fireEvent.input(one('import-text', dialog)!, { target: { value: "curl 'https://api.x/'" } });
    await fireEvent.click(one('import-preview-text', dialog)!);
    const commit = await waitFor(() => {
      const el = one('import-commit', dialog) as HTMLButtonElement;
      expect(el.disabled).toBe(false);
      return el;
    });
    await fireEvent.click(commit);
    await waitFor(() => expect(callCount('import_commit')).toBe(1));
    expect(lastCall('import_commit')).toMatchObject({ parent: 'Workspace' });
  });
});

// AC-14.d: request-code opens the code snippet dialog for the request in the active tab.
describe('ac14_d request-code command', () => {
  afterEach(async () => {
    cleanup();
    await new Promise((r) => setTimeout(r, 50));
  });

  it('ac14_d_request_code_is_in_the_catalog', () => {
    expect(COMMAND_IDS).toContain('request-code');
    expect(commandList().find((c) => c.id === 'request-code')).toBeDefined();
  });

  it('ac14_d_request_code_opens_the_snippet_dialog_for_the_active_tab', async () => {
    await bootWorkspace({
      handlers: { request_export_snippet: () => ({ text: "curl 'https://api.x/users'", warnings: [] }) },
    });
    await openRequest(ID.list);
    await waitFor(() => expect(availability('request-code').enabled).toBe(true), { timeout: 3000 });
    await executeCommand('request-code');
    await waitFor(() => expect(one('snippet-dialog')).not.toBeNull(), { timeout: 3000 });
    await waitFor(() => expect(callCount('request_export_snippet')).toBeGreaterThan(0));
    expect(lastCall('request_export_snippet')).toMatchObject({ id: ID.list });
  });
});

// Type-level: CommandId covers the catalog literals.
const _typed: CommandId[] = [
  'tab-9',
  'env-switch',
  'palette',
  'cookies-open',
  'import-open',
  'request-code',
  'run-collection',
  'load-test',
  'monitors',
  'api-design',
  'git-open',
  'extensions-open',
  'template-save',
  'snippet-save-body',
  'snippet-insert',
  'toggle-assistant',
  'update-check',
];
void _typed;
