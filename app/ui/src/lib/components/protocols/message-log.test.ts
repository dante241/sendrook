// The shared message log of a realtime session, rendered directly with a mocked engine: rows on a
// virtual list in time order with local time and size, follow-tail, the text filter and the
// All / Sent / Received switch, Clear, keyboard selection and the detail aside fed by `session_message`.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MessageBody, SessionMessage_Serialize } from '../../bindings';
import { setLang, t } from '../../i18n';
import VirtualList from '../../ui/VirtualList.svelte';
import { calls, mockCommands } from '../../../test/ipc-mock';
import MessageLog from './MessageLog.svelte';
import { MESSAGE_ROW_HEIGHT, formatTime } from './message-log';

type Any = any;
type Fs = { readFileSync(path: string, encoding: 'utf8'): string };
// Vitest blanks CSS imports (even `?raw`), so the token sheet is read from disk.
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(
  'node:fs',
) as Fs;
const here = decodeURIComponent(new URL(import.meta.url).pathname).replace(/^\/([A-Za-z]:)/, '$1');
const tokens = fs.readFileSync(here.replace(/components\/protocols\/[^/]+$/, 'styles/tokens.css'), 'utf8');

const TAB = 'tab-chat';

/** Local wall-clock time on the fixture day, in microseconds. */
const at = (h: number, m: number, s: number, ms: number) => new Date(2026, 11, 13, h, m, s, ms).getTime() * 1000;

function msg(
  seq: number,
  dir: SessionMessage_Serialize['dir'],
  atUs: number,
  preview: string,
  size: number,
  kind: SessionMessage_Serialize['kind'] = dir === 'info' ? 'open' : 'text',
): SessionMessage_Serialize {
  return { seq, dir, at_unix_us: atUs, kind, preview, size, sse_event: null, sse_id: null };
}

const BOT = '{"type":"msg","from":"bot","text":"build #412 passed"}';
const PLAIN = 'plain words, not { json';

const FIXTURE: SessionMessage_Serialize[] = [
  msg(1, 'info', at(23, 11, 2, 114), 'chat.v2', 0),
  msg(2, 'sent', at(23, 11, 2, 301), '{"type":"join","room":"ops"}', 28),
  msg(3, 'received', at(23, 11, 2, 355), '{"type":"history","count":20}', 1843),
  msg(4, 'received', at(23, 13, 47, 20), '{"type":"msg","from":"an","text":"deploy xong chưa?"}', 58),
  msg(5, 'received', at(23, 14, 10, 881), BOT, 61),
  msg(6, 'sent', at(23, 14, 30, 4), '{"type":"ping"}', 15),
  msg(7, 'received', at(23, 14, 30, 62), '{"type":"pong"}', 15),
];
const TIMES = ['23:11:02.114', '23:11:02.301', '23:11:02.355', '23:13:47.020', '23:14:10.881', '23:14:30.004', '23:14:30.062'];

const BODIES: Record<number, MessageBody> = {
  5: { format: 'text', data: BOT, size: 61, truncated: false },
  6: { format: 'text', data: PLAIN, size: PLAIN.length, truncated: false },
};

/** Rows `1..n` of received text, one second apart. */
const many = (n: number, from = 1) =>
  Array.from({ length: n }, (_, i) => msg(from + i, 'received', at(23, 0, 0, 0) + (from + i) * 1_000_000, `line ${from + i}`, 8));

const one = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const text = (el: Element) => el.textContent?.replace(/\s+/g, ' ').trim() ?? '';
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="message-log-row"]'));
const seqs = () => rows().map((r) => Number(r.dataset.seq));
const row = (seq: number) => rows().find((r) => Number(r.dataset.seq) === seq);
const selected = () => rows().filter((r) => r.getAttribute('aria-selected') === 'true');
const SIZE = /\d+(?:[.,]\d+)?\s?(?:B|KB|MB)\b/;

