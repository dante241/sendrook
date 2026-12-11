// Comparing stored responses: the Compare mode of the history view (A / B pickers, Body /
// Headers, unified and side-by-side rows, summary, one diff per change, single-entry state)
// and history entries as baselines of the response viewer's compare menu.
//
// | Clause  | Tests |
// | AC-17.a | ac17_a_compare_defaults_to_selected_and_previous_of_same_request |
// | AC-17.b | ac17_b_b_choices_are_other_entries_of_the_request_newest_first |
// | AC-17.c | ac17_c_headers_part_shows_changed_header_count |
// | AC-17.d | ac17_d_unified_rows_mark_delete_and_insert (DOM part; colours are the `history-compare-rows` fidelity region) |
// | AC-17.e | ac17_e_side_by_side_pairs_rows_in_two_scrollable_columns |
// | AC-17.f | ac17_f_summary_counts_and_full_text_hint |
// | AC-17.g | ac17_g_each_change_runs_one_diff |
// | AC-17.h | ac17_h_single_entry_shows_empty_without_diff |
// | AC-18.a | ac18_a_compare_menu_lists_history_entries |
// | AC-18.b | ac18_b_history_baseline_runs_diff |
// | AC-18.c | ac18_c_compare_previous_uses_previous_or_latest_history |
// | AC-18.d | ac18_d_never_sent_request_has_only_none |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { ID, byTestId, callCount, lastCall, one, responseView, reveal, showResponse, type Json } from '../harness';
import { calledTimes, choose, click, find, load, optionValues, selectOf, settle, text } from '../m4r/helpers';
import { H, bootHistory, select, store, summary } from './helpers';

const CURRENT = '01HXACCEPTS0000000000000S2';
const PREVIOUS = '01HXACCEPTS0000000000000S1';

async function compareMode(id: string = H.login): Promise<HTMLElement> {
  await select(id);
  await click('history-mode-compare');
  return find('history-compare');
}

/** Picks the option of control `testid` (a `<select>`, or buttons) whose value or label matches. */
async function pick(testid: string, value: string | RegExp) {
  const el = await find(testid);
  const select = el instanceof HTMLSelectElement ? el : el.querySelector('select');
  if (select) {
    const option = Array.from(select.options).find((o) => (typeof value === 'string' ? o.value === value : value.test(o.textContent ?? '')));
    if (!option) throw new Error(`${testid} has no option ${value}`);
    await choose(select as HTMLSelectElement, option.value);
    return;
  }
  const button = Array.from(el.querySelectorAll<HTMLElement>('button, [role="radio"], [role="tab"]')).find((b) =>
    typeof value === 'string' ? b.dataset.value === value || text(b).toLowerCase() === value : value.test(text(b)),
  );
  if (!button) throw new Error(`${testid} has no choice ${value}`);
  await fireEvent.click(button);
}

describe('history compare', () => {
  it('ac17_a_compare_defaults_to_selected_and_previous_of_same_request', async () => {
    await bootHistory();
    await compareMode();
    expect(selectOf(await find('compare-a')).value).toBe(H.login);
    expect(selectOf(await find('compare-b')).value).toBe(H.login2);
  });

  it('ac17_b_b_choices_are_other_entries_of_the_request_newest_first', async () => {
    await bootHistory();
    await compareMode();
    await waitFor(() => expect(optionValues(one('compare-b')!)).toEqual([H.login2, H.login3]));
    const labels = Array.from(selectOf(one('compare-b')!).options).map((o) => (o.textContent ?? '').replace(/\s+/g, ' ').trim());
    expect(labels[0]).toMatch(/(22:10|10:10).*·.*200/);
    expect(labels[1]).toMatch(/401/);
  });

  it('ac17_b_b_choices_stop_at_per_request', async () => {
    const many = Array.from({ length: 14 }, (_, i) =>
      summary(`01HXACCEPTH00000000000${String(10 + i).padStart(4, '0')}`, { started_unix_ms: new Date(2026, 0, 15, 20, 59 - i).getTime() }),
    );
    await bootHistory(store({ entries: many }));
    await compareMode(many[0].id);
    await waitFor(() => expect(optionValues(one('compare-b')!).length).toBeGreaterThan(0));
    expect(optionValues(one('compare-b')!).length).toBeLessThanOrEqual(10);
  });

  it('ac17_c_headers_part_shows_changed_header_count', async () => {
    await bootHistory();
    await compareMode();
    await pick('compare-part', /Headers/);
    await waitFor(() => expect(text(one('compare-headers-count'))).toContain('1'));
    expect(lastCall('response_diff').part).toBe('headers');
  });

  it('ac17_d_unified_rows_mark_delete_and_insert', async () => {
    await bootHistory();
    await compareMode();
    const rows = await find('compare-rows');
    await waitFor(() => expect(text(rows)).toContain('3600'));
    const line = (needle: string) =>
      Array.from(rows.querySelectorAll<HTMLElement>('*'))
        .filter((e) => text(e).includes(needle))
        .at(-1)?.parentElement;
    expect(text(line('"expires_in": 900,') ?? null)).toContain('−');
    expect(text(line('"expires_in": 3600,') ?? null)).toContain('+');
  });

  it('ac17_e_side_by_side_pairs_rows_in_two_scrollable_columns', async () => {
    await bootHistory();
    await compareMode();
    await pick('compare-layout', /Side by Side/i);
    const rows = await find('compare-rows');
    const columns = await waitFor(() => {
      const c = Array.from(rows.querySelectorAll<HTMLElement>('[data-hscroll]'));
      if (c.length !== 2) throw new Error(`${c.length} columns`);
      return c;
    });
    const indexOf = (col: HTMLElement, needle: string) => Array.from(col.children).findIndex((r) => text(r).includes(needle));
    const left = indexOf(columns[0], '"expires_in": 900,');
    const right = indexOf(columns[1], '"expires_in": 3600,');
    expect(left).toBeGreaterThanOrEqual(0);
    expect(right).toBe(left);
  });

  it('ac17_f_summary_counts_and_full_text_hint', async () => {
    await bootHistory();
    await compareMode();
    const summaryEl = await find('compare-summary');
    await waitFor(() => expect(text(summaryEl)).toMatch(/\+2\s*−2/));
    expect(
      text(summaryEl)
        .replace(/\+2\s*−2/, '')
        .trim().length,
    ).toBeGreaterThan(10);
  });

  it('ac17_g_each_change_runs_one_diff', async () => {
    await bootHistory();
    await compareMode();
    await calledTimes('response_diff', 1);
    let call = lastCall('response_diff');
    expect([call.current, call.baseline, call.part]).toEqual([{ type: 'history', id: H.login }, { type: 'history', id: H.login2 }, 'body']);

    await choose(selectOf(await find('compare-b')), H.login3);
    await calledTimes('response_diff', 2);
    expect(lastCall('response_diff').baseline).toEqual({ type: 'history', id: H.login3 });

    await pick('compare-part', /Headers/);
    await calledTimes('response_diff', 3);
    call = lastCall('response_diff');
    expect(call.part).toBe('headers');

    await choose(selectOf(await find('compare-a')), H.login2);
    await calledTimes('response_diff', 4);
    expect(lastCall('response_diff').current).toEqual({ type: 'history', id: H.login2 });
  });

  it('ac17_h_single_entry_shows_empty_without_diff', async () => {
    await bootHistory();
    await compareMode(H.list);
    await find('compare-empty');
    await settle(100);
    expect(callCount('response_diff')).toBe(0);
  });
});

