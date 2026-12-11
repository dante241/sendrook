// History in the sidebar: the three-way switcher, the `toggle-history` command and shortcut,
// day sections, two-line rows, error colouring, debounced search, keyboard selection, refresh
// and paging, the footer, empty / no-match / unavailable states, per-item row heights.
//
// | Clause  | Tests |
// | AC-15.a | ac15_a_switcher_has_three_views_and_history_shows_search_and_list |
// | AC-15.b | ac15_b_toggle_history_command_menu_and_palette, ac15_b_shortcut_switches_view, ac15_b_cheatsheet_lists_toggle_history; ac15_b_default_keys_per_platform in keys.test.ts (it reloads the module graph) |
// | AC-15.c | ac15_c_sections_today_yesterday_and_dates |
// | AC-15.d | ac15_d_row_lines (DOM part; the 44 px / section pixels are the `history-rows` fidelity region) |
// | AC-15.e | ac15_e_error_rows_use_err_class, ac15_e_err_contrast_on_sidebar_and_selection |
// | AC-15.f | ac15_f_search_is_debounced_to_one_call |
// | AC-15.g | ac15_g_arrows_select_and_enter_focuses_view |
// | AC-15.h | ac15_h_changed_event_reloads, ac15_h_scroll_to_end_loads_next_page |
// | AC-15.i | ac15_i_footer_follows_settings |
// | AC-15.j | ac15_j_empty_and_no_match |
// | AC-15.k | ac15_k_failed_row_ends_with_code |
// | AC-15.l | ac15_l_row_heights_per_item (constants, tokens, the list's total height), ac15_l_arrows_scroll_the_picked_row_into_view |
// | AC-15.m | ac15_m_unavailable_shows_code_and_does_not_retry |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { describe, expect, it } from 'vitest';
import { byTestId, callCount, emitEvent, errorInfo, lastCall, one, press, tr, userSettings, type Json } from '../harness';
import { Tokens, find, load, mustRead, ratio, settle, text } from '../m4r/helpers';
import { H, WS, at, bootHistory, entries, historyRows, openHistory, rowOf, store, summary } from './helpers';

const HISTORY = { max_days: 30, max_entries: 5000, max_body_bytes: 1048576, per_request: 10 };

async function viewIs(expected: string) {
  const { view } = await load<Json>('lib/stores/view.ts');
  await waitFor(() => expect(get(view)).toBe(expected));
}

function searchInput(): HTMLInputElement {
  const el = one('history-search')!;
  return (el instanceof HTMLInputElement ? el : el.querySelector('input')) as HTMLInputElement;
}