async function find(id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

/** The ancestors of `el` up to (and including) `root`: the scroll container is one of them. */
function ancestors(el: HTMLElement, root: HTMLElement): HTMLElement[] {
  const out: HTMLElement[] = [];
  for (let p = el.parentElement; p; p = p.parentElement) {
    out.push(p);
    if (p === root) break;
  }
  return out;
}

/** The user scrolls the list to `top`: whichever ancestor scrolls gets the position and the event. */
async function scrollTo(root: HTMLElement, top: number) {
  for (const el of ancestors(rows()[0] ?? root.querySelector<HTMLElement>('[data-index]')!, root)) {
    el.scrollTop = top;
    await fireEvent.scroll(el);
  }
}

function setup(over: Record<string, unknown> = {}) {
  const onClear = vi.fn();
  const view = render(MessageLog as Any, { tabId: TAB, rows: FIXTURE, onClear, ...over });
  return { ...view, onClear };
}

async function pick(label: string) {
  const dir = await find('message-log-dir');
  const button = Array.from(dir.querySelectorAll('button')).find((b) => text(b) === label);
  if (!button) throw new Error(`no ${label} option`);
  await fireEvent.click(button);
}

async function filter(value: string) {
  const el = await find('message-log-filter');
  const input = el instanceof HTMLInputElement ? el : el.querySelector('input')!;
  await fireEvent.input(input, { target: { value } });
}

beforeEach(() => {
  setLang('en');
  mockCommands({
    session_message: (a: Any) => BODIES[a.seq] ?? { format: 'text', data: '', size: 0, truncated: false },
    session_clear: () => null,
  });
});

afterEach(() => {
  cleanup();
  setLang('en');
});

describe('AC-24.a rows, time and size', () => {
  it('ac24_a_message_row_height_is_the_log_row_token', () => {
    expect(MESSAGE_ROW_HEIGHT).toBe(28);
    expect(tokens).toMatch(/--row-h-log:\s*28px\s*;/);
  });

  it('ac24_a_format_time_is_local_hh_mm_ss_mmm', () => {
    expect(FIXTURE.map((m) => formatTime(m.at_unix_us, 'en'))).toEqual(TIMES);
  });

  it('ac24_a_seven_fixture_rows_in_order_with_their_time_and_size', async () => {
    setup();
    await find('message-log');
    expect(seqs()).toEqual([1, 2, 3, 4, 5, 6, 7]);
    rows().forEach((r, i) => expect(text(r)).toContain(TIMES[i]));
    expect(text(row(2)!)).toContain('28 B');
    expect(text(row(3)!)).toContain('1.8 KB');
    expect(text(row(4)!)).toContain('58 B');
    expect(text(row(1)!)).not.toMatch(SIZE);
    expect(rows().map((r) => r.dataset.dir)).toEqual(FIXTURE.map((m) => m.dir));
  });
});

describe('AC-24.b filter and direction', () => {
  it('ac24_b_sent_received_all', async () => {
    setup();
    await pick(t('realtime-log-sent'));
    expect(seqs()).toEqual([2, 6]);
    await pick(t('realtime-log-received'));
    expect(seqs()).toEqual([3, 4, 5, 7]);
    await pick(t('realtime-log-all'));
    expect(seqs()).toHaveLength(7);
  });

  it('ac24_b_text_filter_is_case_insensitive_on_the_preview', async () => {
    setup();
    await filter('bot');
    expect(seqs()).toEqual([5]);
    await filter('BOT');
    expect(seqs()).toEqual([5]);
    await filter('');
    expect(seqs()).toHaveLength(7);
  });
});

describe('AC-24.c virtual rows', () => {
  it('ac24_c_ten_thousand_rows_keep_at_most_sixty_in_the_dom', async () => {
    setup({ rows: many(10_000) });
    await find('message-log');
    await waitFor(() => expect(rows().length).toBeGreaterThan(0));
    expect(rows().length).toBeLessThanOrEqual(60);
  });

  it('ac24_c_the_selected_row_stays_in_the_dom_when_scrolled_away', async () => {
    setup({ rows: many(10_000) });
    const log = await find('message-log');
    await waitFor(() => expect(row(1)).toBeDefined());
    await fireEvent.click(row(1)!);
    await scrollTo(log, 5_000 * MESSAGE_ROW_HEIGHT);
    expect(row(1)?.getAttribute('aria-selected')).toBe('true');
    expect(rows().length).toBeLessThanOrEqual(60);
  });
});

describe('AC-24.d follow-tail', () => {
  it('ac24_d_follows_at_the_bottom_stops_when_scrolled_up_and_resumes_at_the_bottom', async () => {
    const view = setup({ rows: many(3) });
    const log = await find('message-log');
    await waitFor(() => expect(seqs()).toEqual([1, 2, 3]));

    // At the bottom: new rows scroll the newest into view.
    await view.rerender({ rows: many(60) });
    await waitFor(() => expect(row(60)).toBeDefined());

    // Scrolled up: a new row leaves the position alone.
    await scrollTo(log, 0);
    const scroller = ancestors(rows()[0], log);
    await view.rerender({ rows: many(61) });
    flushSync();
    expect(scroller.map((el) => el.scrollTop)).toEqual(scroller.map(() => 0));
    expect(row(61)).toBeUndefined();

    // Back at the bottom: following again.
    await scrollTo(log, 61 * MESSAGE_ROW_HEIGHT);
    await view.rerender({ rows: many(62) });
    await waitFor(() => expect(row(62)).toBeDefined());
  });

  it('ac24_d_virtual_list_reports_whether_the_scroll_is_at_the_end', () => {
    const target = document.createElement('div');
    document.body.appendChild(target);
    const onscroll = vi.fn();
    const items = Array.from({ length: 500 }, (_, i) => i);
    const snippet = createRawSnippet<[number, number]>((_item, index) => ({
      render: () => `<span data-index="${index()}"></span>`,
    }));
    const list = mount(VirtualList as Any, {
      target,
      props: { items, rowHeight: MESSAGE_ROW_HEIGHT, row: snippet, onscroll },
    });
    flushSync();
    try {
      const scroll = (top: number) => {
        for (const el of ancestors(target.querySelector<HTMLElement>('[data-index]')!, target)) {
          el.scrollTop = top;
          el.dispatchEvent(new Event('scroll'));
        }
        flushSync();
      };
      scroll(0);
      expect(onscroll).toHaveBeenLastCalledWith(false);
      scroll(items.length * MESSAGE_ROW_HEIGHT);
      expect(onscroll).toHaveBeenLastCalledWith(true);
    } finally {
      unmount(list);
      target.remove();
    }
  });
});

describe('AC-24.e clear', () => {
  it('ac24_e_clear_empties_the_view_and_clears_the_engine_log_once', async () => {
    const view = setup();
    view.onClear.mockImplementation(() => view.rerender({ rows: [] }));
    await fireEvent.click(await find('message-log-clear'));
    await waitFor(() => expect(rows()).toHaveLength(0));
    expect(calls('session_clear')).toEqual([{ tabId: TAB }]);
  });
});

describe('AC-24.f detail aside', () => {
  it('ac24_f_selecting_a_row_shows_its_time_and_pretty_json', async () => {
    setup();
    await find('message-log');
    await fireEvent.click(row(5)!);
    await waitFor(() => expect(calls('session_message')).toEqual([{ tabId: TAB, seq: 5 }]));
    const detail = await find('message-detail');
    await waitFor(() => {
      expect(text(detail)).toContain(t('realtime-detail-title'));
      expect(text(detail)).toContain('23:14:10.881');
      const pretty = Array.from(detail.querySelectorAll<HTMLElement>('*')).find((el) => {
        const body = el.textContent?.trim() ?? '';
        try {
          return body.split('\n').length === 5 && JSON.stringify(JSON.parse(body)) === JSON.stringify(JSON.parse(BOT));
        } catch {
          return false;
        }
      });
      expect(pretty).toBeDefined();
    });
  });

  it('ac24_f_a_message_that_is_not_json_shows_as_plain_text', async () => {
    setup();
    await find('message-log');
    await fireEvent.click(row(6)!);
    const detail = await find('message-detail');
    await waitFor(() => expect(detail.textContent).toContain(PLAIN));
  });
});

describe('AC-24.g user text and keyboard', () => {
  it.each(['en', 'vi'])('ac24_g_server_text_shows_verbatim_in_%s', async (lang) => {
    setLang(lang);
    setup();
    await find('message-log');
    expect(text(row(4)!)).toContain('deploy xong chưa?');
  });

  it('ac24_g_arrow_keys_move_the_selection', async () => {
    setup();
    await find('message-log');
    await fireEvent.click(row(4)!);
    expect(selected().map((r) => Number(r.dataset.seq))).toEqual([4]);
    await fireEvent.keyDown(row(4)!, { key: 'ArrowDown' });
    await waitFor(() => expect(selected().map((r) => Number(r.dataset.seq))).toEqual([5]));
    await fireEvent.keyDown(row(5)!, { key: 'ArrowUp' });
    await fireEvent.keyDown(row(4)!, { key: 'ArrowUp' });
    await waitFor(() => expect(selected().map((r) => Number(r.dataset.seq))).toEqual([3]));
    await waitFor(() => expect(calls('session_message').at(-1)).toEqual({ tabId: TAB, seq: 3 }));
  });
});

describe('AC-25.e keyboard and labels', () => {
  it('ac25_e_direction_switch_follows_the_arrow_keys', async () => {
    setup();
    const dir = await find('message-log-dir');
    const all = Array.from(dir.querySelectorAll('button')).find((b) => text(b) === t('realtime-log-all'))!;
    await fireEvent.keyDown(all, { key: 'ArrowRight' });
    await waitFor(() => expect(seqs()).toEqual([2, 6]));
  });

  it('ac25_e_the_log_list_has_an_accessible_name', async () => {
    setup();
    const log = await find('message-log');
    const labelled = ancestors(rows()[0], log).find((el) => el.hasAttribute('aria-label'));
    expect(labelled?.getAttribute('aria-label')?.trim()).toBeTruthy();
  });
});
