// The Realtime editor of `Chat stream` / `Live prices` (Fixture GUI): connect / disconnect over
// `session://<tab>` events, the status pill and summary, the composer and saved messages, the Connection
// card, the collapsed config strip, and the MessageLog (times, sizes, filters, virtualisation, clear,
// detail aside, keyboard), plus the vi strings, a11y hooks and the long-URL title.
//
// | Clause       | Tests |
// | AC-23.a–i    | ac23_* |
// | AC-24.a–c, e–g | ac24_* (AC-24.d follow-tail needs real layout: jsdom has no scroll geometry) |
// | AC-25.d      | ac25_d_* |
// | AC-25.e      | ac25_e_* (breadcrumb buttons and completion keys in graphql.test.ts) |
// | AC-27        | ac27_* (the long-URL title; the viewport sweep is responsive.js) |

import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { calls, errorInfo, press, userSettings } from '../harness';
import {
  BOT,
  P,
  SAVED,
  TIMES,
  arg,
  bootProto,
  byTestId,
  callCount,
  chatWithLog,
  closedEvent,
  connect,
  control,
  emitAll,
  find,
  isOn,
  lastCall,
  logRowEls,
  message,
  atUs,
  one,
  openRequest,
  order,
  pick,
  protoRequests,
  setText,
  settle,
  text,
  tr,
  valueOf,
  type Json,
} from './helpers';

afterEach(async () => {
  cleanup();
  await settle(30);
});

const status = () => text(one('realtime-status'));
const connectLabel = () => text(one('realtime-connect'));

function inputIn(el: HTMLElement): HTMLInputElement {
  const i = (el.matches('input') ? el : el.querySelector('input')) as HTMLInputElement | null;
  if (!i) throw new Error(`${el.dataset.testid} has no input`);
  return i;
}

function callsOf(cmd: string): Json[] {
  return calls(cmd as never) as Json[];
}

function realtimeEdits(): Json[] {
  return callsOf('request_edit').filter((c) => c.edit && 'Realtime' in c.edit);
}

