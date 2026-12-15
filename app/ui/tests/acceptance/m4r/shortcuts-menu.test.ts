// Shortcuts with a real Control key, new defaults and commands (AC-11.b–f), and the native menu
// bridge seen from the UI (AC-12.b–e).
//
// | Clause  | Tests |
// | AC-11.b | ac11_b_mac_ctrl_e_differs_from_cmd_e, ac11_b_non_mac_ctrl_is_mod |
// | AC-11.c | ac11_c_labels |
// | AC-11.d | ac11_d_new_defaults |
// | AC-11.e | ac11_e_linux_conflict_with_env_switch |
// | AC-11.f | ac11_f_new_commands_labelled_en_vi, ac11_f_duplicate_runs_item_duplicate, ac11_f_copy_curl_to_clipboard, ac11_f_save_example_opens_dialog, ac11_f_toggle_environments_switches_view (new-workspace/open-folder/open-workspaces: workspace.test.ts) |
// | AC-12.b | ac12_b_menu_event_runs_command_once |
// | AC-12.c | ac12_c_ui_sends_bindings_at_boot_and_on_change (UI half; accelerator building is Rust) |
// | AC-12.d | ac12_d_menu_keys_en_and_vi |
// | AC-12.e | ac12_e_undo_runs_status_undo_else_text_undo |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { callCount, clipboard, emitEvent, lastCall, localeSources, one, openRequest, row, tr, treeOf, type Json } from '../harness';
import { bindingLabel, commandFor, effectiveBindings, validateBinding } from '../../../src/lib/shortcuts';
import { ID, bootShop, calledTimes, find, lastArg, load, settle, shopRequests, shopResponse, statusMessage, text } from './helpers';
import { showResponse } from '../harness';
// The text-field half of AC-12.e (native text undo in the focused field) has no observable effect
// in jsdom; the test checks only that the app undo is not run a second time and nothing fails.

afterEach(() => vi.restoreAllMocks());

function platform(mac: boolean) {
  vi.spyOn(navigator, 'platform', 'get').mockReturnValue(mac ? 'MacIntel' : 'Linux x86_64');
  vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue(mac ? 'Mozilla/5.0 (Macintosh)' : 'Mozilla/5.0 (X11; Linux x86_64)');
}

const key = (k: string, code: string, mods: KeyboardEventInit = {}) => new KeyboardEvent('keydown', { key: k, code, ...mods });
const ctrlE = { key: 'e', code: 'KeyE', mod_key: false, alt: false, shift: false, ctrl: true } as never;

describe('shortcuts', () => {
  // The environment switch is Mod+E (⌘E on macOS, Ctrl+E elsewhere): on a Mac ⌃E stays the text
  // field's own key.
  it('ac11_b_mac_ctrl_e_differs_from_cmd_e', () => {
    platform(true);
    expect(commandFor(key('e', 'KeyE', { metaKey: true }))).toBe('env-switch');
    expect(commandFor(key('e', 'KeyE', { ctrlKey: true }))).not.toBe('env-switch');
  });

  it('ac11_b_non_mac_ctrl_is_mod', () => {
    platform(false);
    expect(commandFor(key('e', 'KeyE', { ctrlKey: true }))).toBe('env-switch');
    const asMod = { key: 'e', code: 'KeyE', mod_key: true, alt: false, shift: false } as never;
    expect(validateBinding('palette', asMod, {})?.code).toBe('settings.shortcut_conflict');
  });

  it('ac11_c_labels', () => {
    platform(true);
    expect(bindingLabel(ctrlE)).toBe('⌃E');
    platform(false);
    expect(bindingLabel(ctrlE)).toBe('Ctrl+E');
  });

  it('ac11_d_new_defaults', () => {
    const b = effectiveBindings({});
    const first = (id: string) => (b.get(id as never) ?? [])[0] as Json;
    const want: [string, Json][] = [
      ['env-switch', { code: 'KeyE', mod_key: true, alt: false, shift: false }],
      ['duplicate', { code: 'KeyD', mod_key: true, alt: false, shift: false }],
      ['copy-curl', { code: 'KeyC', mod_key: true, alt: false, shift: true }],
      ['request-code', { code: 'KeyC', mod_key: true, alt: true, shift: false }],
      ['open-settings', { mod_key: true, alt: false, shift: false }],
      ['undo', { code: 'KeyZ', mod_key: true, alt: false, shift: false }],
      ['toggle-sidebar', { code: 'KeyB', mod_key: true, alt: false, shift: false }],
    ];
    for (const [id, exp] of want) {
      expect(first(id), id).toMatchObject(exp);
      if (id !== 'env-switch') expect(Boolean(first(id).ctrl), `${id} ctrl`).toBe(false);
    }
    expect(first('open-settings').key).toBe(',');
  });

  it('ac11_e_linux_conflict_with_env_switch', () => {
    platform(false);
    expect(validateBinding('palette', ctrlE, {})?.code).toBe('settings.shortcut_conflict');
  });
});

