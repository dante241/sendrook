// History list store: while `historyEntries` is subscribed it loads the first page from
// `history_list`, follows `history://changed`, searches `historyText` with a 150 ms debounce, pages with
// `loadMoreHistory()` (the page's `next` cursor) and keeps `history.unavailable` / `history.too_new`
// in `historyError` without asking again until the history changes or the list is opened again.

import { get, type Readable, type Writable } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../test/ipc-mock';
import type { ErrorInfo, HistoryCursor, HistoryPage_Serialize, HistorySummary_Serialize } from '../bindings';

type Json = any;

/** What the store offers. */
interface HistoryModule {
  historyText: Writable<string>;
  historyEntries: Readable<HistorySummary_Serialize[]>;
  historyError: Readable<ErrorInfo | null>;
  loadMoreHistory(): Promise<void>;
}
// Loaded by glob: a missing store fails each test's assertions instead of the whole file's import.
const mod = Object.values(import.meta.glob<HistoryModule>('./history.ts', { eager: true }))[0];

const WS = '01HXHISTW00000000000000W01';
const REQ = '01HXHISTR00000000000000R01';

const settle = (ms = 20) => new Promise((r) => setTimeout(r, ms));

function summary(n: number, patch: Partial<HistorySummary_Serialize> = {}): HistorySummary_Serialize {
  return {
    id: `01HXHISTH0000000000000H${String(n).padStart(3, '0')}`,
    workspace_id: WS,
    request_id: REQ,
    request_name: `Request ${n}`,
    environment_id: null,
    environment_name: null,
    started_unix_ms: 1_800_000_000_000 - n * 60_000,
    elapsed_us: 1_000,
    method: 'GET',
    url: `https://api.x/r/${n}`,
    outcome: 'completed',
    status: 200,
    reason: 'OK',
    error_code: null,
    body_len: 10,
    truncated: false,
    redacted: false,
    preview: `/r/${n}`,
    ...patch,
  };
}

const cursorOf = (s: HistorySummary_Serialize): HistoryCursor => ({ started_unix_ms: s.started_unix_ms, id: s.id });

/** Engine side: pages by cursor; `fail` makes `history_list` throw that error. */
interface World {
  all: HistorySummary_Serialize[];
  pageSize: number;
  revision: number;
  fail: ErrorInfo | null;
}

let world: World;

function page(query: Json): HistoryPage_Serialize {
  const text = typeof query.text === 'string' ? query.text : '';
  const matching = world.all.filter((e) => !text || e.request_name.toLowerCase().includes(text.toLowerCase()) || e.url.includes(text));
  const start = query.before ? matching.findIndex((e) => e.id === query.before.id) + 1 : 0;
  const entries = matching.slice(start, start + world.pageSize);
  const last = entries.at(-1);
  const next = last && start + world.pageSize < matching.length ? cursorOf(last) : null;
  return { entries, next, revision: world.revision };
}

function engine() {
  mockCommands({
    history_list: async (a: Json) => {
      if (world.fail) throw world.fail;
      return page(a.query);
    },
  });
}

const store = () => mod!;
const queries = (): Json[] => calls('history_list').map((c: Json) => c.query);
const count = () => calls('history_list').length;
const shown = (): HistorySummary_Serialize[] => get(store().historyEntries as Readable<HistorySummary_Serialize[]>);
const error = (): ErrorInfo | null => get(store().historyError as Readable<ErrorInfo | null>);

let stops: (() => void)[] = [];

/** Subscribes to the entries (the list is shown) and waits for the first answer. */
async function open() {
  stops.push(store().historyEntries.subscribe(() => {}));
  await settle(30);
}

function close() {
  for (const stop of stops.splice(0)) stop();
}

beforeEach(() => {
  expect(mod?.historyEntries, 'stores/history.ts exports historyEntries').toBeTruthy();
  world = { all: Array.from({ length: 5 }, (_, i) => summary(i + 1)), pageSize: 50, revision: 1, fail: null };
  engine();
});

afterEach(() => {
  close();
  mod?.historyText?.set('');
});