describe('AC-23 RealtimeEditor', () => {
  it('ac23_a_connect_listens_before_session_open', async () => {
    await bootProto();
    await openRequest(P.chat, true);
    expect(text(await find('realtime-connect'))).toBe(tr('en', 'realtime-connect'));
    await fireEvent.click(await find('realtime-connect'));
    await waitFor(() => expect(callCount('session_open')).toBe(1));
    const tab = arg(lastCall('session_open'), 'tab_id');
    expect(lastCall('session_open')).toMatchObject({ id: P.chat });
    const listened = order.indexOf(`listen:session://${tab}`);
    expect(listened, order.join(', ')).toBeGreaterThanOrEqual(0);
    expect(listened).toBeLessThan(order.indexOf('session_open'));
  });

  it('ac23_b_open_shows_live_disconnect_subprotocol_and_a_counting_summary', async () => {
    await bootProto();
    const tab = await connect(P.chat);
    await waitFor(() => expect(status()).toBe(tr('en', 'realtime-status-live')));
    expect(connectLabel()).toBe(tr('en', 'realtime-disconnect'));
    const card = await find('connection-card');
    expect(text(card)).toContain(tr('en', 'realtime-connection-subprotocol'));
    expect(text(card)).toContain('chat.v2');
    const count = () => Number(/(\d+) messages/.exec(text(one('realtime-summary')))?.[1] ?? NaN);
    await waitFor(() => expect(text(one('realtime-summary'))).toMatch(/^Connected .+ · \d+ messages$/));
    const before = count();
    await emitAll(tab, [message(10, 'sent', 'text', 'a', 1, atUs(23, 12, 0, 0)), message(11, 'received', 'text', 'a', 1, atUs(23, 12, 0, 1))]);
    await waitFor(() => expect(count()).toBe(before + 2));
  });

  it('ac23_c_disconnect_closes_and_a_server_close_is_logged', async () => {
    await bootProto();
    const tab = await connect(P.chat);
    await waitFor(() => expect(connectLabel()).toBe(tr('en', 'realtime-disconnect')));
    await fireEvent.click(await find('realtime-connect'));
    await waitFor(() => expect(callCount('session_close')).toBe(1));
    expect(arg(lastCall('session_close'), 'tab_id')).toBe(tab);
    await emitAll(tab, [closedEvent(4000, 'bye')]);
    await waitFor(() => expect(status()).toBe(tr('en', 'realtime-status-closed')));
    expect(connectLabel()).toBe(tr('en', 'realtime-connect'));
    const info = logRowEls().filter((r) => r.dataset.dir === 'info');
    expect(info.map(text).join(' | ')).toContain(tr('en', 'realtime-log-closed', { code: 4000, reason: 'bye' }));
  });

  it('ac23_d_composer_sends_json_and_shows_invalid_json_inline', async () => {
    await bootProto();
    const tab = await connect(P.chat);
    await pick(await find('composer-format'), tr('en', 'realtime-composer-json'));
    const body = '{"type":"msg","text":"ok, rollout 20%"}';
    await setText(await find('composer-text'), body);
    await fireEvent.click(await find('composer-send'));
    await waitFor(() => expect(callCount('session_send')).toBe(1));
    expect(lastCall('session_send')).toEqual({ tabId: tab, message: { format: 'json', text: body } });
  });

  it('ac23_d_invalid_json_error_sits_in_the_composer_without_a_row', async () => {
    await bootProto({
      handlers: {
        session_send: () => {
          throw errorInfo('ws.json_invalid', { line: '1', column: '1' });
        },
      },
    });
    await connect(P.chat);
    const rows = logRowEls().length;
    await pick(await find('composer-format'), tr('en', 'realtime-composer-json'));
    await setText(await find('composer-text'), '{');
    await fireEvent.click(await find('composer-send'));
    const composer = await find('composer');
    await waitFor(() => expect(text(composer.querySelector('.err'))).toContain(tr('en', 'ws-json_invalid', { line: '1', column: '1' })));
    expect(logRowEls()).toHaveLength(rows);
  });

  it('ac23_e_saved_messages_fill_the_composer_and_save_current_adds_one', async () => {
    await bootProto();
    await connect(P.chat);
    const saved = await find('composer-saved');
    const names = saved.querySelector('select') ? Array.from(saved.querySelectorAll('option')).map((o) => text(o)) : [text(saved)];
    for (const s of SAVED) expect(names.join(' | ')).toContain(s.name);
    await pick(saved, 'ping');
    await waitFor(() => expect(valueOf(one('composer-text')!)).toBe('{"type":"ping"}'));
    const format = one('composer-format')!;
    const fmt = format.querySelector('select');
    if (fmt) expect(text(fmt.selectedOptions[0])).toBe(tr('en', 'realtime-composer-json'));
    else expect(isOn(control(format, tr('en', 'realtime-composer-json')))).toBe(true);

    await pick(await find('composer-saved'), tr('en', 'realtime-composer-save'));
    const sheet = await waitFor(() => {
      const d = document.querySelector<HTMLElement>('[role="dialog"]');
      if (!d) throw new Error('no name sheet');
      return d;
    });
    const name = sheet.querySelector('input') as HTMLInputElement;
    await fireEvent.input(name, { target: { value: 'greet' } });
    await fireEvent.keyDown(name, { key: 'Enter' });
    await waitFor(() => expect(realtimeEdits()).toHaveLength(1));
    const edit = realtimeEdits()[0];
    expect(edit.id).toBe(P.chat);
    const messages = edit.edit.Realtime.messages;
    expect(messages.slice(0, 3)).toEqual(SAVED);
    expect(messages[3]).toEqual({ name: 'greet', format: 'json', text: '{"type":"ping"}' });
  });

  it('ac23_f_sse_has_no_composer_and_sse_selected', async () => {
    await bootProto();
    await openRequest(P.prices, true);
    const seg = await find('realtime-kind');
    expect(isOn(control(seg, tr('en', 'realtime-kind-sse')))).toBe(true);
    expect(isOn(control(seg, tr('en', 'realtime-kind-websocket')))).toBe(false);
    // MQTT and Socket.IO can be picked: each has its own session dialect.
    expect(control(seg, tr('en', 'realtime-kind-mqtt')).getAttribute('aria-disabled')).not.toBe('true');
    expect(control(seg, tr('en', 'realtime-kind-socketio')).getAttribute('aria-disabled')).not.toBe('true');
    await settle(60);
    expect(one('composer')).toBeNull();
  });

  it('ac23_g_ping_and_reconnect_edit_the_realtime_spec', async () => {
    const requests = protoRequests();
    requests[P.chat] = { ...requests[P.chat], realtime: { messages: SAVED, ping_interval_s: null, reconnect: null } };
    await bootProto({}, requests);
    await openRequest(P.chat, true);
    const ping = inputIn(await find('connection-ping'));
    await fireEvent.input(ping, { target: { value: '30' } });
    await fireEvent.change(ping, { target: { value: '30' } });
    await fireEvent.blur(ping);
    await waitFor(() => expect(realtimeEdits().at(-1)?.edit.Realtime.ping_interval_s).toBe(30));
    await fireEvent.input(ping, { target: { value: '' } });
    await fireEvent.change(ping, { target: { value: '' } });
    await fireEvent.blur(ping);
    await waitFor(() => expect(realtimeEdits().at(-1)?.edit.Realtime.ping_interval_s ?? null).toBeNull());
    const n = realtimeEdits().length;
    const reconnect = await find('connection-reconnect');
    await fireEvent.click(reconnect.querySelector('input') ?? reconnect);
    await waitFor(() => expect(realtimeEdits().length).toBeGreaterThan(n));
    expect(realtimeEdits().at(-1)!.edit.Realtime.reconnect).toBe(true);
  });

  it('ac23_h_reconnecting_shows_connecting_and_busy_is_an_error_card', async () => {
    await bootProto();
    const tab = await connect(P.chat);
    await emitAll(tab, [{ type: 'reconnecting', attempt: 1, delay_ms: 1000 }]);
    await waitFor(() => expect(status()).toBe(tr('en', 'realtime-status-connecting')));

    cleanup();
    await bootProto({
      handlers: {
        session_open: () => {
          throw errorInfo('session.busy');
        },
      },
    });
    await openRequest(P.chat, true);
    await fireEvent.click(await find('realtime-connect'));
    await waitFor(() => {
      const card = byTestId('error-card').find((c) => c.dataset.code === 'session.busy' || text(one('error-card-code', c)) === 'session.busy');
      expect(card, 'an error card for session.busy').toBeDefined();
    });
    expect(connectLabel()).toBe(tr('en', 'realtime-connect'));
  });

  it('ac23_i_headers_auth_settings_sit_in_a_collapsed_strip', async () => {
    await bootProto();
    await openRequest(P.chat, true);
    const editor = await find('realtime-editor');
    const toggle = await find('realtime-config-toggle', editor);
    expect(text(toggle)).toContain(tr('en', 'realtime-config-toggle'));
    expect(editor.querySelector('[data-testid="kv-table"]')).toBeNull();
    await fireEvent.click(toggle);
    await waitFor(() => expect(editor.querySelector('[data-testid="kv-table"]')).not.toBeNull());
    const keys = Array.from(editor.querySelectorAll<HTMLInputElement>('[data-testid="kv-table"] input')).map((i) => i.value);
    expect(keys).toContain('X-Trace');
    const auth = Array.from(editor.querySelectorAll('[role="tab"], button')).find((b) => text(b) === 'Auth');
    if (auth) await fireEvent.click(auth);
    await waitFor(() => expect(editor.querySelector('[data-testid="auth-editor"]')).not.toBeNull());
  });
});

