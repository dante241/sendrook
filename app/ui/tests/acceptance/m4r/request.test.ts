// Request pane: method pop-up with Custom…, URL field with variable chips, Save/Send, one row of
// section tabs with counts, cookies + snippet on the right (AC-18), and the editors inside:
// headers table with From column, header suggestions menu, body bar and footer, multipart
// table, settings cards, auth pop-up, leak fix card (AC-19).
//
// | Clause  | Tests |
// | AC-18.a | ac18_a_method_popup_and_custom |
// | AC-18.b | ac18_b_unknown_method_shown_as_temporary_option |
// | AC-18.c | ac18_c_url_field_large_with_variable_chips |
// | AC-18.d | ac18_d_save_and_send_buttons |
// | AC-18.e | ac18_e_section_tabs_order_without_counts |
// | AC-18.f | ac18_f_cookies_link_and_snippet_button |
// | AC-18.g | ac18_g_single_tab_row |
// | AC-19.a | ac19_a_headers_one_table_with_from |
// | AC-19.b | ac19_b_header_suggestions_are_a_listbox_menu |
// | AC-19.c | ac19_c_body_bar_and_footer_with_undefined_count |
// | AC-19.d | ac19_d_footer_without_undefined_part |
// | AC-19.e | ac19_e_multipart_table_columns |
// | AC-19.f | ac19_f_settings_rows_in_cards_with_source_and_override |
// | AC-19.g | ac19_g_auth_type_popup_lists_every_type |
// | AC-19.h | ac19_h_leak_fix_card_and_scope_menu |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { MAC, byTestId, calls, emitEvent, kv, one, openRequest, requestTab, tr, typeInto, type Json } from '../harness';
import { templateSpans } from '../m3/helpers';
import { leakIssue, varsCtx } from '../m3b/helpers';
import { ID, bootShop, calledTimes, choose, click, find, lastArg, optionValues, settle, shopRequests, text } from './helpers';
import { faceLabel, listLabels } from '../../../src/test/picker';

function withList(patch: Json): Record<string, Json> {
  const base = shopRequests();
  return { ...base, [ID.list]: { ...base[ID.list], ...patch } };
}

async function openList(patch: Json = {}, world: Json = {}) {
  await bootShop({ requests: withList(patch), ...world });
  await openRequest(ID.list, true);
  await find('url-input');
}

describe('url bar', () => {
  it('ac18_a_method_popup_and_custom', async () => {
    await openList();
    const method = await find('method-select');
    expect(method.closest('.pop') ?? method.querySelector('.pop') ?? (method.classList.contains('pop') ? method : null)).not.toBeNull();
    // The methods and Custom…; the request kinds follow under their header (M7A).
    expect((await listLabels(method)).slice(0, 8)).toEqual(['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS', 'Custom…']);
    await choose(method, 'Custom…');
    const custom = await find('method-custom');
    const input = (custom instanceof HTMLInputElement ? custom : custom.querySelector('input'))!;
    await typeInto(input, 'PURGE');
    await fireEvent.keyDown(input, { key: 'Enter' });
    await fireEvent.blur(input);
    await waitFor(() => expect(byTestId('url-bar').length).toBe(1));
    await waitFor(() => expect((calls('request_edit' as never) as Json[]).some((e) => e.edit?.Method === 'PURGE')).toBe(true));
  });

  it('ac18_b_unknown_method_shown_as_temporary_option', async () => {
    await openList({ method: 'PURGE' });
    const face = await find('method-select');
    await waitFor(() => expect(faceLabel(face)).toBe('PURGE'));
    const custom = await find('method-custom');
    expect(((custom instanceof HTMLInputElement ? custom : custom.querySelector('input')) as HTMLInputElement).value).toBe('PURGE');
  });

  it('ac18_c_url_field_large_with_variable_chips', async () => {
    await openList({ url: '{{baseUrl}}/users/{{nope}}' });
    const url = await find('url-input');
    expect(url.closest('.fld.lg')).not.toBeNull();
    const field = url.closest('.fld')!;
    await waitFor(() => {
      const chips = Array.from(field.querySelectorAll('.var'));
      expect(chips.find((c) => c.textContent?.includes('baseUrl'))?.classList.contains('bad')).toBe(false);
      expect(chips.find((c) => c.textContent?.includes('nope'))?.classList.contains('bad')).toBe(true);
    });
  });

  it('ac18_d_save_and_send_buttons', async () => {
    await openList();
    const save = await find('save-button');
    expect(text(save)).toContain(MAC ? '⌘S' : 'Ctrl+S');
    expect(save.hasAttribute('disabled')).toBe(true);
    const url = await find('url-input');
    await typeInto(url, 'https://api.shop.example/changed');
    await fireEvent.keyDown(url, { key: 'Enter' });
    await fireEvent.blur(url);
    await waitFor(() => expect(one('save-button')!.hasAttribute('disabled')).toBe(false));
    await click('save-button');
    await calledTimes('request_save', 1);

    const send = await find('send-button');
    expect(send.classList.contains('def')).toBe(true);
    await fireEvent.click(send);
    await calledTimes('request_send', 1);
    const tab = lastArg('request_send', 'tab_id');
    void emitEvent(`response://${tab}`, 'Started');
    await waitFor(() => expect(text(one('send-button'))).toContain(tr('en', 'editor-cancel')));
    await click('send-button');
    await calledTimes('request_cancel', 1);
  });
});

