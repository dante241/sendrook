// The API Design editor in its window: autosave 800 ms after the last edit, Save / blur / close write at
// once, Undo / Redo in the editor (AC-25); a change on disk reloads a clean buffer and asks about one
// with edits not yet written, a removed file asks to save it again or close it (AC-26); the lint markers
// of the GUI fixture in the line-number column (AC-27.a-d).

import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { language } from '@codemirror/language';
import { EditorView } from '@codemirror/view';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import ApiDesignWindow from '../../../ApiDesignWindow.svelte';
import type { SpecEntry_Serialize, SpecLint_Serialize } from '../../bindings';
import { setLang, t, tCode } from '../../i18n';
import { startApiDesignMenuBridge } from '../../menu-bridge';
import { current, lint, openSpec, reveal, revealed, selectedProblem, specs, view } from '../../stores/apidesign';
import { notify } from '../../stores/notify';
import { userSettings } from '../../../test/app-backend';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';

const USERS = 'specs/users.openapi.yaml';
const PETS = 'specs/petstore.json';
const ARTBOARD = [
  'openapi: 3.1.0',
  'info:',
  '  title: Users API',
  '  version: 1.4.0',
  'paths:',
  '  /users:',
  '    get:',
  '      summary: list users',
  '      responses:',
  "        '200':",
  "          $ref: '#/components/responses/UserList'",
  '  /users/{id}:',
  '    delete:',
  '      responses: {}',
  'components:',
  '  responses:',
  '    UserList:',
].join('\n');

const LINT: SpecLint_Serialize = {
  version: '3.1.0',
  paths: 4,
  operations: 5,
  errors: 1,
  warnings: 2,
  hints: 0,
  problems: [
    { line: 8, column: 7, severity: 'warning', code: 'spec.summary_lowercase' },
    { line: 14, column: 7, severity: 'error', code: 'spec.operation_no_responses' },
    { line: 17, column: 5, severity: 'warning', code: 'spec.response_no_description' },
  ].map((p) => ({ ...p, rule: p.code, path: [], end_line: p.line, end_column: p.column + 7, args: {}, message: p.code })) as SpecLint_Serialize['problems'],
};

type Handler = (args: any) => unknown;

let disk: Map<string, { text: string; revision: string }>;
let list: SpecEntry_Serialize[];
/** Spec reads, saves and window closes, in call order. */
let order: string[];
let saved = 0;

function entry(path: string): SpecEntry_Serialize {
  return { path, name: path.split('/').at(-1)!, version: '3.1.0', errors: 0, warnings: 0, revision: disk.get(path)?.revision ?? '', collections: [] };
}

function writeSpec({ path, text }: { path: string; text: string }): string {
  order.push(`save ${path}`);
  const revision = `saved-${++saved}`;
  disk.set(path, { text, revision });
  return revision;
}

/** Opens the window on `USERS` (the GUI fixture) with `PETS` beside it; resolves with its editor. */
async function openWindow(extra: Record<string, Handler> = {}): Promise<EditorView> {
  mockCommands({
    app_info: () => ({
      version: '0',
      system_locale: 'en-US',
      settings_path: '/s',
      data_dir: '/d',
      data_dir_warnings: [],
      history_error: null,
      startup_ms: 1,
      settings_error: null,
      platform: 'macos',
      appearance: null,
    }),
    settings_get: () => ({ settings: userSettings('en'), revision: 0 }),
    'plugin:window|show': () => null,
    spec_list: () => list.map((s) => ({ ...s })),
    mock_server_list: () => [],
    mock_list: () => [],
    spec_read: ({ path }: { path: string }) => {
      order.push(`read ${path}`);
      return { path, ...disk.get(path)! };
    },
    spec_save: writeSpec,
    spec_lint: () => LINT,
    window_close: () => {
      order.push('close');
      return null;
    },
    ...extra,
  } as never);
  window.history.replaceState(null, '', `/?view=apidesign&spec=${encodeURIComponent(USERS)}`);
  render(ApiDesignWindow);
  await vi.advanceTimersByTimeAsync(0);
  return editorOf(USERS);
}

