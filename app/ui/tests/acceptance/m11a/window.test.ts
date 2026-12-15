// The Extensions window over the fixture GUI. Its sidebar has a Themes section (one row per theme) and a
// Templates section (rows badged request / snippet), no Plugins section, and "Install from File…" at
// the foot. `?item=` and `extensions://select` pick a row, and ↑/↓ move the selection. The menu bridge
// closes the window and hands app commands to the main window. Without a workspace, Templates shows
// how to get one.
//
// | Clause  | Tests |
// | AC-23.a | ac23_a_* (sidebar width: fidelity AC-29) |
// | AC-23.b | ac23_b_* (dot size: fidelity AC-29) |
// | AC-23.c | ac23_c_* |
// | AC-23.d | ac23_d_* |
// | AC-23.e | ac23_e_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  DEFAULT_ID,
  NORD_ACTIVE,
  NORD_ID,
  PAGINATED,
  TENANT,
  callsOf,
  catalog,
  closeWindow,
  extRow,
  extRows,
  extensionsSelect,
  find,
  menu,
  one,
  openExtensions,
  resetBackend,
  selected,
  selectedItems,
  startExtensionsBridge,
  templateList,
  text,
} from './helpers';

beforeEach(() => resetBackend());
afterEach(closeWindow);

describe('AC-23 the Extensions window', () => {
  it('ac23_a_window_has_themes_and_templates_sections_and_no_plugins', async () => {
    await openExtensions();
    const win = await find('extensions-window');
    await find('ext-sidebar');
    await find('ext-section-themes');
    await find('ext-section-templates');
    expect(one('ext-section-plugins')).toBeNull();
    expect(win.querySelector('main')).not.toBeNull();
  });

  it('ac23_a_sidebar_foot_has_install_from_file', async () => {
    await openExtensions();
    const install = await find('ext-install');
    expect(text(install)).toBe('Install from File…');
    expect(one('ext-sidebar')!.contains(install)).toBe(true);
  });

  it('ac23_b_one_theme_row_per_theme_and_badged_template_rows', async () => {
    await openExtensions();
    await extRow(`template:${TENANT}`);
    const themes = one('ext-section-themes')!;
    const templates = one('ext-section-templates')!;
    const items = extRows().map((r) => r.dataset.item);
    expect(items).toEqual([`theme:${DEFAULT_ID}`, `theme:${NORD_ID}`, `template:${PAGINATED}`, `template:${TENANT}`]);
    expect(themes.contains(await extRow(`theme:${NORD_ID}`))).toBe(true);
    expect(text(await extRow(`theme:${NORD_ID}`))).toContain('Nord');
    const request = await extRow(`template:${PAGINATED}`);
    const snippet = await extRow(`template:${TENANT}`);
    expect(templates.contains(request) && templates.contains(snippet)).toBe(true);
    expect(text(one('ext-badge', request))).toBe('request');
    expect(text(one('ext-badge', snippet))).toBe('snippet');
    expect(text(request)).toContain('Paginated GET');
    expect(text(snippet)).toContain('Tenant headers');
  });

  it('ac23_c_without_item_the_theme_in_use_is_selected', async () => {
    await openExtensions();
    await selected(`theme:${DEFAULT_ID}`);
  });

  it('ac23_c_item_templates_selects_the_first_template', async () => {
    await openExtensions({ item: 'templates' });
    await selected(`template:${PAGINATED}`);
  });

  it('ac23_c_item_theme_id_selects_that_theme', async () => {
    await openExtensions({ item: `theme:${NORD_ID}` });
    await selected(`theme:${NORD_ID}`);
  });

  it('ac23_c_extensions_select_selects_the_row', async () => {
    await openExtensions();
    await selected(`theme:${DEFAULT_ID}`);
    await extensionsSelect(`theme:${NORD_ID}`);
    await selected(`theme:${NORD_ID}`);
    await extensionsSelect(`template:${TENANT}`);
    await selected(`template:${TENANT}`);
  });

  it('ac23_c_arrow_keys_move_the_selection', async () => {
    await openExtensions();
    await extensionsSelect(`theme:${NORD_ID}`);
    await selected(`theme:${NORD_ID}`);
    const nord = await extRow(`theme:${NORD_ID}`);
    nord.focus();
    await fireEvent.keyDown(nord, { key: 'ArrowUp', bubbles: true });
    await selected(`theme:${DEFAULT_ID}`);
    await fireEvent.keyDown(await extRow(`theme:${DEFAULT_ID}`), { key: 'ArrowDown', bubbles: true });
    await selected(`theme:${NORD_ID}`);
  });

  it('ac23_d_close_tab_closes_the_window_and_app_commands_go_to_the_main_window', async () => {
    await openExtensions();
    await startExtensionsBridge();
    await menu('close-tab');
    await waitFor(() => expect(callsOf('window_close')).toHaveLength(1));
    await menu('new-request');
    await waitFor(() => expect(callsOf('window_run_command')).toEqual([{ command: 'new-request' }]));
  });

  it('ac23_e_without_workspace_templates_shows_the_empty_state', async () => {
    resetBackend({ templates: templateList([], [], null) });
    await openExtensions();
    const empty = await find('ext-templates-empty');
    expect(text(empty)).toBe('Open a workspace to manage its templates');
    expect(one('ext-section-templates')!.contains(empty)).toBe(true);
    expect(extRows().filter((r) => (r.dataset.item ?? '').startsWith('template:'))).toEqual([]);
  });

  it('ac23_e_unknown_item_selects_the_theme_in_use', async () => {
    resetBackend({ catalog: catalog(undefined, NORD_ACTIVE) });
    await openExtensions({ item: 'theme:builtin:zzz' });
    await selected(`theme:${NORD_ID}`);
    expect(selectedItems()).toEqual([`theme:${NORD_ID}`]);
  });
});
