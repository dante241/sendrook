// The spec editor over the fixture GUI: its CodeMirror language and label, autosave 800 ms after the last
// edit with the held revision, Save / blur / close flushing at once, the menu's Undo / Redo / Close,
// save errors, switching specs, the list refresh after a save; a spec changed or deleted on disk (clean
// buffer reloads in place, edited buffer gets a bar); live lint 300 ms after the last edit with gutter
// markers, line classes and the toolbar summary.
//
// | Clause      | Tests |
// | AC-25.a–i   | ac25_* |
// | AC-26.a–g   | ac26_* |
// | AC-27.a–f   | ac27_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { specs } from '../../../src/lib/stores/apidesign';
import {
  PETSTORE,
  USERS,
  USERS_TEXT,
  calls,
  closeApiDesign,
  closeRequested,
  cursor,
  editorReady,
  editorText,
  editorView,
  entry,
  errorInfo,
  find,
  languageName,
  linesWithClass,
  markers,
  menu,
  one,
  openApiDesign,
  order,
  problem,
  rowOf,
  setCursor,
  settle,
  specChanged,
  specLint,
  specList,
  text,
  tr,
  typeAtEnd,
  type ApiDesignOptions,
} from './helpers';

afterEach(closeApiDesign);

/** Waits longer than the 800 ms autosave delay. */
const AFTER_AUTOSAVE = 1100;

async function openUsers(opts: ApiDesignOptions = {}) {
  await openApiDesign(opts);
  await editorReady();
}

const DISK = 'openapi: 3.1.0\n';

