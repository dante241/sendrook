// Main-flow regression after the redesign (AC-29.d) and the UI-visible half of the new Tauri
// commands: capability windows and `bindings.ts` entries (AC-08.h, AC-30.l, AC-24.a).
//
// | Clause  | Tests |
// | AC-29.d | ac29_d_mod_enter_sends_once, ac29_d_mod_s_saves_once, ac29_d_paste_curl_imports_once |
// | AC-08.h | ac08_h_trash_commands_in_bindings |
// | AC-24.a | ac24_a_settings_window_in_capability_and_bindings |
// | AC-30.l | ac30_l_workspaces_commands_in_bindings_and_capability |

import { fireEvent } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { callCount, lastCall, openRequest, press, type Json } from '../harness';
import { ID, bootShop, calledTimes, find, mustRead, settle } from './helpers';

describe('main flow', () => {
  it('ac29_d_mod_enter_sends_once', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    const url = await find('url-input');
    url.focus();
    press('Enter', { mod: true }, url);
    await calledTimes('request_send', 1);
    await settle(80);
    expect(callCount('request_send')).toBe(1);
  });

  it('ac29_d_mod_s_saves_once', async () => {
    await bootShop({ dirty: [ID.list] });
    await openRequest(ID.list, true);
    const url = await find('url-input');
    url.focus();
    press('s', { mod: true, code: 'KeyS' }, url);
    await calledTimes('request_save', 1);
    await settle(80);
    expect(callCount('request_save')).toBe(1);
  });

  it('ac29_d_paste_curl_imports_once', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    const url = await find('url-input');
    const curl = "curl 'https://h/p' -X POST -H 'A: b'";
    await fireEvent.paste(url, { clipboardData: { getData: (t: string) => (t.startsWith('text') ? curl : ''), types: ['text/plain'] } });
    await calledTimes('request_import_curl', 1);
    expect((lastCall('request_import_curl') as Json).id).toBe(ID.list);
    await settle(80);
    expect(callCount('request_import_curl')).toBe(1);
  });
});

const bindings = () => mustRead('app/ui/src/lib/bindings.ts');
/** The capability file that grants `window` (each window has exactly one). */
function capabilityFor(window: string): Json {
  const found = ['default', 'settings', 'workspaces']
    .map((name) => JSON.parse(mustRead(`app/src-tauri/capabilities/${name}.json`)) as Json)
    .filter((c) => (c.windows as string[]).includes(window));
  expect(found, window).toHaveLength(1);
  return found[0];
}
const allows = (cap: Json, command: string) => (cap.permissions as string[]).includes(`allow-${command.replaceAll('_', '-')}`);

function commandsInBindings(): Set<string> {
  return new Set([...bindings().matchAll(/__TAURI_INVOKE<[^>]*>\("([a-z_]+)"/g)].map((m) => m[1]));
}

describe('command surface', () => {
  it('ac08_h_trash_commands_in_bindings', () => {
    const cmds = commandsInBindings();
    for (const c of ['env_delete', 'env_restore', 'example_delete', 'example_restore']) expect(cmds.has(c), c).toBe(true);
    expect(bindings()).toMatch(/\benvDelete:[^\n]*EnvDeleteReceipt/);
    expect(bindings()).toMatch(/\bexampleDelete:[^\n]*ExampleDeleteReceipt/);
  });

  it('ac24_a_settings_window_in_capability_and_bindings', () => {
    const settings = capabilityFor('settings');
    for (const c of ['settings_get', 'settings_set']) expect(allows(settings, c), c).toBe(true);
    expect(allows(settings, 'request_send'), 'request_send').toBe(false);
    const cmds = commandsInBindings();
    for (const c of ['window_open_settings', 'workspace_reveal', 'menu_set_bindings']) expect(cmds.has(c), c).toBe(true);
  });

  it('ac30_l_workspaces_commands_in_bindings_and_capability', () => {
    const workspaces = capabilityFor('workspaces');
    expect(allows(capabilityFor('main'), 'window_open_workspaces')).toBe(true);
    const cmds = commandsInBindings();
    for (const c of [
      'workspaces_list',
      'workspaces_info',
      'workspaces_rename',
      'workspaces_move',
      'workspaces_set_default_env',
      'workspaces_set_defaults',
      'workspaces_forget',
      'workspaces_relocate',
      'workspaces_trash',
      'workspaces_reveal',
      'workspaces_open',
      'window_open_workspaces',
    ]) {
      expect(cmds.has(c), c).toBe(true);
      if (c !== 'window_open_workspaces') expect(allows(workspaces, c), c).toBe(true);
    }
  });
});
