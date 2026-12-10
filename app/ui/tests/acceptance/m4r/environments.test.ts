// Environments screen: list with colour dots and the active mark, variable table, Use This
// Environment, colour pop-up, add/rename, delete without asking + Undo, secret values never shown
// (AC-25, AC-09.b).
//
// | Clause  | Tests |
// | AC-25.a | ac25_a_switcher_opens_environments_view_with_list |
// | AC-25.b | ac25_b_variable_table_and_use |
// | AC-25.c | ac25_c_colour_popup_saves_red |
// | AC-25.d | ac25_d_add_and_rename_present |
// | AC-25.e | ac25_e_secret_value_hidden_and_not_revealed |
// | AC-09.b | ac09_b_delete_env_no_alert_and_undo_restores |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { byTestId, callCount, lastCall, one, type Json } from '../harness';
import { ENV, bootShop, calledTimes, choose, click, dialogs, find, lastArg, optionValues, settle, shopEnv, statusMessage, text } from './helpers';

const UNDO = '01HXACCEPTU0000000000000U1';

async function environments(handlers: Json = {}) {
  await bootShop({ envSnapshot: shopEnv(ENV.prod), handlers });
  await click('sidebar-view-environments');
  return find('environments-view');
}

const item = (name: string) => byTestId('env-list-item').find((i) => text(i).includes(name));
/** Names of the variable rows of `table` (each row's name is its editable field). */
const keys = (table: HTMLElement) => byTestId('kv-row', table).map((r) => r.dataset.key);

async function select(name: string) {
  const el = await waitFor(() => {
    const i = item(name);
    if (!i) throw new Error(`no env ${name}`);
    return i;
  });
  await fireEvent.click(el);
  await settle(40);
  return el;
}

describe('environments screen', () => {
  it('ac25_a_switcher_opens_environments_view_with_list', async () => {
    await environments();
    await waitFor(() => expect(byTestId('env-list-item').length).toBeGreaterThanOrEqual(2));
    expect(one('env-globals') ?? byTestId('env-list-item').find((i) => /Globals/.test(text(i)))).toBeTruthy();
    expect(item('Production')!.dataset.envColor).toBe('red');
    expect(item('Dev')!.dataset.envColor ?? '').not.toBe('red');
    const active = await find('env-active');
    expect(item('Production')!.contains(active)).toBe(true);
    expect(item('Dev')!.contains(active)).toBe(false);
  });

  it('ac25_b_variable_table_and_use', async () => {
    const view = await environments();
    await select('Dev');
    const table = await find('kv-table', view);
    expect(keys(table)).toContain('baseUrl');
    expect(table.querySelector('input[type="checkbox"]')).not.toBeNull();
    // Use This Environment sits in the window toolbar of the view.
    await click('env-use', await find('toolbar'));
    await calledTimes('env_select', 1);
    expect(lastArg('env_select', 'id')).toBe(ENV.dev);
  });

  it('ac25_c_colour_popup_saves_red', async () => {
    const view = await environments();
    await select('Dev');
    const color = await find('env-color', view);
    expect(optionValues(color)).toEqual(['', 'green', 'amber', 'red']);
    await choose(color, 'red');
    await calledTimes('env_save', 1);
    expect(lastCall('env_save').environment.color).toBe('red');
    expect(lastCall('env_save').environment.id).toBe(ENV.dev);
  });

  it('ac25_d_add_and_rename_present', async () => {
    const view = await environments();
    await select('Dev');
    expect(one('env-add', view) ?? one('env-add')).not.toBeNull();
    expect(one('env-rename', view) ?? one('env-rename')).not.toBeNull();
  });

  it('ac25_e_secret_value_hidden_and_not_revealed', async () => {
    const view = await environments();
    await select('Production');
    const table = await find('kv-table', view);
    await waitFor(() => expect(keys(table)).toContain('token'));
    const row = byTestId('kv-row', table).find((r) => Array.from(r.querySelectorAll('input')).some((i) => i.value === 'token') || text(r).includes('token'))!;
    const values = Array.from(row.querySelectorAll<HTMLInputElement>('input:not([type=checkbox])')).filter((i) => i.value !== 'token');
    for (const v of values) expect(v.value === '' || v.type === 'password').toBe(true);
    await settle(80);
    expect(callCount('secret_reveal')).toBe(0);
  });

  it('ac09_b_delete_env_no_alert_and_undo_restores', async () => {
    const view = await environments({
      env_delete: () => ({ snapshot: shopEnv(ENV.prod), undo: UNDO, warnings: [] }),
      env_restore: () => shopEnv(ENV.prod),
    });
    await select('Production');
    await click('env-delete', view);
    await calledTimes('env_delete', 1);
    expect(lastArg('env_delete', 'id')).toBe(ENV.prod);
    expect(dialogs('alertdialog')).toHaveLength(0);
    const msg = await statusMessage();
    expect(text(msg)).toContain('Production');
    await click('status-message-undo', msg);
    await calledTimes('env_restore', 1);
    expect(lastArg('env_restore', 'undo')).toBe(UNDO);
  });
});
