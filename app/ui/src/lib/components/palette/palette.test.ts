import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { defineCommands } from '../../commands';
import { setLang, t, tCode } from '../../i18n';
import type { PaletteRequest } from '../../palette-search';
import { notify } from '../../stores/notify';
import ErrorCard from '../../ui/ErrorCard.svelte';
import CommandPalette from './CommandPalette.svelte';

// ---------------------------------------------------------------- harness

let ipc: string[] = [];
function trackIpc() {
  ipc = [];
  mockIPC((cmd) => {
    ipc.push(cmd);
    return null;
  });
}

function req(id: string, name: string, url = `https://api.test/${id}`): PaletteRequest {
  return { id, name, url, method: 'GET', path: [] };
}

type Tab = { id: string; label: string };

function open(opts: { requests?: PaletteRequest[]; tabs?: Tab[] } = {}) {
  const onopenrequest = vi.fn();
  const onclose = vi.fn();
  const view = render(CommandPalette, {
    props: { open: true, requests: opts.requests ?? [], tabs: opts.tabs ?? [], onopenrequest, onclose },
  });
  return { view, onopenrequest, onclose };
}

const palette = () => document.querySelector<HTMLElement>('[data-testid="palette"]');
const input = () => document.querySelector<HTMLInputElement>('[data-testid="palette-input"]')!;
const options = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="palette-option"]'));
const option = (kind: string, id: string) =>
  document.querySelector<HTMLElement>(`[data-testid="palette-option"][data-kind="${kind}"][data-id="${id}"]`);
const countText = () => document.querySelector('[data-testid="palette-count"]')?.textContent ?? '';
/** `palette-count` shows `n` as a standalone number (extra text such as "50 / 120" allowed). */
const expectCount = (n: number | string) => expect(countText()).toMatch(new RegExp(`(^|[^\\d.,])${n}($|[^\\d.,])`));
const active = () => input().getAttribute('aria-activedescendant') ?? '';

async function type(text: string) {
  await fireEvent.input(input(), { target: { value: text } });
}

async function key(k: string, init: KeyboardEventInit = {}) {
  await fireEvent.keyDown(input(), { key: k, bubbles: true, cancelable: true, ...init });
}

/** Moves the active option to `el` with ArrowDown (bounded by the option count). */
async function activate(el: HTMLElement) {
  await key('Home');
  for (let i = 0; i < options().length && active() !== el.id; i++) await key('ArrowDown');
  expect(active()).toBe(el.id);
}

function opener(): HTMLButtonElement {
  const chrome = document.createElement('div');
  chrome.dataset.testid = 'app-chrome';
  chrome.tabIndex = -1;
  const other = document.createElement('button');
  const button = document.createElement('button');
  chrome.append(other, button);
  document.body.append(chrome);
  button.focus();
  return button;
}

const flush = () => new Promise((r) => setTimeout(r, 0));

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
  document.body.innerHTML = '';
  clearMocks();
  vi.restoreAllMocks();
});

// ---------------------------------------------------------------- AC-01

describe('ac01_a open/close and focus', () => {
  it('ac01_a_dialog_modal_with_input_focused', async () => {
    open();
    await waitFor(() => expect(palette()).not.toBeNull());
    expect(palette()!.getAttribute('role')).toBe('dialog');
    expect(palette()!.getAttribute('aria-modal')).toBe('true');
    expect(document.activeElement).toBe(input());
  });

  it('ac01_a_escape_closes_and_focus_returns', async () => {
    const button = opener();
    const { view, onclose } = open();
    await waitFor(() => expect(document.activeElement).toBe(input()));
    await key('Escape');
    expect(onclose).toHaveBeenCalled();
    await view.rerender({ open: false });
    await waitFor(() => expect(palette()).toBeNull());
    expect(document.activeElement).toBe(button);
  });

  it('ac01_a_mod_k_again_closes', async () => {
    const button = opener();
    const { view, onclose } = open();
    await waitFor(() => expect(document.activeElement).toBe(input()));
    await key('k', { code: 'KeyK', ctrlKey: true });
    expect(onclose).toHaveBeenCalled();
    await view.rerender({ open: false });
    await waitFor(() => expect(palette()).toBeNull());
    expect(document.activeElement).toBe(button);
  });

  it('ac01_a_mod_k_again_closes_on_macos_with_cmd', async () => {
    vi.spyOn(navigator, 'platform', 'get').mockReturnValue('MacIntel');
    vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)');
    const { onclose } = open();
    await waitFor(() => expect(document.activeElement).toBe(input()));
    await key('k', { code: 'KeyK', metaKey: true });
    expect(onclose).toHaveBeenCalled();
  });
});

describe('ac01_e limit and count', () => {
  it('ac01_e_120_matches_render_50_options_count_120', async () => {
    const requests = Array.from({ length: 120 }, (_, i) => req(`r${i}`, `Zqxv item ${i}`));
    open({ requests });
    await type('zqxv');
    await waitFor(() => expect(options()).toHaveLength(50));
    expect(options().every((o) => o.dataset.kind === 'request')).toBe(true);
    expectCount(120);
  });
});