describe('AC-25 editing and saving', () => {
  it('ac25_a_editor_is_labelled_and_yaml_for_yaml_json_for_json', async () => {
    await openUsers();
    const label = tr('en', 'apidesign-editor-label', { name: 'users.openapi.yaml' });
    const host = one('spec-editor')!;
    const labels = [host, ...host.querySelectorAll('[aria-label]')].map((el) => el.getAttribute('aria-label'));
    expect(labels).toContain(label);
    expect(languageName()).toBe('yaml');
    await closeApiDesign();

    const json = 'specs/users.json';
    await openApiDesign({
      handlers: {
        spec_list: () => [entry(json, 'users.json')],
        spec_read: ({ path }) => ({ path, text: '{"openapi": "3.1.0"}\n', revision: 'r1' }),
      },
    });
    await editorReady();
    expect(languageName()).toBe('json');
  });

  it('ac25_b_one_save_800_ms_after_typing_with_the_held_revision_then_the_new_one', async () => {
    await openUsers();
    typeAtEnd('x');
    await settle(500);
    expect(calls('spec_save')).toEqual([]);
    await waitFor(() => expect(calls('spec_save')).toHaveLength(1), { timeout: 1500 });
    expect(calls('spec_save')[0]).toEqual({ path: USERS, text: `${USERS_TEXT}x`, expectedRevision: 'r1' });
    typeAtEnd('y');
    await waitFor(() => expect(calls('spec_save')).toHaveLength(2), { timeout: 1500 });
    expect(calls('spec_save')[1]).toEqual({ path: USERS, text: `${USERS_TEXT}xy`, expectedRevision: 'r2' });
  });

  it('ac25_c_five_characters_in_300_ms_save_once', async () => {
    await openUsers();
    for (const c of 'abcde') {
      typeAtEnd(c);
      await settle(60);
    }
    await settle(AFTER_AUTOSAVE);
    expect(calls('spec_save')).toEqual([{ path: USERS, text: `${USERS_TEXT}abcde`, expectedRevision: 'r1' }]);
  });

  it('ac25_d_menu_save_saves_at_once', async () => {
    await openUsers();
    typeAtEnd('x');
    await menu('save');
    await waitFor(() => expect(calls('spec_save')).toHaveLength(1), { timeout: 300 });
  });

  it('ac25_d_blur_saves_at_once', async () => {
    await openUsers();
    editorView().focus();
    typeAtEnd('x');
    await fireEvent.blur(editorView().contentDOM);
    await fireEvent.focusOut(editorView().contentDOM);
    await waitFor(() => expect(calls('spec_save')).toHaveLength(1), { timeout: 300 });
  });

  it('ac25_d_close_requested_saves_before_window_close', async () => {
    await openUsers({ handlers: { spec_save: () => settle(100).then(() => 'r2') } });
    typeAtEnd('x');
    await closeRequested();
    await waitFor(() => expect(calls('window_close')).toHaveLength(1), { timeout: 1000 });
    expect(order.indexOf('spec_save:done')).toBeGreaterThan(-1);
    expect(order.indexOf('spec_save:done')).toBeLessThan(order.indexOf('window_close'));
  });

  it('ac25_e_nothing_changed_never_calls_spec_save', async () => {
    await openUsers();
    await menu('save');
    await fireEvent.blur(editorView().contentDOM);
    await closeRequested();
    await waitFor(() => expect(calls('window_close')).toHaveLength(1));
    await settle(AFTER_AUTOSAVE);
    expect(calls('spec_save')).toEqual([]);
  });

  it('ac25_f_menu_undo_redo_act_in_codemirror_and_close_tab_closes', async () => {
    const exec = vi.fn(() => true);
    Object.defineProperty(document, 'execCommand', { value: exec, configurable: true });
    await openUsers();
    editorView().focus();
    typeAtEnd('x');
    await menu('undo');
    await waitFor(() => expect(editorText()).toBe(USERS_TEXT));
    await menu('redo');
    await waitFor(() => expect(editorText()).toBe(`${USERS_TEXT}x`));
    expect(exec).not.toHaveBeenCalled();
    await menu('close-tab');
    await waitFor(() => expect(calls('window_close')).toHaveLength(1));
  });

  it('ac25_f_app_commands_go_to_the_main_window', async () => {
    await openUsers();
    await menu('open-settings');
    await waitFor(() => expect(calls('window_run_command')).toEqual([{ command: 'open-settings' }]));
  });

  it('ac25_g_a_save_error_other_than_changed_on_disk_shows_spec_save_error_by_code', async () => {
    await openUsers({
      handlers: {
        spec_save: () => {
          throw errorInfo('spec.too_large', { bytes: '2000000', max: '1048576' });
        },
      },
    });
    typeAtEnd('x');
    await menu('save');
    const alert = await find('spec-save-error');
    expect(text(alert)).toContain(tr('en', 'spec-too_large', { bytes: '2000000', max: '1048576' }));
    expect(one('spec-changed-bar')).toBeNull();
  });

  it('ac25_h_switching_spec_while_editing_saves_the_old_one_before_reading_the_new_one', async () => {
    await openUsers();
    typeAtEnd('x');
    await fireEvent.click(rowOf(PETSTORE)!);
    await waitFor(() => expect(calls('spec_read')).toContainEqual({ path: PETSTORE }));
    expect(calls('spec_save')).toEqual([{ path: USERS, text: `${USERS_TEXT}x`, expectedRevision: 'r1' }]);
    const saved = order.indexOf('spec_save');
    const read = order.lastIndexOf('spec_read');
    expect(saved).toBeGreaterThan(-1);
    expect(saved).toBeLessThan(read);
  });

  it('ac25_i_a_successful_save_and_a_change_of_the_open_spec_refresh_spec_list_once', async () => {
    let saved = false;
    await openUsers({
      handlers: {
        spec_list: () => {
          const [users, pet] = specList();
          return [{ ...users, collections: [{ collection: 'c1', name: 'Pets API', stale: saved }] }, pet];
        },
        spec_save: () => {
          saved = true;
          return 'r2';
        },
      },
    });
    await settle(100);
    const before = calls('spec_list').length;
    typeAtEnd('x');
    await menu('save');
    await waitFor(() => expect(calls('spec_list')).toHaveLength(before + 1));
    await waitFor(() => expect(get(specs).find((s) => s.path === USERS)?.collections[0]?.stale).toBe(true));
    await settle(200);
    expect(calls('spec_list')).toHaveLength(before + 1);

    await specChanged(USERS, 'r9');
    await waitFor(() => expect(calls('spec_list')).toHaveLength(before + 2));
    await settle(200);
    expect(calls('spec_list')).toHaveLength(before + 2);
  });
});