/** The editor once it shows `path`'s text. */
async function editorOf(path: string): Promise<EditorView> {
  return vi.waitFor(() => {
    const dom = document.querySelector<HTMLElement>('[data-testid="spec-editor"] .cm-editor');
    const v = dom && EditorView.findFromDOM(dom);
    if (!v || v.state.doc.toString() !== disk.get(path)?.text) throw new Error(`editor not showing ${path}`);
    return v;
  });
}

function type(v: EditorView, text: string) {
  v.dispatch({ changes: { from: v.state.doc.length, insert: text } });
}

const byTestId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const saves = () => calls('spec_save') as { path: string; text: string; expectedRevision: string | null }[];
const settle = () => vi.advanceTimersByTimeAsync(0);
const menu = (command: string) => emitEvent('menu://command', { command }).then(settle);
const changed = (path: string, revision: string | null) => emitEvent('spec://changed', { path, revision }).then(settle);

let stopBridge: (() => void) | null = null;

beforeEach(async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] });
  setLang('en');
  notify.clear();
  specs.set([]);
  current.set(null);
  lint.set(null);
  view.set('editor');
  selectedProblem.set(null);
  revealed.set(null);
  disk = new Map([
    [USERS, { text: ARTBOARD, revision: 'r1' }],
    [PETS, { text: '{"openapi": "3.0.3"}', revision: 'p1' }],
  ]);
  list = [entry(USERS), entry(PETS)];
  order = [];
  saved = 0;
});

afterEach(() => {
  stopBridge?.();
  stopBridge = null;
  cleanup();
  current.set(null);
  window.history.replaceState(null, '', '/');
  vi.useRealTimers();
});