describe('AC-24 MessageLog', () => {
  it('ac24_a_rows_in_order_with_local_times_and_sizes', async () => {
    await chatWithLog();
    const rows = logRowEls();
    expect(rows.map((r) => r.dataset.seq)).toEqual(['1', '2', '3', '4', '5', '6', '7']);
    rows.forEach((r, i) => expect(text(r), `row ${i + 1}`).toContain(TIMES[i]));
    expect(text(rows[1])).toContain('28 B');
    expect(text(rows[2])).toContain('1.8 KB');
    expect(text(rows[3])).toContain('58 B');
    expect(rows[0].dataset.dir).toBe('info');
    expect(text(rows[0])).not.toMatch(/\d B\b|\d KB\b/);
  });

  it('ac24_b_direction_and_text_filters', async () => {
    await chatWithLog();
    const dir = await find('message-log-dir');
    await pick(dir, tr('en', 'realtime-log-sent'));
    await waitFor(() => expect(logRowEls()).toHaveLength(2));
    await pick(dir, tr('en', 'realtime-log-received'));
    await waitFor(() => expect(logRowEls()).toHaveLength(4));
    await pick(dir, tr('en', 'realtime-log-all'));
    await waitFor(() => expect(logRowEls()).toHaveLength(7));
    const filter = inputIn(await find('message-log-filter'));
    await fireEvent.input(filter, { target: { value: 'bot' } });
    await waitFor(() => expect(logRowEls()).toHaveLength(1));
    await fireEvent.input(filter, { target: { value: 'BOT' } });
    await waitFor(() => expect(logRowEls()).toHaveLength(1));
    expect(logRowEls()[0].dataset.seq).toBe('5');
  });

  // 10 000 messages, each rendered as it arrives: about 11 s locally, over 60 s on the Windows CI runner.
  it('ac24_c_ten_thousand_rows_keep_at_most_sixty_in_the_dom', { timeout: 240_000 }, async () => {
    await bootProto();
    const tab = await connect(P.chat);
    const rows: Json[] = [];
    for (let i = 1; i <= 10_000; i++) rows.push(message(i, 'received', 'text', `m${i}`, 2, atUs(23, 11, 2, 0) + i));
    await emitAll(tab, rows);
    await settle(200);
    await waitFor(() => expect(logRowEls().length).toBeGreaterThan(0));
    expect(logRowEls().length).toBeLessThanOrEqual(60);
  });

  it('ac24_e_clear_empties_the_view_and_the_session_log', async () => {
    const tab = await chatWithLog();
    await fireEvent.click(await find('message-log-clear'));
    await waitFor(() => expect(logRowEls()).toHaveLength(0));
    expect(callCount('session_clear')).toBe(1);
    expect(arg(lastCall('session_clear'), 'tab_id')).toBe(tab);
  });

  it('ac24_f_selected_row_shows_pretty_json_or_plain_text', async () => {
    const tab = await chatWithLog({
      handlers: {
        session_message: (a: Json) =>
          Number(a.seq) === 5
            ? { format: 'text', data: BOT, size: 61, truncated: false }
            : { format: 'text', data: 'plain words, not json', size: 21, truncated: false },
      },
    });
    const row5 = logRowEls().find((r) => r.dataset.seq === '5')!;
    await fireEvent.click(row5);
    await waitFor(() => expect(lastCall('session_message')).toMatchObject({ seq: 5 }));
    expect(arg(lastCall('session_message'), 'tab_id')).toBe(tab);
    const detail = await find('message-detail');
    await waitFor(() => expect(text(detail)).toContain('"from": "bot"'));
    expect(text(detail)).toContain(tr('en', 'realtime-detail-title'));
    expect(text(detail)).toContain('23:14:10.881');
    const cmLines = detail.querySelectorAll('.cm-line');
    const lines = cmLines.length
      ? Array.from(cmLines).map((l) => l.textContent ?? '')
      : (detail.querySelector('pre, code')?.textContent ?? '').split('\n').filter((l) => l.trim());
    expect(lines).toHaveLength(5);

    await fireEvent.click(logRowEls().find((r) => r.dataset.seq === '4')!);
    await waitFor(() => expect(text(one('message-detail'))).toContain('plain words, not json'));
  });

  it('ac24_g_server_text_is_verbatim_in_en_and_vi_and_rows_follow_arrow_keys', async () => {
    await chatWithLog();
    expect(text(logRowEls()[3])).toContain('deploy xong chưa?');
    const row5 = logRowEls().find((r) => r.dataset.seq === '5')!;
    await fireEvent.click(row5);
    await waitFor(() => expect(row5.getAttribute('aria-selected')).toBe('true'));
    await fireEvent.keyDown(document.activeElement ?? one('message-log')!, { key: 'ArrowDown' });
    await waitFor(() => expect(logRowEls().find((r) => r.dataset.seq === '6')!.getAttribute('aria-selected')).toBe('true'));
    await fireEvent.keyDown(document.activeElement ?? one('message-log')!, { key: 'ArrowUp' });
    await waitFor(() => expect(logRowEls().find((r) => r.dataset.seq === '5')!.getAttribute('aria-selected')).toBe('true'));

    cleanup();
    await chatWithLog({ settings: userSettings({ onboarding_seen: true, language: 'vi' }) });
    expect(text(logRowEls()[3])).toContain('deploy xong chưa?');
  });
});

