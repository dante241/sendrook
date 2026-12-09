// Save-as-example dialog (AC-14.a dialog part, AC-14.b, AC-14.c, AC-14.f) and the example list of a
// request (AC-14.d rename, delete, open), rendered directly with a mocked engine.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ExampleSummary_Serialize } from '../../bindings';
import { setLang, t, tCode } from '../../i18n';
import { notify } from '../../stores/notify';
import { calls, mockCommands } from '../../../test/ipc-mock';
import ExampleList from './ExampleList.svelte';
import SaveExampleDialog from './SaveExampleDialog.svelte';

type Json = any;

const REQ = '01HXEXAMR00000000000000R1';
const SNAPSHOT = '01HXEXAMS00000000000000S1';
const OK = '01HXEXAME00000000000000E1';
const MISSING = '01HXEXAME00000000000000E2';

const byTestId = (id: string, root: ParentNode = document) => Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const one = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);

async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id, root);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

const settle = (ms = 20) => new Promise((r) => setTimeout(r, ms));

/** `name` argument of a command call, whether sent camelCase or snake_case. */
function arg(call: Json, snake: string): unknown {
  const camel = snake.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());
  return camel in call ? call[camel] : call[snake];
}

function summary(id: string, name: string, status: number): ExampleSummary_Serialize {
  return { id, request_id: REQ, name, status, body: { len: 2, mime: 'application/json', is_text: true, wire_len: null } };
}

async function typeInto(el: HTMLElement, value: string) {
  el.focus();
  await fireEvent.input(el, { target: { value } });
  await fireEvent.change(el, { target: { value } });
}

let examples: ExampleSummary_Serialize[];

function backend(extra: Record<string, (a: Json) => unknown> = {}) {
  mockCommands({
    example_save: (a: Json) => ({ summary: summary(OK, a.name, 200), stripped_headers: [] }),
    example_list: () => examples,
    example_rename: (a: Json) => {
      const found = examples.find((e) => e.id === a.id)!;
      return { ...found, name: a.name };
    },
    example_delete: () => ({ undo: 1, warnings: [] }),
    ...extra,
  });
}

