// The API Design window and its Specs sidebar over the fixture GUI: the Window menu item and the palette
// command that open it, `?view=apidesign` / `?spec=`, rows in `spec_list` order with name, path title
// and live counts, New Spec / Rename… / Move to Trash, the empty state, long names and a refused name.
//
// | Clause      | Tests |
// | AC-23.e     | ac23_e_* (the native menu order is pinned by `tests/menu.rs`) |
// | AC-23.f     | ac23_f_* |
// | AC-23.g     | ac23_g_* |
// | AC-24.a–h   | ac24_* |

import { fireEvent, render, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { COMMAND_IDS, availability, commandList, effectiveBindings, executeCommand } from '../../../src/lib/commands';
import CheatSheet from '../../../src/lib/components/shortcuts/CheatSheet.svelte';
import { setMenuBackend, type MenuEntry } from '../../../src/lib/native-menu';
import { lint } from '../../../src/lib/stores/apidesign';
import { bootWorkspace, callCount, lastCall } from '../harness';
import { mustRead } from '../m4r/helpers';
import {
  PETSTORE,
  USERS,
  calls,
  closeApiDesign,
  entry,
  errorInfo,
  find,
  one,
  openApiDesign,
  rowOf,
  rows,
  specLint,
  specList,
  text,
  tr,
} from './helpers';

afterEach(closeApiDesign);

const countOf = (path: string) => rowOf(path)?.querySelector<HTMLElement>('[data-testid="spec-row-count"]') ?? null;

/** Value of `key` in `locales/<lang>/<file>.ftl`. */
function ftl(lang: string, file: string, key: string): string | undefined {
  const line = mustRead(`locales/${lang}/${file}.ftl`)
    .split('\n')
    .find((l) => l.split('=')[0].trim() === key);
  return line?.slice(line.indexOf('=') + 1).trim();
}

describe('AC-23 opening the API Design window', () => {
  it('ac23_e_window_menu_item_api_design_has_its_label_and_pin', () => {
    expect(ftl('en', 'menu', 'menu-window-api-design')).toBe('API Design…');
    expect(ftl('vi', 'menu', 'menu-window-api-design')).toBeTruthy();
    const pin = mustRead('app/src-tauri/tests/menu.rs');
    expect(pin).toContain('"api-design"');
    expect(pin.indexOf('"api-design"')).toBeGreaterThan(pin.indexOf('"open-window"'));
  });

  it('ac23_f_palette_command_api_design_has_no_default_shortcut_and_opens_the_window', async () => {
    expect(COMMAND_IDS as readonly string[]).toContain('api-design');
    expect(commandList().find((c) => c.id === 'api-design')?.labelKey).toBe('palette-cmd-api-design');
    expect(tr('en', 'palette-cmd-api-design')).toBe('API Design…');
    expect(effectiveBindings({}).get('api-design')).toEqual([]);
    await bootWorkspace({ handlers: { window_open_api_design: () => 'apidesign-01HXACCEPTM9A00000000000AD' } });
    await waitFor(() => expect(availability('api-design').enabled).toBe(true), { timeout: 3000 });
    await executeCommand('api-design');
    await waitFor(() => expect(callCount('window_open_api_design')).toBe(1));
    expect(lastCall('window_open_api_design')).toEqual({ open: { spec: null } });
  });

  it('ac23_f_cheat_sheet_lists_api_design_once_it_has_a_shortcut', async () => {
    // The sheet lists commands that have keys; api-design has none by default, so a user binding shows it.
    const binding = { key: 'd', code: 'KeyD', mod_key: true, alt: true, shift: false };
    await bootWorkspace();
    render(CheatSheet, { props: { overrides: { 'api-design': [binding] }, onclose: () => {} } });
    const sheet = await find('cheatsheet');
    expect(text(sheet)).toContain(tr('en', 'palette-cmd-api-design'));
  });

  it('ac23_g_view_apidesign_renders_the_window_and_spec_selects_it', async () => {
    await openApiDesign({ search: `&spec=${encodeURIComponent(PETSTORE)}` });
    expect(one('apidesign-window')).not.toBeNull();
    await waitFor(() => expect(calls('spec_read')).toEqual([{ path: PETSTORE }]));
    await waitFor(() => expect(rowOf(PETSTORE)?.getAttribute('aria-selected')).toBe('true'));
  });
});

describe('AC-24 Specs sidebar', () => {
  it('ac24_a_rows_follow_spec_list_with_name_path_title_and_counts', async () => {
    await openApiDesign({ handlers: { spec_lint: () => specLint({ errors: 1, warnings: 2 }) } });
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(rows().map((r) => r.dataset.path)).toEqual([USERS, PETSTORE]);
    expect(rows().map((r) => r.title)).toEqual([USERS, PETSTORE]);
    expect(text(rows()[0])).toContain('users.openapi.yaml');
    expect(text(rows()[1])).toContain('petstore.yaml');
    await waitFor(() => expect(text(countOf(USERS))).toBe('3'));
    expect(countOf(PETSTORE)).toBeNull();
  });

  it('ac24_b_the_open_spec_row_is_selected_and_spec_query_selects_its_row', async () => {
    await openApiDesign();
    await waitFor(() => expect(rowOf(USERS)?.getAttribute('aria-selected')).toBe('true'));
    expect(rowOf(PETSTORE)?.getAttribute('aria-selected')).not.toBe('true');
    await closeApiDesign();
    await openApiDesign({ search: `&spec=${encodeURIComponent(PETSTORE)}` });
    await waitFor(() => expect(rowOf(PETSTORE)?.getAttribute('aria-selected')).toBe('true'));
    expect(rowOf(USERS)?.getAttribute('aria-selected')).not.toBe('true');
  });

  it('ac24_c_new_spec_asks_a_name_creates_and_opens_it', async () => {
    const created = 'specs/orders-api.yaml';
    let list = specList();
    await openApiDesign({
      handlers: {
        spec_list: () => list,
        spec_create: ({ name }) => {
          list = [...list, entry(created, 'orders-api.yaml')];
          return { path: created, text: `openapi: 3.1.0\ninfo:\n  title: ${name}\n`, revision: 'r1' };
        },
      },
    });
    await fireEvent.click(await find('spec-new'));
    const input = (await find('spec-name-input')) as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'Orders API' } });
    await fireEvent.click(one('spec-name-ok')!);
    await waitFor(() => expect(calls('spec_create')).toEqual([{ name: 'Orders API' }]));
    await waitFor(() => expect(rowOf(created)?.getAttribute('aria-selected')).toBe('true'));
    expect(one('spec-name-input')).toBeNull();
  });

  it('ac24_d_context_menu_renames_and_moves_to_trash_after_confirming', async () => {
    let list = specList();
    let shown: MenuEntry[] = [];
    setMenuBackend(async (items) => {
      shown = items;
    });
    const pick = async (id: string) => {
      const item = shown.find((i) => 'id' in i && i.id === id);
      if (!item || !('action' in item)) throw new Error(`no menu item ${id}`);
      await item.action();
    };
    await openApiDesign({
      handlers: {
        spec_list: () => list,
        spec_rename: ({ path }) => {
          list = list.map((s) => (s.path === path ? entry('specs/pet-store.yaml', 'pet-store.yaml') : s));
          return 'specs/pet-store.yaml';
        },
        spec_delete: ({ path }) => {
          list = list.filter((s) => s.path !== path);
          return null;
        },
      },
    });
    await waitFor(() => expect(rowOf(PETSTORE)).toBeDefined());

    await fireEvent.contextMenu(rowOf(PETSTORE)!);
    await waitFor(() => expect(shown.some((i) => 'id' in i && i.id === 'spec-rename')).toBe(true));
    await pick('spec-rename');
    const input = (await find('spec-name-input')) as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'Pet Store' } });
    await fireEvent.click(one('spec-name-ok')!);
    await waitFor(() => expect(calls('spec_rename')).toEqual([{ path: PETSTORE, name: 'Pet Store' }]));
    await waitFor(() => expect(rowOf('specs/pet-store.yaml')).toBeDefined());

    await fireEvent.contextMenu(rowOf('specs/pet-store.yaml')!);
    await waitFor(() => expect(shown.some((i) => 'id' in i && i.id === 'spec-delete')).toBe(true));
    await pick('spec-delete');
    await find('spec-delete-ok');
    expect(calls('spec_delete')).toEqual([]);
    await fireEvent.click(one('spec-delete-ok')!);
    await waitFor(() => expect(calls('spec_delete')).toEqual([{ path: 'specs/pet-store.yaml' }]));
    await waitFor(() => expect(rowOf('specs/pet-store.yaml')).toBeUndefined());
  });

  it('ac24_e_an_empty_list_shows_spec_empty_with_new_spec', async () => {
    await openApiDesign({ handlers: { spec_list: () => [] } });
    const empty = await find('spec-empty');
    expect(within(empty).getByTestId('spec-new')).toBeTruthy();
    expect(rows()).toHaveLength(0);
  });

  it('ac24_f_a_120_character_name_is_cut_with_its_path_as_title', async () => {
    const name = `${'users'.repeat(22)}.openapi.yaml`.slice(-120);
    expect(name).toHaveLength(120);
    const path = `specs/${name}`;
    await openApiDesign({ handlers: { spec_list: () => [entry(path, name)] } });
    await waitFor(() => expect(rowOf(path)).toBeDefined());
    expect(rowOf(path)!.title).toBe(path);
    expect(text(rowOf(path))).toContain(name);
  });

  it('ac24_g_spec_exists_shows_the_coded_error_and_keeps_the_sheet', async () => {
    await openApiDesign({
      handlers: {
        spec_create: () => {
          throw errorInfo('spec.exists', { path: PETSTORE });
        },
      },
    });
    await fireEvent.click(await find('spec-new'));
    const input = (await find('spec-name-input')) as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'Petstore' } });
    await fireEvent.click(one('spec-name-ok')!);
    await waitFor(() => expect(document.body.textContent).toContain(tr('en', 'spec-exists', { path: PETSTORE })));
    expect(one('spec-name-input')).not.toBeNull();
  });

  it('ac24_h_the_open_spec_count_comes_from_the_live_lint_not_spec_list', async () => {
    await openApiDesign({ handlers: { spec_lint: () => specLint({ errors: 0, warnings: 0, problems: [] }) } });
    await waitFor(() => expect(rowOf(USERS)?.getAttribute('aria-selected')).toBe('true'));
    lint.set(specLint({ errors: 0, warnings: 0, problems: [] }));
    await waitFor(() => expect(countOf(USERS)).toBeNull());
    lint.set(specLint({ errors: 2, warnings: 3, hints: 4 }));
    await waitFor(() => expect(text(countOf(USERS))).toBe('5'));
    const label = tr('en', 'apidesign-spec-count', { count: 5 });
    expect(countOf(USERS)?.title).toBe(label);
    expect(countOf(USERS)?.getAttribute('aria-label')).toBe(label);
  });
});