describe('AC-26 changed or deleted on disk', () => {
  /** The users spec whose `spec_read` answers `DISK` at `r9` once `onDisk` is set. */
  function diskWorld() {
    const state = { onDisk: false };
    return {
      state,
      opts: {
        handlers: {
          spec_read: ({ path }: { path: string }) => (state.onDisk ? { path, text: DISK, revision: 'r9' } : { path, text: USERS_TEXT, revision: 'r1' }),
        },
      } satisfies ApiDesignOptions,
    };
  }

  it('ac26_a_a_clean_buffer_reloads_in_place_keeping_the_cursor_cut_to_the_new_length', async () => {
    const w = diskWorld();
    await openUsers(w.opts);
    setCursor(40);
    w.state.onDisk = true;
    await specChanged(USERS, 'r9');
    await waitFor(() => expect(editorText()).toBe(DISK));
    expect(calls('spec_read').at(-1)).toEqual({ path: USERS });
    expect(cursor()).toBe(DISK.length);
    expect(one('spec-changed-bar')).toBeNull();
  });

  it('ac26_b_an_edited_buffer_shows_the_bar_and_reload_drops_the_edits', async () => {
    const w = diskWorld();
    await openUsers(w.opts);
    typeAtEnd('x');
    w.state.onDisk = true;
    const reads = calls('spec_read').length;
    await specChanged(USERS, 'r9');
    await find('spec-changed-bar');
    expect(editorText()).toBe(`${USERS_TEXT}x`);
    await fireEvent.click(one('spec-changed-reload')!);
    await waitFor(() => expect(editorText()).toBe(DISK));
    expect(calls('spec_read').length).toBeGreaterThan(reads);
    await waitFor(() => expect(one('spec-changed-bar')).toBeNull());
  });

  it('ac26_c_keep_mine_saves_my_text_over_the_event_revision', async () => {
    const w = diskWorld();
    await openUsers(w.opts);
    typeAtEnd('x');
    w.state.onDisk = true;
    await specChanged(USERS, 'r9');
    await fireEvent.click(await find('spec-changed-keep'));
    await waitFor(() => expect(calls('spec_save')).toEqual([{ path: USERS, text: `${USERS_TEXT}x`, expectedRevision: 'r9' }]));
    expect(editorText()).toBe(`${USERS_TEXT}x`);
  });

  it('ac26_d_deleted_on_disk_offers_save_again_with_a_null_revision', async () => {
    await openUsers();
    await specChanged(USERS, null);
    await find('spec-deleted-bar');
    await fireEvent.click(one('spec-deleted-save')!);
    await waitFor(() => expect(calls('spec_save')).toEqual([{ path: USERS, text: USERS_TEXT, expectedRevision: null }]));
  });

  it('ac26_d_close_closes_the_window_when_it_was_the_only_spec', async () => {
    await openUsers({ handlers: { spec_list: () => [specList()[0]] } });
    await specChanged(USERS, null);
    await fireEvent.click(await find('spec-deleted-close'));
    await waitFor(() => expect(calls('window_close')).toHaveLength(1));
  });

  it('ac26_d_close_opens_another_spec_when_there_is_one', async () => {
    let list = specList();
    await openUsers({ handlers: { spec_list: () => list } });
    list = [specList()[1]];
    await specChanged(USERS, null);
    await fireEvent.click(await find('spec-deleted-close'));
    await waitFor(() => expect(calls('spec_read')).toContainEqual({ path: PETSTORE }));
    expect(calls('window_close')).toEqual([]);
  });

  it('ac26_e_a_changed_on_disk_save_error_shows_the_bar_and_reload_drops_the_edits', async () => {
    const w = diskWorld();
    await openUsers({
      handlers: {
        ...w.opts.handlers,
        spec_save: () => {
          throw errorInfo('spec.changed_on_disk', { path: USERS });
        },
      },
    });
    typeAtEnd('x');
    w.state.onDisk = true;
    await menu('save');
    await find('spec-changed-bar');
    expect(one('spec-save-error')).toBeNull();
    await fireEvent.click(one('spec-changed-reload')!);
    await waitFor(() => expect(editorText()).toBe(DISK));
  });

  it('ac26_e_keep_mine_without_an_event_reads_the_revision_then_saves_my_text', async () => {
    const w = diskWorld();
    let refuse = true;
    await openUsers({
      handlers: {
        ...w.opts.handlers,
        spec_save: () => {
          if (refuse) throw errorInfo('spec.changed_on_disk', { path: USERS });
          return 'r10';
        },
      },
    });
    typeAtEnd('x');
    w.state.onDisk = true;
    await menu('save');
    await find('spec-changed-bar');
    refuse = false;
    const reads = calls('spec_read').length;
    await fireEvent.click(one('spec-changed-keep')!);
    await waitFor(() => expect(calls('spec_save')).toHaveLength(2));
    expect(calls('spec_read')).toHaveLength(reads + 1);
    expect(calls('spec_save')[1]).toEqual({ path: USERS, text: `${USERS_TEXT}x`, expectedRevision: 'r9' });
    expect(editorText()).toBe(`${USERS_TEXT}x`);
    expect(order.lastIndexOf('spec_read')).toBeLessThan(order.lastIndexOf('spec_save'));
  });

  it('ac26_e_keep_mine_after_an_event_uses_the_latest_event_revision', async () => {
    let refuse = true;
    await openUsers({
      handlers: {
        spec_save: () => {
          if (refuse) throw errorInfo('spec.changed_on_disk', { path: USERS });
          return 'r10';
        },
      },
    });
    typeAtEnd('x');
    await menu('save');
    await find('spec-changed-bar');
    await specChanged(USERS, 'r7');
    await specChanged(USERS, 'r8');
    refuse = false;
    const reads = calls('spec_read').length;
    await fireEvent.click(one('spec-changed-keep')!);
    await waitFor(() => expect(calls('spec_save')).toHaveLength(2));
    expect(calls('spec_save')[1]).toEqual({ path: USERS, text: `${USERS_TEXT}x`, expectedRevision: 'r8' });
    expect(calls('spec_read')).toHaveLength(reads);
  });

  it('ac26_f_no_autosave_while_a_bar_is_shown', async () => {
    const w = diskWorld();
    await openUsers(w.opts);
    typeAtEnd('x');
    w.state.onDisk = true;
    await specChanged(USERS, 'r9');
    await find('spec-changed-bar');
    typeAtEnd('y');
    await settle(AFTER_AUTOSAVE);
    expect(calls('spec_save')).toEqual([]);
  });

  it('ac26_g_an_event_with_the_held_revision_is_ignored_and_another_spec_only_refreshes_the_list', async () => {
    await openUsers();
    const reads = calls('spec_read').length;
    await specChanged(USERS, 'r1');
    await settle(200);
    expect(calls('spec_read')).toHaveLength(reads);
    expect(one('spec-changed-bar')).toBeNull();

    const lists = calls('spec_list').length;
    typeAtEnd('x');
    await specChanged(PETSTORE, 'r5');
    await waitFor(() => expect(calls('spec_list')).toHaveLength(lists + 1));
    expect(calls('spec_read')).toHaveLength(reads);
    expect(one('spec-changed-bar')).toBeNull();
    expect(editorText()).toBe(`${USERS_TEXT}x`);
  });
});

