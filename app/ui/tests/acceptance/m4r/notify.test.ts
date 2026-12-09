// Notifications: status messages with Undo in the status bar, the warnings sheet, error cards
// at the bottom right, ⌘Z running the latest Undo, and the old toasts gone (AC-07).
//
// | Clause  | Tests |
// | AC-07.a | ac07_a_status_message_with_undo_runs_once_and_hides |
// | AC-07.b | ac07_b_new_message_replaces_old, ac07_b_auto_hide_unless_hovered_or_warned |
// | AC-07.c | ac07_c_warnings_button_opens_translated_list |
// | AC-07.d | ac07_d_error_card_parts |
// | AC-07.e | ac07_e_at_most_three_error_cards |
// | AC-07.f | ac07_f_mod_z_runs_the_undo, ac07_f_mod_z_in_url_input_is_left_to_the_field |
// | AC-07.g | ac07_g_no_toasts_left |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MAC, byTestId, errorInfo, one, openRequest, tr } from '../harness';
import { trCode } from '../m2/helpers';
import { ID, bootShop, click, errorCard, exists, find, gone, load, settle, statusMessage, text } from './helpers';

type Json = any;

async function notifyStore(): Promise<Json> {
  return load<Json>('lib/stores/notify.ts');
}

afterEach(() => vi.useRealTimers());

describe('status message', () => {
  it('ac07_a_status_message_with_undo_runs_once_and_hides', async () => {
    await bootShop();
    const { notify } = await notifyStore();
    const undo = vi.fn(async () => undefined);
    notify.status('notify-moved-to-trash', { count: 2 }, { undo });
    const msg = await statusMessage();
    expect(msg.closest('[data-testid="status-bar"]')).not.toBeNull();
    expect(msg.getAttribute('role')).toBe('status');
    expect(msg.getAttribute('aria-live') ?? 'polite').toBe('polite');
    expect(text(msg)).toContain(tr('en', 'notify-moved-to-trash', { count: 2 }));
    await click('status-message-undo', msg);
    await waitFor(() => expect(undo).toHaveBeenCalledTimes(1));
    await gone('status-message');
    expect(undo).toHaveBeenCalledTimes(1);
  });

  it('ac07_b_new_message_replaces_old', async () => {
    await bootShop();
    const { notify } = await notifyStore();
    notify.status('notify-moved-to-trash', { count: 1 });
    await statusMessage();
    notify.status('notify-env-deleted', { name: 'Dev' });
    await waitFor(() => expect(text(one('status-message'))).toContain(tr('en', 'notify-env-deleted', { name: 'Dev' })));
    expect(byTestId('status-message')).toHaveLength(1);
  });

  it('ac07_b_auto_hide_unless_hovered_or_warned', async () => {
    await bootShop();
    const mod = await notifyStore();
    const { notify, STATUS_MS } = mod;
    expect(STATUS_MS).toBe(8000);
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const step = async (ms: number) => {
      vi.advanceTimersByTime(ms);
      await tick();
    };

    notify.status('notify-moved-to-trash', { count: 1 });
    await tick();
    expect(one('status-message')).not.toBeNull();
    await step(STATUS_MS - 200);
    expect(one('status-message'), 'still shown before 8 s').not.toBeNull();
    await step(400);
    expect(one('status-message'), 'hidden after 8 s').toBeNull();

    notify.status('notify-moved-to-trash', { count: 1 });
    await tick();
    await fireEvent.mouseEnter(one('status-message')!);
    await fireEvent.pointerEnter(one('status-message')!);
    await step(STATUS_MS * 2);
    expect(one('status-message'), 'kept while hovered').not.toBeNull();

    notify.status('import-done', { count: 3 }, { warnings: [{ code: 'import.script_kept', args: {}, message: 'm' }] });
    await tick();
    await step(STATUS_MS * 2);
    expect(one('status-message'), 'kept with warnings').not.toBeNull();
  });

  it('ac07_c_warnings_button_opens_translated_list', async () => {
    await bootShop();
    const { notify } = await notifyStore();
    const warnings = [
      { code: 'import.script_kept', args: { location: 'pre' }, message: 'x' },
      { code: 'import.graphql_as_raw', args: { location: 'q' }, message: 'x' },
      { code: 'import.body_disabled', args: { location: 'b' }, message: 'x' },
    ];
    notify.status('import-done', { count: 4 }, { warnings });
    const msg = await statusMessage();
    const button = await find('status-message-warnings', msg);
    expect(text(button)).toContain('3');
    await fireEvent.click(button);
    const sheet = await find('warnings-sheet');
    for (const w of warnings) expect(text(sheet)).toContain(trCode('en', w.code, w.args));
  });
});

describe('error cards', () => {
  it('ac07_d_error_card_parts', async () => {
    await bootShop();
    const { notify } = await notifyStore();
    const run = vi.fn();
    const info = errorInfo('workspace.path_outside', { path: '/etc/passwd' }, 'path is outside the workspace: /etc/passwd');
    notify.error(info, { action: { labelKey: 'notify-undo', run } });
    const card = await errorCard('workspace.path_outside');
    expect(card.getAttribute('role')).toBe('alert');
    expect(text(card)).toContain(trCode('en', 'workspace.path_outside', { path: '/etc/passwd' }));
    expect(text(one('error-card-code', card))).toBe('workspace.path_outside');
    await click('error-card-details', card);
    await waitFor(() => expect(text(card)).toContain('/etc/passwd'));
    await click('error-card-action', card);
    expect(run).toHaveBeenCalledTimes(1);
    await click('error-card-close', card);
    await gone('error-card');
  });

  it('ac07_e_at_most_three_error_cards', async () => {
    await bootShop();
    const { notify } = await notifyStore();
    for (const code of ['http.timeout', 'http.dns', 'http.connect', 'http.tls']) notify.error(errorInfo(code));
    await waitFor(() => expect(byTestId('error-card')).toHaveLength(3));
    const codes = byTestId('error-card').map((c) => text(one('error-card-code', c)));
    expect(codes.sort()).toEqual(['http.connect', 'http.dns', 'http.tls']);
  });
});

function modZ(target: Element): KeyboardEvent {
  const ev = new KeyboardEvent('keydown', { key: 'z', code: 'KeyZ', metaKey: MAC, ctrlKey: !MAC, bubbles: true, cancelable: true });
  target.dispatchEvent(ev);
  return ev;
}

describe('undo shortcut', () => {
  it('ac07_f_mod_z_runs_the_undo', async () => {
    await bootShop();
    const { notify } = await notifyStore();
    const undo = vi.fn(async () => undefined);
    notify.status('notify-moved-to-trash', { count: 1 }, { undo });
    await statusMessage();
    (document.activeElement as HTMLElement | null)?.blur();
    modZ(document.body);
    await waitFor(() => expect(undo).toHaveBeenCalledTimes(1));
  });

  it('ac07_f_mod_z_in_url_input_is_left_to_the_field', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    const { notify } = await notifyStore();
    const undo = vi.fn(async () => undefined);
    notify.status('notify-moved-to-trash', { count: 1 }, { undo });
    await statusMessage();
    const url = await find('url-input');
    url.focus();
    const ev = modZ(url);
    await settle(50);
    expect(undo).not.toHaveBeenCalled();
    expect(ev.defaultPrevented).toBe(false);
  });
});

describe('old toasts', () => {
  it('ac07_g_no_toasts_left', async () => {
    await bootShop();
    expect(one('toast-stack')).toBeNull();
    expect(exists('lib/stores/toasts.ts')).toBe(false);
    expect(exists('lib/components/common/Toasts.svelte')).toBe(false);
  });
});