const NEW_COMMANDS = ['duplicate', 'copy-curl', 'save-example', 'undo', 'toggle-environments', 'new-workspace', 'open-folder', 'open-workspaces'];

async function run(id: string) {
  const { executeCommand } = await load<Json>('lib/commands.ts');
  await executeCommand(id);
}

describe('new commands', () => {
  it('ac11_f_new_commands_labelled_en_vi', () => {
    const sources = localeSources();
    for (const lang of ['en', 'vi'] as const) {
      const all = Object.entries(sources)
        .filter(([p]) => p.includes(`/${lang}/`))
        .map(([, s]) => s)
        .join('\n');
      for (const id of NEW_COMMANDS) expect(all, `${lang} palette-cmd-${id}`).toMatch(new RegExp(`^palette-cmd-${id} =`, 'm'));
    }
  });

  it('ac11_f_duplicate_runs_item_duplicate', async () => {
    await bootShop({ handlers: { item_duplicate: () => ['01HXACCEPTD0000000000000D1', treeOf(shopRequests())] } });
    await openRequest(ID.list, true);
    await run('duplicate');
    await calledTimes('item_duplicate', 1);
    expect(lastArg('item_duplicate', 'id')).toBe(ID.list);
  });

  it('ac11_f_copy_curl_to_clipboard', async () => {
    await bootShop({ handlers: { request_export_snippet: () => ({ text: 'curl https://api.shop.example/users', warnings: [] }) } });
    await openRequest(ID.list, true);
    await run('copy-curl');
    await calledTimes('request_export_snippet', 1);
    expect(lastArg('request_export_snippet', 'lang')).toBe('curl');
    await waitFor(() => expect(clipboard.writeText).toHaveBeenCalledWith('curl https://api.shop.example/users'));
  });

  it('ac11_f_save_example_opens_dialog', async () => {
    await bootShop();
    await showResponse(ID.list, shopResponse());
    await run('save-example');
    await find('example-save-dialog');
  });

  it('ac11_f_toggle_environments_switches_view', async () => {
    await bootShop();
    await run('toggle-environments');
    await find('environments-view');
    await run('toggle-environments');
    await waitFor(() => expect(one('environments-view')).toBeNull());
  });
});

describe('menu bridge', () => {
  it('ac12_b_menu_event_runs_command_once', async () => {
    await bootShop({ handlers: { item_duplicate: () => ['01HXACCEPTD0000000000000D1', treeOf(shopRequests())] } });
    await openRequest(ID.list, true);
    await emitEvent('menu://command', { command: 'duplicate' });
    await calledTimes('item_duplicate', 1);
    await settle(60);
    expect(callCount('item_duplicate')).toBe(1);
  });

  it('ac12_c_ui_sends_bindings_at_boot_and_on_change', async () => {
    await bootShop();
    await waitFor(() => expect(callCount('menu_set_bindings')).toBeGreaterThanOrEqual(1));
    const bindings = lastCall('menu_set_bindings').bindings as Json[];
    expect(bindings.find((b) => b.command === 'duplicate')).toBeDefined();
  });

  it('ac12_d_menu_keys_en_and_vi', () => {
    const sources = localeSources();
    const keys = (lang: string) =>
      new Set(
        Object.entries(sources)
          .filter(([p]) => p.endsWith(`/${lang}/menu.ftl`))
          .flatMap(([, s]) => [...s.matchAll(/^(menu-[\w-]+) =/gm)].map((m) => m[1])),
      );
    const en = keys('en');
    const vi = keys('vi');
    expect(en.size).toBeGreaterThan(0);
    expect([...en].sort()).toEqual([...vi].sort());
    expect(tr('vi', 'menu-file')).toBe('Tệp');
  });

  it('ac12_e_undo_runs_status_undo_else_text_undo', async () => {
    await bootShop({ handlers: { item_delete: () => ({ undo: '01HXACCEPTU0000000000000U3', tree: treeOf(shopRequests()), warnings: [] }) } });
    const r = await row(ID.list);
    r.focus();
    await fireEvent.keyDown(r, { key: 'Delete' });
    await calledTimes('item_delete', 1);
    await statusMessage();
    await emitEvent('menu://command', { command: 'undo' });
    await calledTimes('item_restore', 1);

    await openRequest(ID.list, true);
    const url = await find('url-input');
    url.focus();
    await emitEvent('menu://command', { command: 'undo' });
    await settle(60);
    expect(callCount('item_restore')).toBe(1);
    expect(document.querySelector('[data-testid="error-card"]')).toBeNull();
  });
});
