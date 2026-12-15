// Command palette: requests + commands with key labels, `>` and `@` modes, environment pick,
// Mod+Enter to open and send, Mod+E opening the `@` mode, no results; and the shortcut sheet
// filter, two columns and Customize link (AC-23).
//
// | Clause  | Tests |
// | AC-23.a | ac23_a_empty_query_lists_requests_and_commands |
// | AC-23.b | ac23_b_prefix_modes_and_environment_pick |
// | AC-23.c | ac23_c_mod_enter_opens_and_sends |
// | AC-23.d | ac23_d_ctrl_e_opens_environment_mode |
// | AC-23.e | ac23_e_no_results |
// | AC-23.f | ac23_f_cheatsheet_filter_columns_customize |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { MAC, byTestId, callCount, one, press, tabIds, tr } from '../harness';
import { ENV, ID, bootShop, calledTimes, click, exists, find, gone, lastArg, settle, shopEnv, text, uiSources } from './helpers';

async function palette(q = ''): Promise<HTMLInputElement> {
  press('k', { mod: true, code: 'KeyK' }, document.body);
  const input = (await find('palette-input')) as HTMLInputElement;
  if (q) {
    await fireEvent.input(input, { target: { value: q } });
    await settle(60);
  }
  return input;
}

const paletteRows = () => byTestId('palette-row');
const kinds = () => [...new Set(paletteRows().map((r) => r.dataset.kind))];

async function highlight(input: HTMLInputElement, row: HTMLElement) {
  for (let i = 0; i < 100 && input.getAttribute('aria-activedescendant') !== row.id; i++) await fireEvent.keyDown(input, { key: 'ArrowDown' });
  expect(input.getAttribute('aria-activedescendant')).toBe(row.id);
}

describe('palette', () => {
  it('ac23_a_empty_query_lists_requests_and_commands', async () => {
    await bootShop();
    await palette();
    await waitFor(() => expect(kinds()).toEqual(expect.arrayContaining(['request', 'command'])));
    const box = one('palette-input')!.closest('[role="dialog"]') ?? document.body;
    expect(text(box)).toMatch(/Requests/);
    expect(text(box)).toMatch(/Commands/);
    const login = paletteRows().find((r) => r.dataset.kind === 'request' && text(r).includes('Đăng nhập'))!;
    expect(login.querySelector('.meth')).not.toBeNull();
    expect(text(login)).toContain('Auth');
    const sidebar = paletteRows().find((r) => r.dataset.kind === 'command' && text(r).includes(tr('en', 'palette-cmd-toggle-sidebar')))!;
    expect(text(sidebar.querySelector('.kbd'))).toBe(MAC ? '⌘B' : 'Ctrl+B');
  });

  it('ac23_b_prefix_modes_and_environment_pick', async () => {
    await bootShop({ envSnapshot: shopEnv(null) });
    const input = await palette('>');
    await waitFor(() => expect(kinds()).toEqual(['command']));
    await fireEvent.input(input, { target: { value: '@' } });
    await settle(60);
    await waitFor(() => expect(kinds()).toEqual(['env']));
    expect(paletteRows().map((r) => text(r))).toEqual([expect.stringContaining('No Environment'), expect.stringContaining('Dev'), expect.stringContaining('Production')]);
    const prod = paletteRows().find((r) => text(r).includes('Production'))!;
    await highlight(input, prod);
    await fireEvent.keyDown(input, { key: 'Enter' });
    await calledTimes('env_select', 1);
    expect(lastArg('env_select', 'id')).toBe(ENV.prod);
    await gone('palette-input');
  });

  it('ac23_c_mod_enter_opens_and_sends', async () => {
    await bootShop();
    const input = await palette('List users');
    const row = await waitFor(() => paletteRows().find((r) => r.dataset.kind === 'request' && text(r).includes('List users'))!);
    await highlight(input, row);
    await fireEvent.keyDown(input, { key: 'Enter', metaKey: MAC, ctrlKey: !MAC });
    await waitFor(() => expect(tabIds()).toContain(ID.list));
    await calledTimes('request_send', 1);
    expect(lastArg('request_send', 'id')).toBe(ID.list);
  });

  it('ac23_d_mod_e_opens_environment_mode', async () => {
    await bootShop();
    await fireEvent.keyDown(document.body, { key: 'e', code: 'KeyE', metaKey: MAC, ctrlKey: !MAC, bubbles: true });
    const input = (await find('palette-input')) as HTMLInputElement;
    await waitFor(() => expect(input.value).toBe('@'));
    await waitFor(() => expect(kinds()).toEqual(['env']));
    expect(exists('lib/components/env/EnvSwitchDialog.svelte')).toBe(false);
  });

  it('ac23_e_no_results', async () => {
    await bootShop();
    await palette('zzz');
    await waitFor(() => expect(paletteRows()).toHaveLength(0));
    const empty = document.querySelector('.empty');
    expect(empty).not.toBeNull();
    expect(text(empty)).toContain('No Results');
  });
});

describe('shortcut sheet', () => {
  it('ac23_f_cheatsheet_filter_columns_customize', async () => {
    await bootShop();
    press('/', { mod: true, code: 'Slash' }, document.body);
    const filter = await find('cheatsheet-filter');
    const input = (filter instanceof HTMLInputElement ? filter : filter.querySelector('input'))!;
    const sheet = (filter.closest('[role="dialog"]') ?? filter.parentElement!.parentElement!) as HTMLElement;
    expect(text(sheet)).toContain(tr('en', 'shortcuts-cmd-send'));
    await fireEvent.input(input, { target: { value: 'env' } });
    await settle(60);
    const label = tr('en', 'palette-cmd-env-switch');
    await waitFor(() => expect(text(sheet)).toContain(label));
    expect(text(sheet)).toContain(MAC ? '⌘E' : 'Ctrl+E');
    for (const other of ['send', 'save', 'palette', 'toggle-sidebar']) expect(text(sheet)).not.toContain(tr('en', `shortcuts-cmd-${other}`));

    const css = uiSources('src', /\.(svelte|css)$/).map(([, s]) => s).join('\n');
    expect(css).toMatch(/column-count:\s*2|columns:\s*2\b|grid-template-columns:\s*(repeat\(\s*2\s*,|1fr\s+1fr\b)/);

    await click('cheatsheet-customize');
    await calledTimes('window_open_settings', 1);
    expect(lastArg('window_open_settings', 'section')).toBe('shortcuts');
    expect(callCount('window_open_settings')).toBe(1);
  });
});
