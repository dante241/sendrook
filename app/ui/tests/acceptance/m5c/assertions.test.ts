// The "Assertions (no code)" table of a request's Scripts tab and assertion rows in the Tests tab:
// rows (toggle, Target + parameter + Choose…, Check, Expected, add, delete, drag), every change sent as
// `request_edit` `{Assertions: <whole list>}`, no table in collection / folder settings, translated
// reasons, plus the `assertions-*` strings.
//
// | Clause  | Tests |
// | AC-12.a | ac12_a_table_under_the_request_scripts, ac12_a_no_table_in_collection_settings |
// | AC-12.b | ac12_b_add_sends_the_whole_list |
// | AC-12.c | ac12_c_six_targets_parameter_and_choose_file |
// | AC-12.d | ac12_d_six_checks_schema_rows_locked |
// | AC-12.e | ac12_e_toggle_delete_and_drag |
// | AC-12.f | ac12_f_tests_tab_source_and_translated_reason |
// | AC-28.b | ac28_b_assertion_keys_en_vi_parity |
// | AC-28.c | ac28_c_reason_and_table_in_vi |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ID, byTestId, calls, one, openRequest, showResponse, tr, userSettings, type Json } from '../harness';
import { configure, sections } from '../m3b/helpers';
import { bootShop, choose, click, find, selectOf, settle, shopRequests, text } from '../m4r/helpers';
import { testResult, testsView } from '../m5a/helpers';
import { disabled, drag, keys, source } from './helpers';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn(), ask: vi.fn(), message: vi.fn(), confirm: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

beforeEach(() => {
  for (const f of Object.values(dialog)) f.mockReset();
});

const row = (target: Json, op: string, expected: string, enabled = true): Json => ({ target, op, expected, enabled });
const THREE = [
  row({ kind: 'status' }, 'eq', '200'),
  row({ kind: 'header', name: 'Content-Type' }, 'contains', 'json'),
  row({ kind: 'json_path', path: '$.id' }, 'eq', '7'),
];

/** Shop with `List users` carrying `assertions`; `request_edit` keeps an `Assertions` edit. */
async function table(assertions: Json[] = THREE, lang = 'en', extra: Json = {}): Promise<HTMLElement> {
  const requests = shopRequests();
  for (const id of Object.keys(requests)) requests[id] = { ...requests[id], assertions: [] };
  requests[ID.list] = { ...requests[ID.list], assertions };
  const drafts: Record<string, Json> = {};
  await bootShop({
    requests,
    settings: userSettings({ onboarding_seen: true, language: lang }),
    handlers: {
      request_edit: (a: Json) => {
        const base = drafts[a.id] ?? requests[a.id];
        drafts[a.id] = a.edit.Assertions ? { ...base, assertions: a.edit.Assertions } : base;
        return { request: drafts[a.id], dirty: true, conflict: null };
      },
      request_get: (a: Json) => ({ request: drafts[a.id] ?? requests[a.id], dirty: Boolean(drafts[a.id]), conflict: null }),
      ...extra,
    },
  });
  await openRequest(ID.list, true);
  await click('req-tab-scripts');
  return find('assertions-table');
}

const rows = () => byTestId('assertion-row');

async function edits(): Promise<Json[]> {
  return (calls('request_edit' as never) as Json[]).filter((c) => c.edit?.Assertions);
}

async function lastList(): Promise<Json[]> {
  await waitFor(async () => expect((await edits()).length).toBeGreaterThan(0));
  const all = await edits();
  return all[all.length - 1].edit.Assertions;
}

function field(testid: string, r: HTMLElement): HTMLInputElement {
  const el = one(testid, r)!;
  return (el instanceof HTMLInputElement ? el : el.querySelector('input')) as HTMLInputElement;
}