describe('AC-27 live lint', () => {
  it('ac27_a_lint_runs_300_ms_after_the_last_edit_once', async () => {
    await openUsers();
    await settle(400);
    const before = calls('spec_lint').length;
    typeAtEnd('a');
    await settle(100);
    typeAtEnd('b');
    await settle(100);
    typeAtEnd('c');
    await settle(150);
    expect(calls('spec_lint')).toHaveLength(before);
    await waitFor(() => expect(calls('spec_lint')).toHaveLength(before + 1), { timeout: 1000 });
    expect(calls('spec_lint').at(-1)).toEqual({ text: `${USERS_TEXT}abc` });
    await settle(400);
    expect(calls('spec_lint')).toHaveLength(before + 1);
  });

  it('ac27_b_an_older_answer_arriving_last_is_dropped', async () => {
    const newer = specLint({ errors: 1, warnings: 0, problems: [problem({ severity: 'error', code: 'spec.operation_no_responses', line: 2, column: 1 })] });
    await openUsers({
      handlers: {
        spec_lint: ({ text }) => {
          if (text.endsWith('a')) return settle(600).then(() => specLint());
          if (text.endsWith('ab')) return newer;
          return specLint();
        },
      },
    });
    await settle(400);
    typeAtEnd('a');
    await settle(400);
    typeAtEnd('b');
    await settle(1200);
    expect(markers().map((m) => [m.dataset.severity, m.dataset.line])).toEqual([['error', '2']]);
  });

  it('ac27_c_fixture_lint_marks_lines_8_14_17_in_the_gutter', async () => {
    await openUsers();
    await waitFor(() => expect(markers()).toHaveLength(3));
    const got = markers()
      .map((m) => ({ severity: m.dataset.severity, line: m.dataset.line, text: text(m) }))
      .sort((a, b) => Number(a.line) - Number(b.line));
    expect(got).toEqual([
      { severity: 'warning', line: '8', text: '▲ 8' },
      { severity: 'error', line: '14', text: '● 14' },
      { severity: 'warning', line: '17', text: '▲ 17' },
    ]);
  });

  it('ac27_c_a_hint_has_no_marker', async () => {
    await openUsers({
      handlers: { spec_lint: () => specLint({ errors: 0, warnings: 0, hints: 1, problems: [problem({ severity: 'hint', line: 3 })] }) },
    });
    await settle(800);
    expect(markers()).toEqual([]);
  });

  it('ac27_d_problem_lines_carry_error_and_warning_classes', async () => {
    await openUsers();
    await waitFor(() => expect(linesWithClass('cm-spec-line-error')).toEqual([14]));
    expect(linesWithClass('cm-spec-line-warning').sort((a, b) => a - b)).toEqual([8, 17]);
  });

  it('ac27_e_subtitle_summarises_the_lint_with_plurals', async () => {
    await openUsers();
    await waitFor(() => expect(text(one('apidesign-subtitle'))).toBe('OpenAPI 3.1 · 4 paths · 2 warnings, 1 error'));
    await closeApiDesign();
    await openUsers({ handlers: { spec_lint: () => specLint({ paths: 1, warnings: 1, errors: 0 }) } });
    await waitFor(() => expect(text(one('apidesign-subtitle'))).toBe('OpenAPI 3.1 · 1 path · 1 warning, 0 errors'));
  });

  it.each([null, '3.2.0', '2.0'])('ac27_f_version_%s_is_not_an_openapi_document', async (version) => {
    await openUsers({ handlers: { spec_lint: () => specLint({ version }) } });
    await waitFor(() => expect(text(one('apidesign-subtitle'))).toBe(tr('en', 'apidesign-subtitle-invalid')));
    expect(text(one('apidesign-title'))).toBe('users.openapi.yaml');
  });
});