describe('ac25 spec editor autosave', () => {
  it('ac25_a_labelled_editor_in_yaml_or_json_by_file_name', async () => {
    const v = await openWindow();
    expect(v.contentDOM.getAttribute('aria-label')).toBe(t('apidesign-editor-label', { name: 'users.openapi.yaml' }));
    expect(v.state.facet(language)?.name).toBe('yaml');
    // The YAML key on line 1 is a highlighted token of its own.
    expect(v.contentDOM.querySelector('.cm-line span[class]')?.textContent).toBe('openapi');
    await openSpec(PETS);
    const json = await editorOf(PETS);
    expect(json.state.facet(language)?.name).toBe('json');
    expect(json.contentDOM.getAttribute('aria-label')).toBe(t('apidesign-editor-label', { name: 'petstore.json' }));
  });

  it('ac25_b_one_save_800_ms_after_typing_with_the_held_revision', async () => {
    const v = await openWindow();
    type(v, '\n');
    await vi.advanceTimersByTimeAsync(799);
    expect(saves()).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(saves()).toEqual([{ path: USERS, text: `${ARTBOARD}\n`, expectedRevision: 'r1' }]);
    type(v, '#');
    await vi.advanceTimersByTimeAsync(800);
    expect(saves()[1]).toEqual({ path: USERS, text: `${ARTBOARD}\n#`, expectedRevision: 'saved-1' });
  });

  it('ac25_c_five_characters_in_300_ms_save_once', async () => {
    const v = await openWindow();
    for (const ch of 'abcde') {
      type(v, ch);
      await vi.advanceTimersByTimeAsync(60);
    }
    await vi.advanceTimersByTimeAsync(2000);
    expect(saves()).toEqual([{ path: USERS, text: `${ARTBOARD}abcde`, expectedRevision: 'r1' }]);
  });

  it('ac25_d_menu_save_and_blur_write_at_once_and_close_waits_for_the_save', async () => {
    const v = await openWindow();
    stopBridge = await startApiDesignMenuBridge();
    type(v, 'a');
    await menu('save');
    expect(saves().map((s) => s.text)).toEqual([`${ARTBOARD}a`]);
    type(v, 'b');
    fireEvent.blur(v.contentDOM);
    await settle();
    expect(saves().map((s) => s.text)).toEqual([`${ARTBOARD}a`, `${ARTBOARD}ab`]);
    type(v, 'c');
    await emitEvent('window://close-requested', []);
    await vi.waitFor(() => expect(order).toContain('close'));
    expect(order.slice(-2)).toEqual([`save ${USERS}`, 'close']);
    expect(saves().at(-1)?.text).toBe(`${ARTBOARD}abc`);
  });

  it('ac25_e_nothing_changed_nothing_saved', async () => {
    const v = await openWindow();
    stopBridge = await startApiDesignMenuBridge();
    await menu('save');
    fireEvent.blur(v.contentDOM);
    // Typing then undoing it leaves the text as it was read.
    type(v, 'x');
    v.dispatch({ changes: { from: ARTBOARD.length, to: ARTBOARD.length + 1 } });
    await vi.advanceTimersByTimeAsync(2000);
    await emitEvent('window://close-requested', []);
    await vi.waitFor(() => expect(order).toContain('close'));
    expect(calls('spec_save')).toEqual([]);
  });

  it('ac25_f_menu_undo_redo_act_in_the_editor_and_close_tab_closes', async () => {
    const v = await openWindow();
    stopBridge = await startApiDesignMenuBridge();
    type(v, 'xyz');
    await menu('undo');
    expect(v.state.doc.toString()).toBe(ARTBOARD);
    await menu('redo');
    expect(v.state.doc.toString()).toBe(`${ARTBOARD}xyz`);
    await menu('close-tab');
    expect(calls('window_close')).toHaveLength(1);
  });

  it('ac25_g_a_failed_save_shows_its_error_by_code', async () => {
    const error = { code: 'spec.path_invalid', message: 'bad path', detail: { path: USERS } };
    const v = await openWindow({
      spec_save: () => {
        throw error;
      },
    });
    type(v, 'x');
    await vi.advanceTimersByTimeAsync(800);
    const card = byTestId('spec-save-error');
    expect(card?.textContent).toContain(tCode(error.code, error.detail));
    expect(card?.textContent).toContain(t('apidesign-save-failed', { name: 'users.openapi.yaml' }));
    expect(byTestId('spec-changed-bar')).toBeNull();
  });

  it('ac25_h_switching_spec_saves_the_old_one_before_reading_the_new', async () => {
    const v = await openWindow();
    type(v, 'x');
    order = [];
    await openSpec(PETS);
    await editorOf(PETS);
    expect(order).toEqual([`save ${USERS}`, `read ${PETS}`]);
    expect(saves()).toEqual([{ path: USERS, text: `${ARTBOARD}x`, expectedRevision: 'r1' }]);
  });

  it('ac25_i_a_save_and_a_change_of_the_open_spec_reload_the_list_once', async () => {
    const link = { collection: 'c1', name: 'Users', stale: false };
    list = [{ ...entry(USERS), collections: [link] }, entry(PETS)];
    const v = await openWindow();
    await vi.waitFor(() => expect(get(specs)).toHaveLength(2));
    const before = calls('spec_list').length;
    list = [{ ...entry(USERS), collections: [{ ...link, stale: true }] }, entry(PETS)];
    type(v, 'x');
    await vi.advanceTimersByTimeAsync(800);
    expect(calls('spec_list').length).toBe(before + 1);
    expect(get(specs)[0]?.collections[0]?.stale).toBe(true);
    await changed(USERS, 'outside-1');
    expect(calls('spec_list').length).toBe(before + 2);
  });
});