describe('AC-25 vi and a11y of the Realtime editor', () => {
  it('ac25_d_vi_strings_in_realtime_and_graphql_editors', async () => {
    await bootProto({ settings: userSettings({ onboarding_seen: true, language: 'vi' }) });
    await connect(P.chat);
    const filter = inputIn(await find('message-log-filter'));
    const vi = tr('vi', 'realtime-log-filter');
    expect([filter.placeholder, filter.getAttribute('aria-label')]).toContain(vi);
    expect(text(one('realtime-connect'))).toBe(tr('vi', 'realtime-disconnect'));

    await openRequest(P.countries, true);
    const editor = await find('graphql-editor');
    const tabs = Array.from(editor.querySelectorAll('[role="tab"]')).map(text);
    expect(tabs.some((t) => t.startsWith(tr('vi', 'graphql-tab-query')))).toBe(true);
  });

  it('ac25_e_status_pill_is_polite_live_and_the_log_is_labelled', async () => {
    await chatWithLog();
    expect(one('realtime-status')!.getAttribute('aria-live')).toBe('polite');
    const log = one('message-log')!;
    const labelled = log.getAttribute('aria-label') ?? log.querySelector('[aria-label]')?.getAttribute('aria-label') ?? '';
    expect(labelled.length).toBeGreaterThan(0);
  });

  it('ac25_e_segmented_moves_with_arrow_keys', async () => {
    await bootProto();
    await openRequest(P.chat, true);
    const seg = await find('realtime-kind');
    const ws = control(seg, tr('en', 'realtime-kind-websocket'));
    ws.focus();
    press('ArrowRight', {}, ws);
    await settle(60);
    const sse = control(seg, tr('en', 'realtime-kind-sse'));
    const moved = document.activeElement === sse || callsOf('request_edit').some((c: Json) => c.edit?.Kind === 'sse');
    expect(moved, 'ArrowRight reaches SSE').toBe(true);
  });
});

describe('AC-27 long URL', () => {
  it('ac27_long_websocket_url_is_cut_with_a_full_title', async () => {
    const requests = protoRequests();
    const url = `wss://{{chatHost}}/ws/chat?room=${'o'.repeat(200 - 'wss://{{chatHost}}/ws/chat?room='.length)}`;
    expect(url).toHaveLength(200);
    requests[P.chat] = { ...requests[P.chat], url };
    await bootProto({}, requests);
    await openRequest(P.chat, true);
    const el = await find('realtime-url');
    expect(el.getAttribute('title')).toBe(url);
  });
});