describe('ac01_f keyboard navigation and Enter', () => {
  const requests = [req('a', 'Zqxv alpha'), req('b', 'Zqxv beta'), req('c', 'Zqxv gamma')];

  it('ac01_f_listbox_option_roles', async () => {
    open({ requests });
    await type('zqxv');
    await waitFor(() => expect(options()).toHaveLength(3));
    const listbox = document.querySelector('[role="listbox"]');
    expect(listbox).not.toBeNull();
    for (const o of options()) {
      expect(o.getAttribute('role')).toBe('option');
      expect(listbox!.contains(o)).toBe(true);
    }
  });

  it('ac01_f_arrows_home_end_move_active_descendant', async () => {
    open({ requests });
    await type('zqxv');
    await waitFor(() => expect(options()).toHaveLength(3));
    const ids = options().map((o) => o.id);
    expect(ids.every(Boolean)).toBe(true);
    await key('Home');
    expect(active()).toBe(ids[0]);
    await key('ArrowDown');
    expect(active()).toBe(ids[1]);
    await key('ArrowUp');
    expect(active()).toBe(ids[0]);
    await key('End');
    expect(active()).toBe(ids[2]);
    await key('Home');
    expect(active()).toBe(ids[0]);
  });

  it('ac01_f_enter_on_request_opens_it_and_closes', async () => {
    const button = opener();
    const { view, onopenrequest, onclose } = open({ requests });
    await type('zqxv');
    await waitFor(() => expect(options()).toHaveLength(3));
    await activate(option('request', 'b')!);
    await key('Enter');
    expect(onopenrequest).toHaveBeenCalledWith('b');
    expect(onclose).toHaveBeenCalled();
    await view.rerender({ open: false });
    await waitFor(() => expect(palette()).toBeNull());
    expect(document.activeElement).toBe(button);
  });

  it('ac01_f_removed_opener_falls_back_to_app_chrome', async () => {
    const button = opener();
    const chrome = button.parentElement!;
    const { view, onopenrequest } = open({ requests });
    await type('zqxv');
    await waitFor(() => expect(options()).toHaveLength(3));
    await activate(option('request', 'a')!);
    await key('Enter');
    expect(onopenrequest).toHaveBeenCalledWith('a');
    button.remove();
    await view.rerender({ open: false });
    await waitFor(() => expect(palette()).toBeNull());
    expect(chrome.contains(document.activeElement)).toBe(true);
  });
});

describe('ac01_g no match', () => {
  it('ac01_g_empty_state_count_zero_enter_does_nothing', async () => {
    const run = vi.fn();
    defineCommands({ save: { run } });
    const { onopenrequest, onclose } = open({ requests: [req('a', 'Alpha')] });
    await type('qqqqzzzzxxxx');
    await waitFor(() => expect(document.querySelector('[data-testid="palette-empty"]')).not.toBeNull());
    expect(options()).toHaveLength(0);
    expectCount(0);
    await key('Enter');
    await flush();
    expect(onopenrequest).not.toHaveBeenCalled();
    expect(onclose).not.toHaveBeenCalled();
    expect(run).not.toHaveBeenCalled();
    expect(ipc).toEqual([]);
  });
});

describe('ac01_h typing is local', () => {
  it('ac01_h_ten_keystrokes_no_ipc', async () => {
    open({ requests: [req('a', 'Login'), req('b', 'Logout')] });
    await waitFor(() => expect(palette()).not.toBeNull());
    const before = ipc.length;
    const text = 'loginlogou';
    for (let i = 1; i <= text.length; i++) await type(text.slice(0, i));
    await flush();
    expect(ipc.length - before).toBe(0);
  });
});

// ---------------------------------------------------------------- AC-02

describe('ac02_a empty query and > prefix', () => {
  const tabs = [
    { id: 't1', label: 'Tab one' },
    { id: 't2', label: 'Tab two' },
  ];

  it('ac02_a_empty_query_lists_commands_and_open_tabs', async () => {
    open({ requests: [req('a', 'Alpha')], tabs });
    await waitFor(() => expect(options().length).toBeGreaterThan(0));
    expect(options().some((o) => o.dataset.kind === 'command')).toBe(true);
    for (const tab of tabs) {
      const found = options().find((o) => o.dataset.kind !== 'command' && o.dataset.id === tab.id);
      expect(found, tab.id).toBeTruthy();
      expect(found!.textContent).toContain(tab.label);
    }
  });

  it('ac02_a_gt_prefix_lists_only_commands', async () => {
    open({ requests: [req('a', 'Theme request')], tabs });
    await type('>');
    await waitFor(() => expect(options().length).toBeGreaterThan(0));
    expect(options().every((o) => o.dataset.kind === 'command')).toBe(true);
    await type('>theme');
    await waitFor(() => expect(options().length).toBeGreaterThan(0));
    expect(options().every((o) => o.dataset.kind === 'command')).toBe(true);
  });

  it('ac02_a_enter_on_command_runs_it_via_catalog', async () => {
    const run = vi.fn();
    defineCommands({ 'toggle-sidebar': { run } });
    open();
    await waitFor(() => expect(option('command', 'toggle-sidebar')).not.toBeNull());
    await activate(option('command', 'toggle-sidebar')!);
    await key('Enter');
    await flush();
    expect(run).toHaveBeenCalledTimes(1);
  });
});