describe('section tabs', () => {
  it('ac18_e_section_tabs_order_without_counts', async () => {
    await openList();
    const bar = await find('request-tabs');
    const ids = Array.from(bar.querySelectorAll('[data-testid^="req-tab-"]'))
      .map((e) => e.getAttribute('data-testid')!)
      .filter((id) => id !== 'req-tab-dot');
    expect(ids).toEqual(['params', 'auth', 'headers', 'body', 'scripts', 'settings', 'docs', 'examples'].map((k) => `req-tab-${k}`));
    expect(bar.querySelector('.utabs[role="tablist"]')).not.toBeNull();
    // Labels only: a request with enabled params shows no count, so switching requests never moves a tab.
    expect(text(one('req-tab-params')!)).toBe(tr('en', 'editor-tab-params'));
    expect(bar.querySelector('.n, .count')).toBeNull();
  });

  it('ac18_f_cookies_link_and_snippet_button', async () => {
    await openList();
    const bar = await find('request-tabs');
    const cookies = await find('cookies-open', bar);
    const snippet = await find('request-snippet', bar);
    expect(cookies.classList.contains('link')).toBe(true);
    // At the end of the row past a separator from the tabs, then the snippet button.
    const sep = await find('request-tabs-sep', bar);
    expect(bar.querySelector('[role="tablist"]')!.compareDocumentPosition(sep) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(sep.nextElementSibling).toBe(cookies);
    expect(cookies.nextElementSibling).toBe(snippet);
    expect(snippet.querySelector('svg[class*="lucide-code-xml"]')).not.toBeNull();
    await fireEvent.click(snippet);
    await find('snippet-copy');
    await fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    await fireEvent.click(cookies);
    await find('cookies-search');
  });

  it('ac18_g_single_tab_row', async () => {
    await openList();
    const editor = await find('request-editor');
    for (const key of ['params', 'headers', 'body', 'settings'] as const) {
      await requestTab(key);
      expect(editor.querySelectorAll('[role="tablist"]'), key).toHaveLength(1);
    }
  });
});

describe('editors', () => {
  it('ac19_a_headers_one_table_with_from', async () => {
    await openList();
    await requestTab('headers');
    const panel = document.querySelector<HTMLElement>('[data-testid="req-panel"][data-tab="headers"]')!;
    await waitFor(() => expect(panel.querySelectorAll('table.tbl')).toHaveLength(1));
    const table = panel.querySelector('table.tbl')!;
    expect(text(table.querySelector('thead'))).toContain('From');
    const own = byTestId('kv-row', table).find((r) => text(r).includes('Accept'))!;
    expect(text(own)).toContain(tr('en', 'editor-from-request'));
    const inherited = await find('inherited-header-row', table);
    expect(text(inherited)).toContain('Shop');
    expect(one('inherited-override', inherited)).not.toBeNull();
    expect(one('inherited-disable', inherited)).not.toBeNull();
    const toggle = one('auto-headers-toggle');
    if (toggle && toggle.getAttribute('aria-expanded') !== 'true') await fireEvent.click(toggle);
    const auto = await find('auto-header-row', table);
    expect(text(auto)).toContain(tr('en', 'editor-from-auto'));
    expect(auto.querySelector('input[type="checkbox"]')).not.toBeNull();
  });

  it('ac19_b_header_suggestions_are_a_listbox_menu', async () => {
    await openList({ headers: [kv('X-A', '1')] });
    await requestTab('headers');
    const row = await waitFor(() => byTestId('kv-row').find((r) => (r.querySelector('input:not([type=checkbox])') as HTMLInputElement)?.value === 'X-A')!);
    const name = row.querySelector<HTMLInputElement>('input:not([type=checkbox])')!;
    await typeInto(name, 'Con');
    const menu = await waitFor(() => {
      const m = document.querySelector<HTMLElement>('.menu[role="listbox"]');
      if (!m) throw new Error('no suggestion menu');
      return m;
    });
    const items = Array.from(menu.querySelectorAll<HTMLElement>('.mi[role="option"]'));
    // Labels without the usual-value hint some header names carry.
    const label = (i: HTMLElement) => text(i).replace(text(i.querySelector('.kbd')), '').trim();
    expect(items.map(label)).toContain('Content-Type');
    await fireEvent.keyDown(name, { key: 'ArrowDown' });
    await fireEvent.keyDown(name, { key: 'Enter' });
    await waitFor(() => expect(name.value).not.toBe('Con'));
    expect(items.map(label)).toContain(name.value);
  });

  function undefinedPattern(): RegExp {
    const sample = tr('en', 'body-footer-undefined', { count: 7 });
    return new RegExp(sample.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace('7', '\\d+'));
  }

  it('ac19_c_body_bar_and_footer_with_undefined_count', async () => {
    await openList({ method: 'POST', body: { type: 'raw', lang: 'json', text: '{"t":"{{nope}}"}' } });
    await requestTab('body');
    const mode = await find('body-mode');
    expect(mode.closest('.pop') ?? mode.querySelector('.pop') ?? (mode.classList.contains('pop') ? mode : null)).not.toBeNull();
    const format = await find('body-format');
    expect(format.classList.contains('btn')).toBe(true);
    expect(format.classList.contains('link')).toBe(true);
    expect(text(format)).toBe('Beautify');
    const footer = await find('body-footer');
    await waitFor(() => expect(text(footer)).toContain(tr('en', 'body-footer-pos', { line: 1, col: 1 })));
    expect(text(footer)).toContain(' · ');
    expect(text(footer)).toContain(tr('en', 'body-footer-undefined', { count: 1 }));
  });

  it('ac19_d_footer_without_undefined_part', async () => {
    await openList({ method: 'POST', body: { type: 'raw', lang: 'json', text: '{"t":"{{baseUrl}}"}' } });
    await requestTab('body');
    const footer = await find('body-footer');
    await waitFor(() => expect(text(footer)).toContain(tr('en', 'body-footer-pos', { line: 1, col: 1 })));
    expect(text(footer)).not.toMatch(undefinedPattern());
  });

  it('ac19_e_multipart_table_columns', async () => {
    await openList({
      method: 'POST',
      body: {
        type: 'multipart',
        parts: [
          { name: 'title', enabled: true, value: { type: 'text', value: 'hi' } },
          { name: 'file', enabled: true, value: { type: 'file', path: 'a.png', content_type: 'image/png' } },
        ],
      },
    });
    await requestTab('body');
    const table = await waitFor(() => {
      const t = document.querySelector<HTMLElement>('[data-testid="req-panel"][data-tab="body"] table.tbl[data-table]');
      if (!t) throw new Error('no multipart table');
      return t;
    });
    expect(table.querySelectorAll('thead th').length).toBeGreaterThanOrEqual(4);
    expect(text(table)).toContain('image/png');
  });

  it('ac19_f_settings_rows_in_cards_with_source_and_override', async () => {
    await openList();
    await requestTab('settings');
    const rows = await waitFor(() => {
      const r = byTestId('setting-row');
      if (r.length === 0) throw new Error('no setting rows');
      return r;
    });
    for (const r of rows) {
      expect(r.classList.contains('frow') || r.closest('.frow') !== null).toBe(true);
      expect(r.closest('.box')).not.toBeNull();
    }
    const timeout = rows.find((r) => r.querySelector('[data-field="timeout_ms"]') || r.dataset.field === 'timeout_ms') ?? rows[0];
    expect(text(timeout)).toMatch(/workspace/i);
    const override = byTestId('setting-override').find((b) => b.dataset.field === 'timeout_ms')!;
    await fireEvent.click(override);
    await calledTimes('settings_set_level', 1);
  });

  it('ac19_g_auth_type_popup_lists_every_type', async () => {
    await openList();
    await requestTab('auth');
    const type = await find('auth-type');
    expect(type.closest('.pop') ?? type.querySelector('.pop') ?? (type.classList.contains('pop') ? type : null)).not.toBeNull();
    expect(optionValues(type)).toEqual(['inherit', 'none', 'basic', 'bearer', 'api_key', 'digest', 'oauth2', 'oauth1', 'aws_sigv4', 'jwt']);
    await choose(type, 'oauth2');
    await settle(60);
    const grant = document.querySelector<HTMLElement>('[data-testid="req-panel"][data-tab="auth"] .pop select[data-field="grant"], [data-testid="req-panel"][data-tab="auth"] [data-field="grant"] select, [data-testid="auth-field-grant"]');
    expect(grant, 'OAuth 2.0 grant is a pop-up').not.toBeNull();
    await openList({ auth: { type: 'inherit' } });
    await requestTab('auth');
    await waitFor(() => expect(text(document.querySelector('[data-testid="req-panel"][data-tab="auth"]'))).toMatch(/Users|Shop|Auth/));
  });

  it('ac19_h_leak_fix_card_and_scope_menu', async () => {
    const token = 'abcdefgh12345678';
    const value = `Bearer ${token}`;
    const issue = leakIssue({ type: 'header', index: 0, part: 'value' }, value.indexOf(token), value.length, 'bearer', { index: '0' });
    await openList({ headers: [kv('Authorization', value)] }, { varsContexts: { [ID.list]: varsCtx(ID.list, [], [issue]) } });
    await requestTab('headers');
    const span = await waitFor(() => {
      const s = templateSpans(document, 'leak')[0];
      if (!s) throw new Error('no leak span');
      return s;
    });
    await fireEvent.click(span);
    const card = await find('leak-fix');
    expect(card.classList.contains('box') || card.querySelector('.box') !== null).toBe(true);
    expect(card.outerHTML).toMatch(/warn/);
    expect(Array.from(card.querySelectorAll('button')).map((b) => text(b))).toContain('Move to Secret Variable');
    const scope = await find('leak-fix-scope', card);
    if (!scope.matches('.menu[role="listbox"]') && !scope.querySelector('.menu[role="listbox"]')) await fireEvent.click(scope);
    await waitFor(() => expect(document.querySelector('.menu[role="listbox"] .mi[role="option"]')).not.toBeNull());
  });
});