describe('assertions table', () => {
  it('ac12_a_table_under_the_request_scripts', async () => {
    const t = await table();
    const panel = await find('scripts-panel');
    expect(panel.contains(t)).toBe(true);
    const editor = one('scripts-editor', panel)!;
    expect(editor.compareDocumentPosition(t) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(rows()).toHaveLength(3);
  });

  it('ac12_a_no_table_in_collection_settings', async () => {
    await table();
    const dlg = await configure(ID.users);
    const s = sections(dlg);
    await fireEvent.click(s[s.length > 3 ? 3 : s.length - 1]);
    await settle(60);
    expect(one('assertions-table', dlg)).toBeNull();
  });

  it('ac12_b_add_sends_the_whole_list', async () => {
    await table([]);
    await click('assertion-add');
    expect(await lastList()).toEqual([row({ kind: 'status' }, 'eq', '')]);
    await waitFor(() => expect(rows()).toHaveLength(1));
    await fireEvent.input(field('assertion-expected', rows()[0]), { target: { value: '201' } });
    await fireEvent.change(field('assertion-expected', rows()[0]), { target: { value: '201' } });
    await waitFor(async () => expect(await lastList()).toEqual([row({ kind: 'status' }, 'eq', '201')]));
  });

  it('ac12_c_six_targets_parameter_and_choose_file', async () => {
    dialog.open.mockResolvedValue('/w/schemas/order.json');
    await table([row({ kind: 'status' }, 'eq', '200')], 'en', { workspace_relative_path: () => 'schemas/order.json' });
    const target = one('assertion-target', rows()[0])!;
    expect(Array.from(selectOf(target).options).map((o) => text(o))).toEqual(['Status', 'Header', 'Response time', 'JSONPath', 'JSON Schema', 'OpenAPI']);
    expect(one('assertion-param', rows()[0])).toBeNull();
    const value = (label: string) => Array.from(selectOf(one('assertion-target', rows()[0])!).options).find((o) => text(o) === label)!.value;

    await choose(one('assertion-target', rows()[0])!, value('Header'));
    await waitFor(() => expect(one('assertion-param', rows()[0])).not.toBeNull());
    expect((await lastList())[0].target.kind).toBe('header');

    await choose(one('assertion-target', rows()[0])!, value('JSON Schema'));
    await click('assertion-choose-file', rows()[0]);
    await waitFor(async () => expect((await lastList())[0].target).toEqual({ kind: 'schema', path: 'schemas/order.json' }));
  });

  it('ac12_d_six_checks_schema_rows_locked', async () => {
    await table([row({ kind: 'status' }, 'eq', '200'), row({ kind: 'openapi', path: 'specs/orders.yaml' }, 'eq', '')]);
    const op = selectOf(one('assertion-op', rows()[0])!);
    expect(Array.from(op.options).map((o) => text(o))).toEqual(['==', '!=', '>', '<', 'contains', 'matches']);
    const spec = rows()[1];
    expect(text(one('assertion-op', spec)!)).toContain('is valid');
    const opEl = one('assertion-op', spec)!;
    const ctrl = opEl.matches('select, button, input') ? opEl : opEl.querySelector('select, button, input');
    expect(ctrl === null || disabled(ctrl)).toBe(true);
    const expected = field('assertion-expected', spec);
    expect(expected.disabled || expected.readOnly).toBe(true);
    expect(expected.value).toBe('');
  });

  it('ac12_e_toggle_delete_and_drag', async () => {
    await table();
    await fireEvent.click(one('assertion-toggle', rows()[1])!.querySelector('input') ?? one('assertion-toggle', rows()[1])!);
    await waitFor(async () => expect((await lastList()).map((r: Json) => r.enabled)).toEqual([true, false, true]));

    await drag(rows(), 2, 0);
    await waitFor(async () => expect((await lastList()).map((r: Json) => r.target.kind)).toEqual(['json_path', 'status', 'header']));

    await fireEvent.click(one('assertion-delete', rows()[0])!);
    await waitFor(async () => expect((await lastList()).map((r: Json) => r.target.kind)).toEqual(['status', 'header']));
    await waitFor(() => expect(rows()).toHaveLength(2));
  });
});

// ---------------------------------------------------------------- Tests tab

function assertionTests(): Json[] {
  return [
    testResult('Status == 200', false, {
      source: 'assertion',
      error: 'expected 200, got 404',
      reason: { code: 'assert.mismatch', args: { op: '==', expected: '200', actual: '404' }, message: 'expected 200, got 404' },
    }),
    testResult('$.id == 7', false, { source: 'assertion', error: 'no node at $.id' }),
  ];
}

async function testsRows(lang: string): Promise<HTMLElement[]> {
  await bootShop({ settings: userSettings({ onboarding_seen: true, language: lang }) });
  await showResponse(ID.list, testsView(assertionTests(), { status: 404, reason: 'Not Found' }));
  await click('resp-tab-tests');
  await find('tests-panel');
  return waitFor(() => {
    const r = byTestId('tests-row');
    if (r.length < 2) throw new Error('rows');
    return r;
  });
}

describe('assertion results', () => {
  it('ac12_f_tests_tab_source_and_translated_reason', async () => {
    const [mismatch, noReason] = await testsRows('en');
    expect(text(mismatch)).toContain('Assertion');
    expect(text(mismatch)).toContain(tr('en', 'assert-mismatch', { op: '==', expected: '200', actual: '404' }));
    expect(text(noReason)).toContain('no node at $.id');
  });

  it('ac28_c_reason_and_table_in_vi', async () => {
    const [mismatch] = await testsRows('vi');
    const vi = tr('vi', 'assert-mismatch', { op: '==', expected: '200', actual: '404' });
    expect(vi).not.toBe(tr('en', 'assert-mismatch', { op: '==', expected: '200', actual: '404' }));
    expect(text(mismatch)).toContain(vi);
  });

  it('ac28_b_assertion_keys_en_vi_parity', () => {
    const en = keys('en', 'editor.ftl').filter((k) => k.startsWith('assertions-'));
    const vi = keys('vi', 'editor.ftl').filter((k) => k.startsWith('assertions-'));
    expect(en.length).toBeGreaterThan(0);
    expect(new Set(vi)).toEqual(new Set(en));
    for (const k of en) {
      expect(source('en', k)).not.toContain('\u2014');
      expect(source('vi', k)).not.toContain('\u2014');
    }
  });
});