describe('AC-04.c env-switch availability', () => {
  const noWorkspace = () =>
    defineCommands({
      'env-switch': { run: vi.fn(), available: () => ({ enabled: false, reasonKey: 'app-cmd-no-workspace' }) },
    });

  it('env_switch_without_workspace_is_aria_disabled_with_reason_and_enter_is_inert', async () => {
    noWorkspace();
    const { onclose } = open();
    await waitFor(() => expect(option('command', 'env-switch')).not.toBeNull());
    const env = option('command', 'env-switch')!;
    expect(env.getAttribute('aria-disabled')).toBe('true');
    expect(env.textContent).toContain(t('app-cmd-no-workspace'));
    await activate(env);
    await key('Enter');
    await flush();
    expect(ipc).toEqual([]);
    expect(onclose).not.toHaveBeenCalled();
    expect(palette()).not.toBeNull();
  });

  it('env_switch_reason_is_translated_in_vi', async () => {
    noWorkspace();
    setLang('vi');
    open();
    await waitFor(() => expect(option('command', 'env-switch')).not.toBeNull());
    expect(option('command', 'env-switch')!.textContent).toContain('Hãy mở một workspace trước');
  });

  it('env_switch_with_a_handler_is_enabled_and_enter_runs_it', async () => {
    const run = vi.fn();
    defineCommands({ 'env-switch': { run } });
    open();
    await waitFor(() => expect(option('command', 'env-switch')).not.toBeNull());
    const env = option('command', 'env-switch')!;
    expect(env.getAttribute('aria-disabled')).not.toBe('true');
    await activate(env);
    await key('Enter');
    await flush();
    expect(run).toHaveBeenCalledTimes(1);
  });
});

describe('ac02_f running guard and error toast', () => {
  it('ac02_f_second_enter_while_running_does_not_rerun', async () => {
    const gate = deferred();
    const run = vi.fn(() => gate.promise);
    defineCommands({ save: { run } });
    open();
    await waitFor(() => expect(option('command', 'save')).not.toBeNull());
    await activate(option('command', 'save')!);
    await key('Enter');
    await flush();
    // The parent keeps the palette open: Enter again on the still-running command.
    await activate(option('command', 'save')!);
    await key('Enter');
    await flush();
    expect(run).toHaveBeenCalledTimes(1);
    gate.resolve();
  });

  it('ac02_f_error_code_shows_tcode_toast', async () => {
    render(ErrorCard);
    defineCommands({ save: { run: () => Promise.reject({ code: 'workspace.read_only' }) } });
    open();
    await waitFor(() => expect(option('command', 'save')).not.toBeNull());
    await activate(option('command', 'save')!);
    await key('Enter');
    await waitFor(() => {
      const toast = document.querySelector('[data-testid="error-card"]');
      expect(toast?.textContent).toContain(tCode('workspace.read_only'));
    });
  });
});

describe('ac02_g unavailable send', () => {
  it('ac02_g_send_without_tab_disabled_with_reason_no_ipc', async () => {
    const run = vi.fn();
    defineCommands({ send: { run, available: () => ({ enabled: false, reasonKey: 'palette-test-no-tab' }) } });
    const { onclose } = open();
    await waitFor(() => expect(option('command', 'send')).not.toBeNull());
    const send = option('command', 'send')!;
    expect(send.getAttribute('aria-disabled')).toBe('true');
    expect(send.textContent).toContain(t('palette-test-no-tab'));
    await activate(send);
    await key('Enter');
    await flush();
    expect(run).not.toHaveBeenCalled();
    expect(onclose).not.toHaveBeenCalled();
    expect(ipc).toEqual([]);
  });
});

// ---------------------------------------------------------------- AC-05

describe('ac05_b large tree', () => {
  it('ac05_b_5000_requests_one_char_renders_at_most_50_and_true_count', async () => {
    // 4,000 of 5,000 contain `ж`; no command label does.
    const requests = Array.from({ length: 5000 }, (_, i) =>
      i % 5 === 0 ? req(`r${i}`, `Other ${i}`, `https://api.test/other/${i}`) : req(`r${i}`, `Запрос жук ${i}`),
    );
    open({ requests });
    await type('ж');
    await waitFor(() => expect(options().length).toBeGreaterThan(0));
    expect(options().length).toBeLessThanOrEqual(50);
    // Counts are formatted per locale (AR-125): accept 4000 or 4,000 / 4.000 / 4 000.
    expect(countText()).toMatch(/(^|[^\d.,])4[,.\u00a0\u202f ]?000($|[^\d.,])/);
  });
});