async function compareSelect(): Promise<HTMLSelectElement> {
  if (!one('resp-compare-with')) await fireEvent.click(await reveal('resp-compare'));
  return (await find('resp-compare-with')) as HTMLSelectElement;
}

/** Login history: H.login, H.login2, H.login3 (newest first). */
const loginOnly = () => store().entries.filter((e: Json) => e.request_id === ID.login);

describe('response viewer compare with history', () => {
  it('ac18_a_compare_menu_lists_history_entries', async () => {
    await bootHistory(store({ entries: loginOnly() }));
    await showResponse(ID.login, responseView({ snapshot_id: CURRENT, previous_snapshot_id: PREVIOUS }));
    const select = await compareSelect();
    await waitFor(() =>
      expect(
        Array.from(select.options)
          .map((o) => o.value)
          .filter((v) => v.startsWith('history:')),
      ).toEqual([`history:${H.login}`, `history:${H.login2}`, `history:${H.login3}`]),
    );
  });

  it('ac18_b_history_baseline_runs_diff', async () => {
    await bootHistory(store({ entries: loginOnly() }));
    await showResponse(ID.login, responseView({ snapshot_id: CURRENT, previous_snapshot_id: PREVIOUS }));
    const select = await compareSelect();
    await waitFor(() => expect(Array.from(select.options).map((o) => o.value)).toContain(`history:${H.login2}`));
    await fireEvent.change(select, { target: { value: `history:${H.login2}` } });
    await waitFor(() => expect(lastCall('response_diff')?.baseline).toEqual({ type: 'history', id: H.login2 }));
    expect(lastCall('response_diff').current).toEqual({ type: 'snapshot', id: CURRENT });
  });

  it('ac18_c_compare_previous_uses_previous_or_latest_history', async () => {
    const { executeCommand } = await load<Json>('lib/commands.ts');

    await bootHistory(store({ entries: loginOnly() }));
    await showResponse(ID.login, responseView({ snapshot_id: CURRENT, previous_snapshot_id: PREVIOUS }));
    await executeCommand('compare-previous');
    await waitFor(() => expect(one('resp-compare')?.getAttribute('aria-pressed')).toBe('true'));
    await waitFor(() => expect(lastCall('response_diff')?.baseline).toEqual({ type: 'snapshot', id: PREVIOUS }));

    await bootHistory(store({ entries: loginOnly() }));
    await showResponse(ID.login, responseView({ snapshot_id: CURRENT, previous_snapshot_id: null }));
    await (await load<Json>('lib/commands.ts')).executeCommand('compare-previous');
    await waitFor(() => expect(one('resp-compare')?.getAttribute('aria-pressed')).toBe('true'));
    await waitFor(() => expect(lastCall('response_diff')?.baseline).toEqual({ type: 'history', id: H.login }));
  });

  it('ac18_d_never_sent_request_has_only_none', async () => {
    await bootHistory(store({ entries: [] }));
    await showResponse(ID.list, responseView({ snapshot_id: CURRENT, previous_snapshot_id: null }));
    const select = await compareSelect();
    await settle(100);
    const enabled = Array.from(select.options).filter((o) => !o.disabled);
    expect(enabled.length).toBe(1);
    expect(Array.from(select.options).some((o) => o.value.startsWith('history:'))).toBe(false);
    const { executeCommand } = await load<Json>('lib/commands.ts');
    await executeCommand('compare-previous');
    await settle(50);
    expect(byTestId('error-card').length).toBe(0);
  });
});
