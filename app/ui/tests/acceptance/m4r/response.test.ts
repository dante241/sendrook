// Response pane: section tabs with the status at the end, narrow-width rule, the Body sub-bar,
// find bar, empty and cancelled states, Sent table and Timeline (AC-20), and the console panel
// (AC-21).
//
// | Clause  | Tests |
// | AC-20.a | ac20_a_tabs_and_status_at_the_end |
// | AC-20.b | ac20_b_size_hidden_below_640_by_container_query |
// | AC-20.c | ac20_c_body_sub_bar |
// | AC-20.d | ac20_d_find_bar |
// | AC-20.e | ac20_e_empty_before_send_hints_send_shortcut |
// | AC-20.f | ac20_f_cancelled_has_no_status |
// | AC-20.g | ac20_g_sent_table_and_actions |
// | AC-20.h | ac20_h_timeline_tab_with_tls_card_not_in_sent |
// | AC-21.a | ac21_a_console_panel_height_token_and_filter_kinds |
// | AC-21.b | ac21_b_console_search_clear_and_errors_filter |
// | AC-21.c | ac21_c_closing_returns_focus_to_toggle |
// | AC-21.d | ac21_d_empty_console |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { MAC, byTestId, consoleEntry, emitEvent, errorInfo, lastCall, one, openRequest, press, sendActive, showResponse } from '../harness';
import { parseCss, selectors } from '../design-css';
import { ID, bootShop, calledTimes, click, componentsSheet, find, gone, optionValues, settle, shopResponse, text, uiSources, Tokens } from './helpers';

const RESP_TABS = ['body', 'headers', 'cookies', 'sent', 'timeline', 'tests'];

async function responded(patch: object = {}) {
  await bootShop();
  return showResponse(ID.list, shopResponse(patch));
}

describe('response pane', () => {
  it('ac20_a_tabs_and_status_at_the_end', async () => {
    await responded();
    const tabs = await find('response-tabs');
    const ids = Array.from(tabs.querySelectorAll('[data-testid^="resp-tab-"]')).map((e) => e.getAttribute('data-testid'));
    expect(ids).toEqual(RESP_TABS.map((k) => `resp-tab-${k}`));
    const badge = await find('status-badge', tabs);
    expect(text(badge)).toBe('200 OK');
    expect(badge.matches('.st.ok') || badge.querySelector('.st.ok') !== null || badge.closest('.st.ok') !== null).toBe(true);
    expect(text(await find('resp-time', tabs))).toBe('123 ms');
    expect(text(await find('resp-size', tabs))).toBe('1.2 KB');
    const last = (sel: string) => before(one(`resp-tab-timeline`, tabs)!, one(sel, tabs)!);
    expect(last('status-badge')).toBe(true);
  });

  it('ac20_b_size_hidden_below_640_by_container_query', () => {
    const rules = componentsSheet();
    const narrow = rules.filter((r) => r.at.some((a) => /^@container\s*\(max-width:\s*640px\)/.test(a)));
    const hidden = narrow.some((r) => selectors(r).includes('.rstat .sz') && r.decls.some((d) => d.prop === 'display' && d.value.trim() === 'none'));
    expect(hidden).toBe(true);
    const svelteRules = uiSources('src', /\.svelte$/).flatMap(([, s]) => [...s.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].flatMap((m) => parseCss(m[1])));
    const containers = [...rules, ...svelteRules].some((r) => r.decls.some((d) => d.prop === 'container-type' && d.value.trim() === 'inline-size'));
    expect(containers, 'response frame has container-type: inline-size').toBe(true);
  });

  it('ac20_c_body_sub_bar', async () => {
    await responded();
    await click('resp-tab-body');
    const view = await find('resp-view');
    expect(optionValues(view)).toEqual(['pretty', 'raw', 'preview', 'hex']);
    const filter = await find('resp-filter-input');
    expect(filter.closest('.search') ?? filter.querySelector('.search') ?? (filter.classList.contains('search') ? filter : null)).not.toBeNull();
    // D54: one field for both languages (no JSONPath/jq picker, placeholder names both) and no wrap button in the bar.
    const field = (filter instanceof HTMLInputElement ? filter : filter.querySelector('input'))!;
    expect(field.getAttribute('placeholder')).toBe('$.json  or  jq');
    expect(one('resp-filter-lang')).toBeNull();
    expect(one('resp-wrap')).toBeNull();
    const icons: Record<string, string> = {
      'resp-copy': 'copy',
      'resp-save': 'arrow-down-to-line',
      'resp-save-example': 'bookmark',
      'resp-compare': 'arrow-left-right',
    };
    for (const [id, icon] of Object.entries(icons)) {
      const b = await find(id);
      expect(b.querySelector(`svg[class*="lucide-${icon}"]`), `${id} icon ${icon}`).not.toBeNull();
    }
  });

  it('ac20_d_find_bar', async () => {
    await responded({ bodyText: '{"a":"x","b":"x"}' });
    const viewer = await find('response-viewer');
    viewer.focus();
    press('f', { mod: true, code: 'KeyF' }, viewer);
    const search = await find('resp-search');
    for (const id of ['resp-search-regex', 'resp-search-prev', 'resp-search-next', 'resp-search-done']) expect(one(id), id).not.toBeNull();
    const input = (search instanceof HTMLInputElement ? search : search.querySelector('input'))!;
    await fireEvent.input(input, { target: { value: 'x' } });
    await waitFor(() => expect(text(search.closest('[data-testid="response-viewer"]') ?? document.body)).toMatch(/\d+ of \d+/));
    await click('resp-search-done');
    await gone('resp-search');
  });

  it('ac20_e_empty_before_send_hints_send_shortcut', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    const empty = await find('resp-empty');
    expect(empty.classList.contains('empty') || empty.querySelector('.empty') !== null).toBe(true);
    expect(text(empty)).toContain(MAC ? '⌘↵' : 'Ctrl+↵');
  });

  it('ac20_f_cancelled_has_no_status', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    const tab = await sendActive();
    void emitEvent(`response://${tab}`, 'Started');
    void emitEvent(`response://${tab}`, 'Cancelled');
    await find('resp-cancelled');
    expect(one('status-badge')).toBeNull();
  });

  it('ac20_g_sent_table_and_actions', async () => {
    await responded();
    await click('resp-tab-sent');
    const panel = await waitFor(() => {
      const t = document.querySelector<HTMLElement>('[data-testid="response-viewer"] table.tbl[data-table]');
      if (!t) throw new Error('no sent table');
      return t;
    });
    expect(text(panel.querySelector('thead'))).toMatch(/Header.*Value.*Origin/);
    expect(text(panel)).toContain('Host');
    await click('sent-copy-curl');
    await calledTimes('request_export_snippet', 1);
    expect(lastCall('request_export_snippet').lang).toBe('curl');
    await click('sent-snippet');
    await find('snippet-copy');
  });

  it('ac20_h_timeline_tab_with_tls_card_not_in_sent', async () => {
    const tls = {
      version: 'TLSv1.3',
      cipher: 'TLS13_AES_128_GCM_SHA256',
      alpn: 'h2',
      peer_certs: [{ subject: 'CN=api', issuer: 'CN=CA', not_before: 1700000000, not_after: 1900000000, serial_hex: '01', sans: ['api'] }],
    };
    await responded({ tls });
    await click('resp-tab-sent');
    await settle(50);
    expect(byTestId('waterfall-bar')).toHaveLength(0);
    await click('resp-tab-timeline');
    await waitFor(() => expect(byTestId('waterfall-bar').length).toBeGreaterThan(1));
    const card = await waitFor(() => {
      const c = Array.from(document.querySelectorAll<HTMLElement>('.box')).find((b) => text(b).includes('TLSv1.3'));
      if (!c) throw new Error('no TLS card');
      return c;
    });
    expect(card.querySelector('.frow')).not.toBeNull();
  });
});