describe('ac26 spec changed on disk', () => {
  it('ac26_a_clean_buffer_reloads_in_place_keeping_the_cursor', async () => {
    const v = await openWindow();
    v.dispatch({ selection: { anchor: 40 } });
    disk.set(USERS, { text: 'openapi: 3.0.0\n', revision: 'r2' });
    await changed(USERS, 'r2');
    await vi.waitFor(() => expect(v.state.doc.toString()).toBe('openapi: 3.0.0\n'));
    expect(v.state.selection.main.head).toBe(15);
    expect(calls('spec_read')).toEqual([{ path: USERS }, { path: USERS }]);
    expect(byTestId('spec-changed-bar')).toBeNull();
    // The revision read is the one the next save expects.
    type(v, 'x');
    await vi.advanceTimersByTimeAsync(800);
    expect(saves()[0]?.expectedRevision).toBe('r2');
  });

  it('ac26_b_edits_not_written_ask_and_reload_drops_them', async () => {
    const v = await openWindow();
    type(v, 'mine');
    disk.set(USERS, { text: 'theirs\n', revision: 'r2' });
    await changed(USERS, 'r2');
    expect(byTestId('spec-changed-bar')).not.toBeNull();
    byTestId('spec-changed-reload')!.click();
    await vi.waitFor(() => expect(v.state.doc.toString()).toBe('theirs\n'));
    expect(byTestId('spec-changed-bar')).toBeNull();
    await vi.advanceTimersByTimeAsync(2000);
    expect(calls('spec_save')).toEqual([]);
  });

  it('ac26_c_keep_mine_saves_over_the_revision_of_the_event', async () => {
    const v = await openWindow();
    type(v, 'mine');
    await changed(USERS, 'r2');
    byTestId('spec-changed-keep')!.click();
    await settle();
    expect(saves()).toEqual([{ path: USERS, text: `${ARTBOARD}mine`, expectedRevision: 'r2' }]);
    expect(v.state.doc.toString()).toBe(`${ARTBOARD}mine`);
    expect(byTestId('spec-changed-bar')).toBeNull();
  });

  it('ac26_d_deleted_spec_asks_to_save_again', async () => {
    const v = await openWindow();
    type(v, 'mine');
    await changed(USERS, null);
    expect(byTestId('spec-deleted-bar')).not.toBeNull();
    byTestId('spec-deleted-save')!.click();
    await settle();
    expect(saves()).toEqual([{ path: USERS, text: `${ARTBOARD}mine`, expectedRevision: null }]);
    expect(byTestId('spec-deleted-bar')).toBeNull();
  });

  it('ac26_d_deleted_spec_close_opens_another_spec', async () => {
    await openWindow();
    list = [entry(PETS)];
    await changed(USERS, null);
    byTestId('spec-deleted-close')!.click();
    await editorOf(PETS);
    expect(calls('spec_save')).toEqual([]);
    expect(calls('window_close')).toEqual([]);
  });

  it('ac26_d_deleted_only_spec_close_closes_the_window', async () => {
    list = [entry(USERS)];
    await openWindow();
    await vi.waitFor(() => expect(get(specs)).toHaveLength(1));
    list = [];
    await changed(USERS, null);
    byTestId('spec-deleted-close')!.click();
    await vi.waitFor(() => expect(calls('window_close')).toHaveLength(1));
    expect(calls('spec_save')).toEqual([]);
  });

  it('ac26_e_refused_save_keep_mine_reads_the_revision_first', async () => {
    let refuse = true;
    const v = await openWindow({
      spec_save: (args: { path: string; text: string }) => {
        if (refuse) throw { code: 'spec.changed_on_disk', message: 'changed', detail: { path: USERS } };
        return writeSpec(args);
      },
    });
    type(v, 'mine');
    disk.set(USERS, { text: 'theirs\n', revision: 'r7' });
    await vi.advanceTimersByTimeAsync(800);
    expect(byTestId('spec-changed-bar')).not.toBeNull();
    expect(byTestId('spec-save-error')).toBeNull();
    refuse = false;
    order = [];
    byTestId('spec-changed-keep')!.click();
    await vi.waitFor(() => expect(order).toEqual([`read ${USERS}`, `save ${USERS}`]));
    expect(saves().at(-1)).toEqual({ path: USERS, text: `${ARTBOARD}mine`, expectedRevision: 'r7' });
    expect(v.state.doc.toString()).toBe(`${ARTBOARD}mine`);
  });

  it('ac26_e_refused_save_keep_mine_uses_the_latest_event_revision', async () => {
    let refuse = true;
    let release: () => void = () => {};
    const v = await openWindow({
      spec_save: async (args: { path: string; text: string }) => {
        if (!refuse) return writeSpec(args);
        await new Promise<void>((resolve) => (release = resolve));
        throw { code: 'spec.changed_on_disk', message: 'changed', detail: { path: USERS } };
      },
    });
    type(v, 'mine');
    await vi.advanceTimersByTimeAsync(800);
    await changed(USERS, 'r8');
    refuse = false;
    release();
    await vi.waitFor(() => expect(byTestId('spec-changed-bar')).not.toBeNull());
    order = [];
    byTestId('spec-changed-keep')!.click();
    await vi.waitFor(() => expect(order).toEqual([`save ${USERS}`]));
    expect(saves().at(-1)).toEqual({ path: USERS, text: `${ARTBOARD}mine`, expectedRevision: 'r8' });
  });

  it('ac26_f_no_autosave_while_the_bar_asks', async () => {
    const v = await openWindow();
    type(v, 'mine');
    await changed(USERS, 'r2');
    type(v, ' more');
    await vi.advanceTimersByTimeAsync(5000);
    expect(calls('spec_save')).toEqual([]);
    expect(byTestId('spec-changed-bar')).not.toBeNull();
  });

  it('ac26_g_own_revision_is_ignored_and_another_spec_only_reloads_the_list', async () => {
    const v = await openWindow();
    type(v, 'x');
    await vi.advanceTimersByTimeAsync(800);
    const lists = calls('spec_list').length;
    const reads = calls('spec_read').length;
    await changed(USERS, 'saved-1');
    expect(calls('spec_read').length).toBe(reads);
    expect(calls('spec_list').length).toBe(lists);
    await changed(PETS, 'p2');
    await vi.waitFor(() => expect(calls('spec_list').length).toBe(lists + 1));
    expect(calls('spec_read').length).toBe(reads);
    expect(byTestId('spec-changed-bar')).toBeNull();
    expect(v.state.doc.toString()).toBe(`${ARTBOARD}x`);
  });
});