describe('history store', () => {
  it('ac15_h_opening_lists_the_first_page_without_cursor_or_request', async () => {
    await open();
    expect(count()).toBe(1);
    const q = queries()[0];
    expect(q.request_id ?? null).toBeNull();
    expect(q.before ?? null).toBeNull();
    expect(shown().map((e) => e.id)).toEqual(world.all.map((e) => e.id));
  });

  it('ac15_f_typing_within_100ms_sends_one_list_for_the_last_text_after_150ms', async () => {
    await open();
    const before = count();
    for (const v of ['t', 'to', 'tok']) {
      (store().historyText as Writable<string>).set(v);
      await settle(30);
    }
    await settle(70);
    expect(count(), 'nothing inside the debounce window').toBe(before);
    await settle(200);
    expect(count()).toBe(before + 1);
    // The contract's call for a text change: {text, request_id: null, before: null, limit: 50}.
    expect(queries().at(-1)).toMatchObject({ text: 'tok', limit: 50 });
    expect(queries().at(-1).request_id ?? null).toBeNull();
    expect(queries().at(-1).before ?? null).toBeNull();
    expect(queries().some((q) => q.text === 't' || q.text === 'to')).toBe(false);
  });

  it('ac15_f_search_result_replaces_the_entries', async () => {
    world.all = [summary(1, { request_name: 'Login' }), summary(2, { request_name: 'Refresh token' }), summary(3, { request_name: 'Me' })];
    await open();
    (store().historyText as Writable<string>).set('token');
    await settle(300);
    expect(shown().map((e) => e.request_name)).toEqual(['Refresh token']);
  });

  it('ac15_h_load_more_asks_with_before_equal_to_next_and_appends', async () => {
    world.pageSize = 2;
    await open();
    expect(shown().map((e) => e.id)).toEqual(world.all.slice(0, 2).map((e) => e.id));
    await store().loadMoreHistory();
    await settle();
    expect(queries().at(-1).before).toEqual(cursorOf(world.all[1]));
    expect(shown().map((e) => e.id)).toEqual(world.all.slice(0, 4).map((e) => e.id));
    await store().loadMoreHistory();
    await settle();
    expect(shown().map((e) => e.id)).toEqual(world.all.map((e) => e.id));
    const n = count();
    await store().loadMoreHistory();
    await settle();
    expect(count(), 'no further page after the last').toBe(n);
  });

  it('ac15_h_load_more_keeps_the_search_text', async () => {
    world.all = Array.from({ length: 4 }, (_, i) => summary(i + 1, { request_name: `token ${i}` }));
    world.pageSize = 2;
    await open();
    (store().historyText as Writable<string>).set('token');
    await settle(300);
    await store().loadMoreHistory();
    await settle();
    expect(queries().at(-1)).toMatchObject({ text: 'token' });
    expect(queries().at(-1).before).toEqual(cursorOf(world.all[1]));
  });

  it('ac15_h_changed_event_lists_again_from_the_first_page', async () => {
    world.pageSize = 2;
    await open();
    await store().loadMoreHistory();
    await settle();
    const n = count();
    world.all = [summary(9), ...world.all];
    world.revision = 2;
    await emitEvent('history://changed', { workspace_id: WS, revision: 2 });
    await settle(50);
    expect(count()).toBeGreaterThan(n);
    expect(queries().at(-1).before ?? null).toBeNull();
    expect(shown()[0].id).toBe(summary(9).id);
  });

  for (const code of ['history.unavailable', 'history.too_new']) {
    it(`ac15_m_${code.replace('.', '_')}_is_kept_and_not_asked_again_until_changed`, async () => {
      world.fail = { code, message: code, detail: { reason: 'locked', found: '9', known: '1' } };
      await open();
      expect(error()?.code).toBe(code);
      const n = count();
      await settle(400);
      expect(count(), 'no retry on its own').toBe(n);

      world.fail = null;
      await emitEvent('history://changed', { workspace_id: null, revision: 2 });
      await settle(50);
      expect(count()).toBeGreaterThan(n);
      expect(error()).toBeNull();
      expect(shown().map((e) => e.id)).toEqual(world.all.map((e) => e.id));
    });

    it(`ac15_m_${code.replace('.', '_')}_is_asked_again_when_the_list_opens_again`, async () => {
      world.fail = { code, message: code, detail: { reason: 'locked', found: '9', known: '1' } };
      await open();
      expect(error()?.code).toBe(code);
      close();
      const n = count();
      world.fail = null;
      await open();
      expect(count()).toBeGreaterThan(n);
      expect(error()).toBeNull();
    });
  }
});