function before(a: Element, b: Element): boolean {
  return Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
}

async function openConsole(entries: object[] = []) {
  await bootShop({ consoleEntries: entries as never });
  await click('console-toggle');
  return find('console-panel');
}

describe('console', () => {
  it('ac21_a_console_panel_height_token_and_filter_kinds', async () => {
    const panel = await openConsole([consoleEntry('01HXACCEPTX0000000000000X1')]);
    expect(new Tokens({ theme: 'light' }).value('--h-console')).toBe('13.125rem');
    const sources = uiSources('src', /\.(svelte|css)$/).map(([, s]) => s).join('\n');
    expect(sources).toMatch(/var\(--h-console\)/);
    const kinds = await find('console-filter-kind', panel);
    const buttons = Array.from(kinds.querySelectorAll('button'));
    expect(buttons.map((b) => text(b))).toEqual(['All', 'Requests', 'Errors']);
    expect(text(kinds)).not.toMatch(/Scripts/i);
    expect(kinds.classList.contains('seg') || kinds.querySelector('.seg') !== null).toBe(true);
  });

  it('ac21_b_console_search_clear_and_errors_filter', async () => {
    const panel = await openConsole([consoleEntry('01HXACCEPTX0000000000000X1'), consoleEntry('01HXACCEPTX0000000000000X2', { outcome: 'failed', error: errorInfo('http.connect') })]);
    const search = await find('console-search', panel);
    expect(search.classList.contains('search') || search.querySelector('.search') !== null || search.closest('.search') !== null).toBe(true);
    const input = (search instanceof HTMLInputElement ? search : search.querySelector('input'))!;
    await fireEvent.input(input, { target: { value: 'connect' } });
    await waitFor(() => expect(lastCall('console_list').filter.query).toBe('connect'));
    const errors = Array.from((await find('console-filter-kind', panel)).querySelectorAll('button'))[2];
    await fireEvent.click(errors);
    await waitFor(() => {
      const f = lastCall('console_list').filter;
      expect(f.outcome === 'failed' || f.level === 'error').toBe(true);
    });
    await click('console-clear', panel);
    await calledTimes('console_clear', 1);
  });

  it('ac21_c_closing_returns_focus_to_toggle', async () => {
    const panel = await openConsole();
    const focusable = panel.querySelector<HTMLElement>('input, button');
    focusable?.focus();
    await fireEvent.keyDown(focusable ?? panel, { key: 'Escape' });
    await gone('console-panel');
    expect(document.activeElement).toBe(one('console-toggle'));

    await click('console-toggle');
    await find('console-panel');
    await click('console-toggle');
    await gone('console-panel');
    expect(document.activeElement).toBe(one('console-toggle'));
  });

  it('ac21_d_empty_console', async () => {
    const panel = await openConsole([]);
    await waitFor(() => expect(panel.querySelector('.empty, .side-empty')).not.toBeNull());
  });
});