describe('spec editor reveal', () => {
  it('a_reveal_asked_before_the_editor_mounts_moves_the_cursor_once_it_does', async () => {
    reveal(14, 7);
    const v = await openWindow();
    await vi.waitFor(() => expect(v.state.selection.main.head).toBe(v.state.doc.line(14).from + 6));
    expect(get(revealed)).toBeNull();
  });
});

describe('ac27 spec editor lint', () => {
  it('ac27_a_typing_lints_once_300_ms_after_the_last_edit', async () => {
    const v = await openWindow();
    await vi.advanceTimersByTimeAsync(300);
    const before = calls('spec_lint').length;
    for (const ch of 'ab') {
      type(v, ch);
      await vi.advanceTimersByTimeAsync(100);
    }
    type(v, 'c');
    await vi.advanceTimersByTimeAsync(299);
    expect(calls('spec_lint').length).toBe(before);
    await vi.advanceTimersByTimeAsync(1);
    expect(calls('spec_lint').at(-1)).toEqual({ text: `${ARTBOARD}abc` });
    expect(calls('spec_lint').length).toBe(before + 1);
    expect(get(lint)).toEqual(LINT);
  });

  it('ac27_c_d_fixture_markers_and_line_classes', async () => {
    const v = await openWindow();
    await vi.advanceTimersByTimeAsync(300);
    const markers = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="spec-gutter-marker"]'));
    expect(markers.map((m) => [m.dataset.severity, m.dataset.line, m.textContent])).toEqual([
      ['warning', '8', '▲ 8'],
      ['error', '14', '● 14'],
      ['warning', '17', '▲ 17'],
    ]);
    const lines = v.contentDOM.querySelectorAll<HTMLElement>('.cm-line');
    expect(lines[13]!.classList.contains('cm-spec-line-error')).toBe(true);
    expect(lines[7]!.classList.contains('cm-spec-line-warning')).toBe(true);
    expect(lines[16]!.classList.contains('cm-spec-line-warning')).toBe(true);
    markers[1]!.click();
    expect(get(selectedProblem)).toEqual(LINT.problems[1]);
  });
});