beforeEach(() => {
  setLang('en');
  notify.clear();
  examples = [summary(OK, 'Success', 200), summary(MISSING, 'Not found', 404)];
  backend();
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function dialog(onclose = vi.fn(), status = 200, reason = 'OK') {
  render(SaveExampleDialog, { requestId: REQ, snapshotId: SNAPSHOT, status, reason, onclose });
  return onclose;
}

describe('AC-14.a save dialog', () => {
  it('ac14_a_default_name_is_status_and_reason', async () => {
    dialog();
    const d = await find('example-save-dialog');
    expect((one('example-name', d) as HTMLInputElement).value).toBe('200 OK');
  });

  it('ac14_a_default_name_follows_the_response', async () => {
    dialog(vi.fn(), 404, 'Not Found');
    const d = await find('example-save-dialog');
    expect((one('example-name', d) as HTMLInputElement).value).toBe('404 Not Found');
  });

  // D54(4): khoá `docs-example-warning` (en + vi) is the workspace-storage warning shown in the dialog.
  it.each(['en', 'vi'])('ac14_a_warns_that_the_data_is_stored_in_the_workspace_%s', async (lang) => {
    setLang('en');
    const english = t('docs-example-warning');
    setLang(lang);
    dialog();
    const d = await find('example-save-dialog');
    const warning = t('docs-example-warning');
    expect(warning).not.toBe('docs-example-warning');
    if (lang !== 'en') expect(warning).not.toBe(english);
    expect(d.textContent).toContain(warning);
  });
});

describe('AC-14.b saving', () => {
  it('ac14_b_saves_the_snapshot_under_the_typed_name', async () => {
    dialog();
    const d = await find('example-save-dialog');
    await typeInto(one('example-name', d)!, 'Success');
    await fireEvent.click(one('example-save-confirm', d)!);
    await waitFor(() => expect(calls('example_save')).toHaveLength(1));
    const call = calls('example_save')[0] as Json;
    // D54: arguments follow bindings.ts `exampleSave(requestId, source, name, keepSensitive)`;
    // the source is `{ type: "snapshot", id }` and `keep_sensitive` defaults to false.
    expect(arg(call, 'request_id')).toBe(REQ);
    expect(call.source).toEqual({ type: 'snapshot', id: SNAPSHOT });
    expect(call.name).toBe('Success');
    expect(arg(call, 'keep_sensitive')).toBe(false);
  });

  it('ac14_b_lists_exactly_the_stripped_headers', async () => {
    backend({
      example_save: (a: Json) => ({ summary: summary(OK, a.name, 200), stripped_headers: ['Set-Cookie', 'Authorization'] }),
    });
    dialog();
    const d = await find('example-save-dialog');
    await fireEvent.click(one('example-save-confirm', d)!);
    const stripped = await find('example-stripped');
    expect(stripped.textContent).toContain('Set-Cookie');
    expect(stripped.textContent).toContain('Authorization');
    expect(stripped.textContent).not.toContain('Content-Type');
  });
});

describe('AC-14.c keeping sensitive headers', () => {
  it('ac14_c_keep_sensitive_is_passed_to_the_save', async () => {
    dialog();
    const d = await find('example-save-dialog');
    await fireEvent.click(one('example-keep-sensitive', d)!);
    await fireEvent.click(one('example-save-confirm', d)!);
    await waitFor(() => expect(calls('example_save')).toHaveLength(1));
    expect(arg(calls('example_save')[0], 'keep_sensitive')).toBe(true);
  });
});

describe('AC-14.f invalid name', () => {
  it('ac14_f_shows_the_translated_error_and_keeps_the_dialog_open', async () => {
    backend({
      example_save: () => {
        throw { code: 'example.invalid_name', message: 'invalid', detail: {} };
      },
    });
    const onclose = dialog();
    const d = await find('example-save-dialog');
    await typeInto(one('example-name', d)!, '   ');
    await fireEvent.click(one('example-save-confirm', d)!);
    const error = await find('example-error');
    expect(error.textContent).toContain(tCode('example.invalid_name'));
    await settle();
    expect(one('example-save-dialog')).not.toBeNull();
    expect(onclose).not.toHaveBeenCalled();
  });

  it('ac14_f_the_error_is_shown_in_the_current_language', async () => {
    setLang('vi');
    backend({
      example_save: () => {
        throw { code: 'example.invalid_name', message: 'invalid', detail: {} };
      },
    });
    dialog();
    const d = await find('example-save-dialog');
    await fireEvent.click(one('example-save-confirm', d)!);
    const error = await find('example-error');
    expect(error.textContent).toContain(tCode('example.invalid_name'));
  });
});

describe('AC-14.d example list', () => {
  async function rows(onopen = vi.fn()) {
    render(ExampleList, { requestId: REQ, onopen });
    const list = await find('example-list');
    await waitFor(() => expect(byTestId('example-row', list)).toHaveLength(2));
    return { list, onopen };
  }

  it('ac14_d_lists_name_and_status_per_example', async () => {
    const { list } = await rows();
    expect(arg(calls('example_list')[0], 'request_id')).toBe(REQ);
    const missing = byTestId('example-row', list).find((r) => r.dataset.id === MISSING)!;
    expect(missing.textContent).toContain('Not found');
    expect(missing.textContent).toContain('404');
    const ok = byTestId('example-row', list).find((r) => r.dataset.id === OK)!;
    expect(ok.textContent).toContain('Success');
    expect(ok.textContent).toContain('200');
  });

  it('ac14_d_rename_inline_calls_example_rename', async () => {
    const { list } = await rows();
    const row = byTestId('example-row', list).find((r) => r.dataset.id === MISSING)!;
    await fireEvent.click(one('example-rename', row)!);
    const input = await waitFor(() => {
      const el = row.querySelector<HTMLInputElement>('input');
      if (!el) throw new Error('no inline rename input');
      return el;
    });
    await typeInto(input, 'Missing user');
    await fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(calls('example_rename')).toEqual([{ id: MISSING, name: 'Missing user' }]));
    await waitFor(() => {
      const again = byTestId('example-row', list).find((r) => r.dataset.id === MISSING)!;
      expect(again.textContent).toContain('Missing user');
    });
  });

  it('ac14_d_clicking_a_row_opens_the_example', async () => {
    const { list, onopen } = await rows();
    const row = byTestId('example-row', list).find((r) => r.dataset.id === OK)!;
    await fireEvent.click(row);
    expect(onopen).toHaveBeenCalledWith(OK);
  });

  it('ac09_c_delete_asks_nothing_and_undo_restores_the_example_once', async () => {
    const confirm = vi.spyOn(window, 'confirm');
    backend({
      example_delete: () => ({ undo: 7, warnings: [] }),
      example_restore: () => examples[0],
    });
    const { list } = await rows();
    const row = byTestId('example-row', list).find((r) => r.dataset.id === OK)!;
    await fireEvent.click(one('example-delete', row)!);
    await waitFor(() => expect(calls('example_delete')).toEqual([{ id: OK }]));
    await waitFor(() => expect(byTestId('example-row', list).map((r) => r.dataset.id)).toEqual([MISSING]));
    expect(confirm).not.toHaveBeenCalled();
    expect(document.querySelector('[role="alertdialog"]')).toBeNull();
    const status = get(notify.current)!;
    expect(status.key).toBe('notify-example-deleted');
    expect(t(status.key, status.args)).toContain('Success');
    expect(notify.undoLatest()).toBe(true);
    await waitFor(() => expect(calls('example_restore')).toEqual([{ undo: 7 }]));
    await waitFor(() => expect(byTestId('example-row', list).map((r) => r.dataset.id)).toContain(OK));
  });

  it('ac09_c_a_delete_that_skipped_the_trash_says_so_and_keeps_undo', async () => {
    backend({
      example_delete: () => ({ undo: 3, warnings: [{ code: 'workspace.trash_unavailable', args: { path: 'list.example.yaml' }, message: 'no trash' }] }),
    });
    const { list } = await rows();
    const row = byTestId('example-row', list).find((r) => r.dataset.id === MISSING)!;
    await fireEvent.click(one('example-delete', row)!);
    await waitFor(() => expect(get(notify.current)).not.toBeNull());
    const status = get(notify.current)!;
    const message = t(status.key, status.args);
    expect(message).toContain('Not found');
    expect(message).toContain(tCode('workspace.trash_unavailable', { path: 'list.example.yaml' }));
    expect(status.undo).toBeDefined();
  });
});