describe('history sidebar', () => {
  it('ac15_a_switcher_has_three_views_and_history_shows_search_and_list', async () => {
    await bootHistory();
    const switcher = await find('sidebar-switcher');
    const ids = Array.from(switcher.querySelectorAll('[data-testid^="sidebar-view-"]')).map((e) => e.getAttribute('data-testid'));
    expect(ids).toEqual(['sidebar-view-collections', 'sidebar-view-environments', 'sidebar-view-history']);
    expect(text(one('sidebar-view-history'))).toBe('History');
    await openHistory();
    await viewIs('history');
    expect(one('history-search')).not.toBeNull();
    expect(one('history-list')).not.toBeNull();
  });

  it('ac15_b_toggle_history_command_menu_and_palette', async () => {
    await bootHistory();
    const { executeCommand } = await load<Json>('lib/commands.ts');
    await executeCommand('toggle-history');
    await viewIs('history');
    await find('history-list');
    await executeCommand('toggle-history');
    await viewIs('requests');
    await emitEvent('menu://command', { command: 'toggle-history' });
    await viewIs('history');
    expect(mustRead('app/src-tauri/src/menu.rs')).toMatch(/"toggle-history",\s*"menu-view-history"/);
    expect(tr('en', 'palette-cmd-toggle-history')).not.toBe('palette-cmd-toggle-history');
  });

  it('ac15_b_shortcut_switches_view', async () => {
    await bootHistory();
    const { isMac } = await load<Json>('lib/shortcuts.ts');
    const mac = isMac();
    const key = mac ? 'y' : 'h';
    press(key, { mod: true, mac, code: mac ? 'KeyY' : 'KeyH' }, document.body);
    await viewIs('history');
    press(key, { mod: true, mac, code: mac ? 'KeyY' : 'KeyH' }, document.body);
    await viewIs('requests');
  });

  it('ac15_b_cheatsheet_lists_toggle_history', async () => {
    await bootHistory();
    const { executeCommand } = await load<Json>('lib/commands.ts');
    await executeCommand('cheatsheet');
    const sheet = await find('cheatsheet');
    expect(text(sheet)).toContain(tr('en', 'palette-cmd-toggle-history'));
  });

  it('ac15_c_sections_today_yesterday_and_dates', async () => {
    await bootHistory();
    await openHistory();
    await waitFor(() => expect(byTestId('history-section').length).toBe(4));
    const titles = byTestId('history-section').map(text);
    expect(titles[0]).toContain('Today');
    expect(titles[1]).toContain('Yesterday');
    const month = new Intl.DateTimeFormat('en', { month: 'short' }).format(at(12, 8, 0));
    expect(titles[2]).toContain(month);
    expect(titles[2]).toContain('12');
    expect(titles[3]).toContain('10');
  });

  it('ac15_d_row_lines', async () => {
    await bootHistory();
    await openHistory();
    const row = await rowOf(H.login);
    const line = text(row);
    expect(line).toContain('POST');
    expect(line).toContain('Login');
    expect(line).toMatch(/23:04|11:04/);
    expect(text(one('history-row-preview', row))).toBe('/auth/login');
    expect(text(one('history-row-status', row))).toContain('200');
    expect(line).toContain('·');
    expect(row.getAttribute('aria-selected')).not.toBeNull();
  });

  it('ac15_e_error_rows_use_err_class', async () => {
    await bootHistory();
    await openHistory();
    const errClass = (id: string) => rowOf(id).then((r) => (one('history-row-status', r)?.className ?? '') + ' ' + r.className);
    expect(await errClass(H.list)).toMatch(/err/);
    expect(await errClass(H.failed)).toMatch(/err/);
    expect(await errClass(H.login)).not.toMatch(/err/);
  });

  it('ac15_e_err_contrast_on_sidebar_and_selection', () => {
    for (const theme of ['light', 'dark'] as const) {
      const t = new Tokens({ theme });
      for (const bg of ['--bg-sidebar', '--sel-bg']) {
        const r = ratio(t.solid('--err', bg), t.solid(bg, '--bg-sidebar'));
        expect(r, `${theme}: --err on ${bg}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it('ac15_f_search_is_debounced_to_one_call', async () => {
    await bootHistory();
    await openHistory();
    await waitFor(() => expect(callCount('history_list')).toBeGreaterThan(0));
    await settle(200);
    const before = callCount('history_list');
    const input = searchInput();
    for (const v of ['t', 'to', 'tok']) {
      await fireEvent.input(input, { target: { value: v } });
      await new Promise((r) => setTimeout(r, 30));
    }
    await settle(100);
    expect(callCount('history_list'), 'no call inside the debounce window').toBe(before);
    await waitFor(() => expect(callCount('history_list')).toBe(before + 1), { timeout: 1000 });
    await settle(250);
    expect(callCount('history_list')).toBe(before + 1);
    expect(lastCall('history_list').query.text).toBe('tok');
  });

  it('ac15_g_arrows_select_and_enter_focuses_view', async () => {
    await bootHistory();
    const list = await openHistory();
    const { historySelected } = await load<Json>('lib/stores/history-view.ts');
    await rowOf(H.login);
    await fireEvent.click(await rowOf(H.login));
    await waitFor(() => expect(get(historySelected)?.id).toBe(H.login));
    await fireEvent.keyDown(document.activeElement ?? list, { key: 'ArrowDown' });
    await waitFor(() => expect(get(historySelected)?.id).toBe(H.login2));
    await fireEvent.keyDown(document.activeElement ?? list, { key: 'ArrowUp' });
    await waitFor(() => expect(get(historySelected)?.id).toBe(H.login));
    await fireEvent.keyDown(document.activeElement ?? list, { key: 'Enter' });
    expect(get(historySelected)?.id).toBe(H.login);
    const view = await find('history-view');
    await waitFor(() => expect(view.contains(document.activeElement)).toBe(true));
  });

  it('ac15_h_changed_event_reloads', async () => {
    await bootHistory();
    await openHistory();
    await waitFor(() => expect(callCount('history_list')).toBeGreaterThan(0));
    await settle(200);
    const before = callCount('history_list');
    await emitEvent('history://changed', { workspace_id: WS, revision: 2 });
    await waitFor(() => expect(callCount('history_list')).toBeGreaterThan(before));
  });

  it('ac15_h_scroll_to_end_loads_next_page', async () => {
    await bootHistory(store({ pageSize: 3 }));
    const list = await openHistory();
    await waitFor(() => expect(historyRows().length).toBe(3));
    const third = entries()[2];
    for (const el of [list, ...Array.from(list.querySelectorAll<HTMLElement>('*'))]) {
      Object.defineProperty(el, 'scrollTop', { value: 10_000, configurable: true });
      await fireEvent.scroll(el);
    }
    await waitFor(() => expect(lastCall('history_list').query.before).toEqual({ started_unix_ms: third.started_unix_ms, id: third.id }));
    // Back at the top every row fits the (unmeasured) viewport, so all of both pages are in the DOM.
    for (const el of [list, ...Array.from(list.querySelectorAll<HTMLElement>('*'))]) {
      Object.defineProperty(el, 'scrollTop', { value: 0, configurable: true });
      await fireEvent.scroll(el);
    }
    await waitFor(() => expect(historyRows().length).toBe(6));
  });

  it('ac15_i_footer_follows_settings', async () => {
    await bootHistory(store(), { settings: userSettings({ onboarding_seen: true, history: HISTORY }) });
    await openHistory();
    const footer = await find('history-footer');
    expect(text(footer)).toBe(tr('en', 'history-footer', { days: 30, entries: 5000 }));
    expect(text(footer)).toContain('5,000');

    await bootHistory(store(), { settings: userSettings({ onboarding_seen: true, history: { ...HISTORY, max_days: 7, max_entries: 1200 } }) });
    await openHistory();
    await waitFor(() => expect(text(one('history-footer'))).toBe(tr('en', 'history-footer', { days: 7, entries: 1200 })));
  });

  it('ac15_j_empty_and_no_match', async () => {
    await bootHistory(store({ entries: [] }));
    await openHistory();
    await find('history-empty');
    expect(one('history-no-match')).toBeNull();

    await bootHistory();
    await openHistory();
    await rowOf(H.login);
    await fireEvent.input(searchInput(), { target: { value: 'zzz-nothing' } });
    await find('history-no-match');
    expect(one('history-empty')).toBeNull();
  });

  it('ac15_k_failed_row_ends_with_code', async () => {
    await bootHistory();
    await openHistory();
    const row = await rowOf(H.failed);
    const second = text(one('history-row-status', row)) || text(row);
    expect(second.endsWith('http.connect')).toBe(true);
  });

  it('ac15_l_row_heights_per_item', async () => {
    const { HISTORY_ROW_PX, HISTORY_SEC_PX } = await load<Json>('lib/components/history/history-rows.ts');
    expect(HISTORY_ROW_PX).toBe(44);
    expect(HISTORY_SEC_PX).toBeLessThan(HISTORY_ROW_PX);
    const t = new Tokens({ theme: 'light' });
    expect(t.value('--row-history')).toBe(`${HISTORY_ROW_PX}px`);
    expect(t.value('--row-history-sec')).toBe(`${HISTORY_SEC_PX}px`);

    await bootHistory();
    const list = await openHistory();
    await waitFor(() => expect(byTestId('history-section').length).toBe(4));
    const total = 6 * HISTORY_ROW_PX + 4 * HISTORY_SEC_PX;
    const heights = [list, ...Array.from(list.querySelectorAll<HTMLElement>('*'))].map(
      (e) => e.style.height || e.style.minHeight || e.style.getPropertyValue('block-size'),
    );
    expect(heights, 'a spacer sized from per-item heights').toContain(`${total}px`);
  });

  it('ac15_l_arrows_scroll_the_picked_row_into_view', async () => {
    const { HISTORY_ROW_PX, HISTORY_SEC_PX } = await load<Json>('lib/components/history/history-rows.ts');
    const { historySelected } = await load<Json>('lib/stores/history-view.ts');
    // Ten days of three sends each: every day is a heading followed by its three rows.
    const many = Array.from({ length: 30 }, (_, i) =>
      summary(`01HXACCEPTL${String(i).padStart(15, '0')}`, { started_unix_ms: at(15 - Math.floor(i / 3), 20 - 5 * (i % 3), 0) }),
    );
    await bootHistory(store({ entries: many }));
    const list = await openHistory();
    await rowOf(many[0].id);
    const viewport = list.querySelector<HTMLElement>('.viewport')!;
    // jsdom has no layout, so the list assumes an 800 px viewport.
    const view = 800;
    const total = 30 * HISTORY_ROW_PX + 10 * HISTORY_SEC_PX;
    expect(total).toBeGreaterThan(view);
    expect(historyRows().find((r) => r.dataset.historyId === many[29].id), 'the last row starts out of the DOM').toBeUndefined();

    await fireEvent.click(await rowOf(many[0].id));
    for (const next of many.slice(1)) {
      await fireEvent.keyDown(document.activeElement ?? list, { key: 'ArrowDown' });
      await waitFor(() => expect(get(historySelected)?.id).toBe(next.id));
    }
    expect(viewport.scrollTop, 'the last row ends at the bottom edge').toBe(total - view);
    await rowOf(many[29].id);

    for (const next of many.slice(0, -1).reverse()) {
      await fireEvent.keyDown(document.activeElement ?? list, { key: 'ArrowUp' });
      await waitFor(() => expect(get(historySelected)?.id).toBe(next.id));
    }
    expect(viewport.scrollTop, 'the first row starts at the top edge, below its heading').toBe(HISTORY_SEC_PX);
    await rowOf(many[0].id);
  });

  it('ac15_m_unavailable_shows_code_and_does_not_retry', async () => {
    for (const code of ['history.unavailable', 'history.too_new']) {
      const s = store({ error: errorInfo(code, { reason: 'x', found: '99', known: '1' }) });
      await bootHistory(s);
      await openHistory();
      const card = await find('history-unavailable');
      expect(text(card)).toContain(code);
      await settle(400);
      const n = callCount('history_list');
      await settle(400);
      expect(callCount('history_list'), `${code}: retried on its own`).toBe(n);
      await emitEvent('history://changed', { workspace_id: WS, revision: 3 });
      await waitFor(() => expect(callCount('history_list')).toBeGreaterThan(n));
    }
  });
});
