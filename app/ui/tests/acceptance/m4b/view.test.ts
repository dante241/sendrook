// The history view: toolbar title / subtitle, Request / Response / Compare modes, the
// read-only masked request, the stored response in a viewer of its own, failed entries,
// opening an entry as an unsaved tab, saving to a collection and save-as of unsaved tabs.
//
// | Clause  | Tests |
// | AC-16.a | ac16_a_toolbar_title_and_subtitle |
// | AC-16.b | ac16_b_modes_default_to_response |
// | AC-16.c | ac16_c_request_mode_is_read_only_and_masked |
// | AC-16.d | ac16_d_response_mode_loads_one_viewer_per_selection |
// | AC-16.e | ac16_e_failed_entry_shows_code_and_disables_response_compare |
// | AC-16.f | ac16_f_open_makes_an_unsaved_active_tab |
// | AC-16.g | ac16_g_save_to_collection |
// | AC-16.h | ac16_h_save_shortcut_on_unsaved_tab_saves_as |
// | AC-16.i | ac16_i_no_collection_disables_save_with_reason |
// | AC-16.j | ac16_j_closing_an_edited_unsaved_tab_asks |
// | AC-16.k | ac16_k_masked_fields_warning_is_listed |

import { fireEvent, screen, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { describe, expect, it } from 'vitest';
import { arg, boot, byTestId, callCount, lastCall, one, press, request, tabs, userSettings, type Json } from '../harness';
import { calledTimes, choose, click, find, load, settle, shopRequests, shopWorld, text } from '../m4r/helpers';
import { DRAFT, H, ID, NOW, bootHistory, historyHandlers, openWarnings, select, store } from './helpers';

/** Shop requests plus the draft `history_open` returns (it is not in the tree). */
function withDraft(): Json {
  return { ...shopRequests(), [DRAFT]: request(DRAFT, 'Login', 'POST', '{{baseUrl}}/auth/login') };
}

const on = (el: Element | null) =>
  !!el && ['aria-pressed', 'aria-selected', 'aria-checked', 'aria-current', 'data-active'].some((a) => el.getAttribute(a) === 'true');

const disabled = (el: Element | null) => !!el && ((el as HTMLButtonElement).disabled || el.getAttribute('aria-disabled') === 'true');

const activeTab = () => tabs().find((t) => t.getAttribute('aria-selected') === 'true');

async function opened(patch: Json = {}): Promise<HTMLElement> {
  await bootHistory(patch.store ?? store(), { requests: withDraft(), ...(patch.world ?? {}) });
  await select(H.login);
  await click('history-open');
  await calledTimes('history_open', 1);
  return waitFor(() => {
    const t = activeTab();
    if (!t || t.dataset.unsaved !== 'true') throw new Error('no unsaved active tab');
    return t;
  });
}

describe('history view', () => {
  it('ac16_a_toolbar_title_and_subtitle', async () => {
    await bootHistory();
    await select(H.login);
    await waitFor(() => expect(text(one('toolbar-title'))).toBe('Login'));
    expect(text(one('toolbar-subtitle'))).toBe('Today 23:04 · Development · 200 OK · 182 ms');
  });

  it('ac16_b_modes_default_to_response', async () => {
    await bootHistory();
    await select(H.login);
    const modes = await find('history-mode');
    for (const m of ['request', 'response', 'compare']) expect(one(`history-mode-${m}`, modes), m).not.toBeNull();
    expect(on(one('history-mode-response'))).toBe(true);
    expect(on(one('history-mode-request'))).toBe(false);
    const { historyMode } = await load<Json>('lib/stores/history-view.ts');
    expect(get(historyMode)).toBe('response');
  });

  it('ac16_c_request_mode_is_read_only_and_masked', async () => {
    await bootHistory();
    await select(H.login);
    await click('history-mode-request');
    const req = await find('history-request');
    const shown = text(req);
    expect(shown).toContain('POST');
    expect(shown).toContain('https://api.shop.example/auth/login');
    expect(shown).toMatch(/Authorization:?\s*\*\*\*/);
    expect(shown).toContain('"password":"***"');
    const editable = Array.from(req.querySelectorAll<HTMLElement>('input, textarea, select, [contenteditable="true"]')).filter(
      (el) => !(el as HTMLInputElement).readOnly && !(el as HTMLInputElement).disabled && el.getAttribute('aria-readonly') !== 'true',
    );
    expect(editable, 'editable fields').toEqual([]);
    expect(one('history-redacted-note')).not.toBeNull();

    await select(H.login2);
    await click('history-mode-request');
    await find('history-request');
    await waitFor(() => expect(one('history-redacted-note')).toBeNull());
  });

  it('ac16_d_response_mode_loads_one_viewer_per_selection', async () => {
    await bootHistory();
    await select(H.login);
    await calledTimes('history_view', 1);
    const first = lastCall('history_view');
    expect(arg(first, 'id')).toBe(H.login);
    const firstView = arg(first, 'view_id');
    expect(firstView).toBeTruthy();
    await find('response-viewer');
    await find('history-view-badge');
    expect(one('history-truncated')).toBeNull();

    const closes = callCount('response_close');
    await select(H.truncated);
    await calledTimes('history_view', 2);
    expect(arg(lastCall('history_view'), 'id')).toBe(H.truncated);
    expect(arg(lastCall('history_view'), 'view_id')).not.toBe(firstView);
    await waitFor(() => expect(callCount('response_close')).toBeGreaterThan(closes));
    expect(arg(lastCall('response_close'), 'tab_id')).toBe(firstView);
    await find('history-truncated');
  });

  it('ac16_e_failed_entry_shows_code_and_disables_response_compare', async () => {
    await bootHistory();
    await select(H.failed);
    const error = await find('history-error');
    expect(text(error)).toContain('http.connect');
    expect(disabled(one('history-mode-response'))).toBe(true);
    expect(disabled(one('history-mode-compare'))).toBe(true);
  });

  it('ac16_f_open_makes_an_unsaved_active_tab', async () => {
    const tab = await opened();
    const viewId = arg(lastCall('history_open'), 'view_id');
    expect(arg(lastCall('history_open'), 'id')).toBe(H.login);
    expect(tab.dataset.id).toBe(viewId);
    expect(tab.dataset.requestId).toBe(DRAFT);
    const { view } = await load<Json>('lib/stores/view.ts');
    await waitFor(() => expect(get(view)).toBe('requests'));
    await find('response-viewer');
  });

  it('ac16_g_save_to_collection', async () => {
    await bootHistory(store(), { requests: withDraft() });
    await select(H.login);
    await click('history-save');
    const sheet = await find('save-to-collection');
    await choose(await find('stc-parent', sheet), ID.auth);
    const name = (await find('stc-name', sheet)) as HTMLInputElement;
    expect((name.value ?? name.querySelector('input')?.value) || '').toBe('Login');
    await click('stc-save', sheet);
    await calledTimes('history_save', 1);
    const call = lastCall('history_save');
    expect([arg(call, 'id'), arg(call, 'parent'), arg(call, 'name')]).toEqual([H.login, ID.auth, 'Login']);
    await find('status-message');
  });

  it('ac16_h_save_shortcut_on_unsaved_tab_saves_as', async () => {
    const tab = await opened();
    press('s', { mod: true, code: 'KeyS' }, document.body);
    const sheet = await find('save-to-collection');
    await click('stc-save', sheet);
    await calledTimes('request_save_as', 1);
    expect(arg(lastCall('request_save_as'), 'id')).toBe(DRAFT);
    await waitFor(() => expect(tab.dataset.unsaved).not.toBe('true'));
  });

  it('ac16_i_no_collection_disables_save_with_reason', async () => {
    const empty = { root: '/w', name: 'Demo WS', read_only: false, nodes: [] };
    await boot(
      shopWorld({
        settings: userSettings({ onboarding_seen: true }),
        handlers: { ...historyHandlers(store()), workspace_open: () => ({ tree: empty, warnings: [] }), workspace_tree: () => empty },
      }),
    );
    (await load<Json>('lib/stores/history-view.ts')).historyNow.set(NOW);
    await select(H.login);
    await click('history-save');
    const save = (await find('stc-save')) as HTMLButtonElement;
    expect(disabled(save)).toBe(true);
    const reason = save.title || save.getAttribute('aria-description') || text(document.getElementById(save.getAttribute('aria-describedby') ?? '') ?? null);
    expect(reason.trim()).not.toBe('');
  });

  it('ac16_j_closing_an_edited_unsaved_tab_asks', async () => {
    await opened({ world: { dirty: [DRAFT] } });
    const url = await screen.findByTestId('url-input');
    await fireEvent.input(url, { target: { value: 'https://api.shop.example/changed' } });
    await fireEvent.keyDown(url, { key: 'Enter' });
    await fireEvent.blur(url);
    await settle();
    press('w', { mod: true, code: 'KeyW' }, document.body);
    await screen.findByTestId('confirm-save');
    expect(one('confirm-discard')).not.toBeNull();
  });

  it('ac16_k_masked_fields_warning_is_listed', async () => {
    const masked = [{ code: 'history.masked_fields', args: { fields: 'headers.X-Api-Key' }, message: 'masked' }];
    await opened({ store: store({ openWarnings: masked }) });
    expect(await openWarnings()).toContain('headers.X-Api-Key');

    await bootHistory(store({ saveWarnings: masked }), { requests: withDraft() });
    await select(H.login);
    await click('history-save');
    const sheet = await find('save-to-collection');
    await choose(await find('stc-parent', sheet), ID.auth);
    await click('stc-save', sheet);
    await calledTimes('history_save', 1);
    expect(await openWarnings()).toContain('headers.X-Api-Key');
    expect(byTestId('status-message').length).toBeGreaterThan(0);
  });
});
