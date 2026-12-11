// Comparing a response with the previous one, a saved example or a stored history entry of the request
// (AC-09.e–h, AC-11.e, AC-18), and a stored history entry shown in the viewer (AC-16.d), driven through
// `ResponseViewer` with a mocked engine.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type {
  DiffKind,
  DiffRow_Serialize,
  ExampleSummary_Serialize,
  HistorySummary_Serialize,
  ResponseView_Serialize,
} from '../../bindings';
import { setLang } from '../../i18n';
import type { CommandName } from '../../ipc';
import { responses } from '../../stores/responses';
import { settings } from '../../stores/settings';
import { notify } from '../../stores/notify';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import ResponseViewer from './ResponseViewer.svelte';

vi.mock('@tauri-apps/plugin-dialog', () => ({ save: vi.fn() }));

const TAB = '01HXDIFFT00000000000000T1';
const REQ = '01HXDIFFR00000000000000R1';
const CURRENT = '01HXDIFFS00000000000000S2';
const PREVIOUS = '01HXDIFFS00000000000000S1';
const EXAMPLE = '01HXDIFFE00000000000000E1';
const BODY = 'a\nB\nc\n';
const H1 = '01HXDIFFH00000000000000H1';
const H2 = '01HXDIFFH00000000000000H2';
const H3 = '01HXDIFFH00000000000000H3';
const NOW = Date.UTC(2026, 11, 11, 16, 4);

type Json = any;
type Handlers = Partial<Record<CommandName, (args: Json) => unknown>>;

function row(
  kind: DiffKind,
  old_line: number | null,
  new_line: number | null,
  text: string,
): DiffRow_Serialize {
  return { kind, old_line, new_line, text, newline: true };
}

/** AC-08.c: `a b c` against `a B c`. */
const ROWS = [
  row('equal', 1, 1, 'a'),
  row('delete', 2, null, 'b'),
  row('insert', null, 2, 'B'),
  row('equal', 3, 3, 'c'),
];

function base64(text: string): string {
  return btoa(String.fromCharCode(...new TextEncoder().encode(text)));
}

function example(id: string, name: string): ExampleSummary_Serialize {
  return {
    id,
    request_id: REQ,
    name,
    status: 200,
    body: { len: 6, mime: 'text/plain', is_text: true, wire_len: null },
  };
}

function entry(id: string, ago: number, status: number): HistorySummary_Serialize {
  return {
    id,
    workspace_id: '01HXDIFFW00000000000000W1',
    request_id: REQ,
    request_name: 'Users',
    environment_id: null,
    environment_name: null,
    started_unix_ms: NOW - ago * 60_000,
    elapsed_us: 2000,
    method: 'GET',
    url: 'https://api.example.test/users',
    outcome: 'completed',
    status,
    reason: null,
    error_code: null,
    body_len: BODY.length,
    truncated: false,
    redacted: false,
    preview: '',
  };
}

/** Three stored sends of the request, newest first as `history_list` returns them. */
const HISTORY = [entry(H1, 1, 201), entry(H2, 2, 404), entry(H3, 3, 500)];

function view(
  over: Partial<ResponseView_Serialize> = {},
): ResponseView_Serialize {
  const url = 'https://api.example.test/users';
  return {
    snapshot_id: CURRENT,
    previous_snapshot_id: PREVIOUS,
    history_id: null,
    source: { type: 'live' },
    status: 200,
    reason: 'OK',
    version: 'HTTP/1.1',
    url,
    headers: [['content-type', 'text/plain']],
    cookies: [],
    size: { headers: 40, wire: BODY.length, body: BODY.length },
    timing: {
      dns: 0,
      connect: 0,
      tls: 0,
      ttfb: 1000,
      download: 1000,
      total: 2000,
    },
    redirects: [],
    tls: null,
    sent: {
      method: 'GET',
      url,
      version: 'HTTP/1.1',
      headers: [],
      body_size: 0,
    },
    encoding: null,
    body: {
      len: BODY.length,
      mime: 'text/plain',
      is_text: true,
      wire_len: null,
    },
    warnings: [],
    ...over,
  };
}

interface Open {
  /** Row `i` of the diff document. */
  rows?: { total: number; at: (i: number) => DiffRow_Serialize };
  examples?: ExampleSummary_Serialize[];
  extra?: Handlers;
  over?: Partial<ResponseView_Serialize>;
  lang?: string;
  /** Stored sends of the request, newest first; none by default. */
  history?: HistorySummary_Serialize[];
  perRequest?: number;
}

function rowsOf(list: DiffRow_Serialize[]) {
  return { total: list.length, at: (i: number) => list[i] };
}

function backend(o: Open) {
  const lines = BODY.split('\n');
  const rows = o.rows ?? rowsOf(ROWS);
  mockCommands({
    // D38: settings_get returns a SettingsSnapshot (settings + revision).
    settings_get: () => ({ revision: 0, settings: {
      language: o.lang ?? 'en',
      theme: 'System',
      editor_font: null,
      editor_font_size: 13,
      ui_zoom_pct: 100,
      layout: {},
      defaults: {},
      ca_cert_path: null,
      display_limit_bytes: 2 * 1024 * 1024,
      allow_outside_workspace: false,
      recent_workspaces: [],
      history: {
        max_days: 30,
        max_entries: 5000,
        max_body_bytes: 1_048_576,
        per_request: o.perRequest ?? 10,
      },
    } }),
    request_send: () => null,
    response_close: () => null,
    response_text: ({ start, count }: Json) => ({
      start,
      lines: lines.slice(start, start + count),
      total_lines: lines.length,
    }),
    response_bytes: ({ offset, len }: Json) =>
      base64(BODY.slice(offset, offset + len)),
    response_search: () => [],
    example_list: () => o.examples ?? [],
    history_list: ({ query }: Json) => ({
      // Like the engine: newest first, at most `limit`.
      entries: (o.history ?? []).filter((e) => e.request_id === query.request_id).slice(0, query.limit),
      next: null,
      revision: 1,
    }),
    response_filter: ({ job }: Json) => ({ id: job, total_lines: 0, bytes: 0 }),
    response_filter_text: ({ start }: Json) => ({
      start,
      lines: [],
      total_lines: 0,
    }),
    response_diff: ({ job }: Json) => ({
      id: job,
      total_lines: rows.total,
      bytes: rows.total,
      changed_headers: 1,
    }),
    response_diff_page: ({ start, count }: Json) => {
      const out: DiffRow_Serialize[] = [];
      for (let i = start; i < Math.min(rows.total, start + count); i++)
        out.push(rows.at(i));
      return { start, rows: out, total_rows: rows.total };
    },
    response_document_close: () => null,
    response_transform_cancel: () => true,
    ...o.extra,
  });
}

async function open(o: Open = {}) {
  backend(o);
  await settings.load(null);
  if (o.lang) setLang(o.lang);
  const r = render(ResponseViewer, {
    tabId: TAB,
    requestId: REQ,
    onsaveexample: () => {},
  });
  await responses.send(TAB, REQ);
  await emitEvent(`response://${TAB}`, { Completed: view(o.over) });
  await waitFor(() => expect(one('status-badge')).not.toBeNull());
  return r;
}

function one(id: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

function all(id: string): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
}

async function find(id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id);
    expect(el).not.toBeNull();
    return el!;
  });
}

const CLICKABLE =
  'button, [role="button"], [role="tab"], summary, [aria-controls], [aria-expanded="false"]';

/** Clicks untried controls without a testid until `id` is shown; how tools are revealed is not fixed. */
async function reveal(id: string): Promise<HTMLElement> {
  const tried = new Set<Element>();
  for (let i = 0; i < 100 && !one(id); i++) {
    const next = [...document.querySelectorAll<HTMLElement>(CLICKABLE)].find(
      (el) =>
        !tried.has(el) &&
        !el.dataset.testid &&
        !el.closest('[data-testid="virtual-row"]'),
    );
    if (!next) break;
    tried.add(next);
    await fireEvent.click(next);
  }
  return find(id);
}

async function settle(ms = 20) {
  await new Promise((r) => setTimeout(r, ms));
}

/** Short local time of `ms` in English, as `Intl` writes it. */
function clock(ms: number): string {
  return new Intl.DateTimeFormat('en', { timeStyle: 'short' }).format(new Date(ms));
}

function last(cmd: CommandName): Json {
  return calls(cmd).at(-1);
}

/** The compare choice, shown by the compare action of the body's sub-bar. */
async function compareSelect(): Promise<HTMLSelectElement> {
  if (!one('resp-compare-with')) await fireEvent.click(await reveal('resp-compare'));
  return (await find('resp-compare-with')) as HTMLSelectElement;
}

/** Picks `value` unless turning the comparison on already chose it as the default baseline. */
async function compareWith(value: string) {
  const select = await compareSelect();
  await waitFor(() =>
    expect([...select.options].map((o) => o.value)).toContain(value),
  );
  await settle();
  if (select.value !== value)
    await fireEvent.change(select, { target: { value } });
}

/** Values of the `history:<id>` choices. */
function historyChoices(select: HTMLSelectElement): string[] {
  return [...select.options]
    .map((o) => o.value)
    .filter((v) => v.startsWith('history:'));
}

/** `responses.openHistory`, added with the History view. */
function openHistory(id: string): Promise<string | null> {
  return (
    responses as unknown as { openHistory(id: string): Promise<string | null> }
  ).openHistory(id);
}

/** Opens stored entry `id` (shown as `shown`) in a viewer of its own, as the History view does. */
async function openStored(id: string, shown: ResponseView_Serialize | null, o: Open = {}) {
  backend({ ...o, extra: { history_view: () => shown, ...o.extra } });
  await settings.load(null);
  const viewId = await openHistory(id);
  if (viewId !== null)
    render(ResponseViewer, { tabId: viewId, requestId: REQ, onsaveexample: () => {} });
  return viewId;
}

function stored(id: string, truncated: boolean): ResponseView_Serialize {
  return view({
    previous_snapshot_id: null,
    source: { type: 'history', history_id: id, truncated },
  });
}

async function shownRows(n: number): Promise<HTMLElement[]> {
  return waitFor(() => {
    const rows = all('diff-row');
    if (rows.length !== n) throw new Error(`${rows.length} rows`);
    return rows;
  });
}

/** Text of an option's reason: its title, or its label when no title is set. */
function reasonOf(o: HTMLOptionElement): string {
  return (o.title || o.textContent || '').trim();
}

function deferred<T>() {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

beforeEach(() => {
  responses.reset();
  notify.clear();
});

afterEach(() => {
  cleanup();
  responses.reset();
  notify.clear();
  setLang('en');
});

describe('AC-09 compare', () => {
  it('ac09_e comparing with previous diffs current against previous and shows typed, numbered rows with +/- marks', async () => {
    await open();
    await compareWith('previous');
    await waitFor(() => expect(calls('response_diff')).toHaveLength(1));
    const call = last('response_diff');
    expect(call.current).toEqual({ type: 'snapshot', id: CURRENT });
    expect(call.baseline).toEqual({ type: 'snapshot', id: PREVIOUS });
    expect(typeof call.job).toBe('string');

    await find('diff-view');
    const rows = await shownRows(4);
    expect(last('response_diff_page').document).toBe(call.job);
    expect(rows.map((r) => r.dataset.kind)).toEqual([
      'equal',
      'delete',
      'insert',
      'equal',
    ]);
    expect(rows[0].dataset.oldLine).toBe('1');
    expect(rows[0].dataset.newLine).toBe('1');
    expect(rows[1].dataset.oldLine).toBe('2');
    expect(rows[1].dataset.newLine ?? '').toBe('');
    expect(rows[2].dataset.oldLine ?? '').toBe('');
    expect(rows[2].dataset.newLine).toBe('2');
    expect(rows[3].dataset.oldLine).toBe('3');
    expect(rows[3].dataset.newLine).toBe('3');
    // The marks are text, not only colour; line numbers are shown too.
    expect(rows[1].textContent).toContain('-');
    expect(rows[1].textContent).toContain('2');
    expect(rows[1].textContent).toContain('b');
    expect(rows[2].textContent).toContain('+');
    expect(rows[2].textContent).toContain('2');
    expect(rows[2].textContent).toContain('B');
    expect(rows[0].textContent).not.toMatch(/[+-]/);
  });

  it('ac09_f without a previous response that choice is disabled with a translated reason', async () => {
    await open({ over: { previous_snapshot_id: null } });
    const select = await compareSelect();
    const previous = [...select.options].find((o) => o.value === 'previous')!;
    expect(previous).toBeDefined();
    expect(previous.disabled).toBe(true);
    const en = reasonOf(previous);
    expect(en).not.toBe('');
    cleanup();

    await open({ over: { previous_snapshot_id: null }, lang: 'vi' });
    const vi = [
      ...(await compareSelect()).options,
    ].find((o) => o.value === 'previous')!;
    expect(vi.disabled).toBe(true);
    expect(reasonOf(vi)).not.toBe('');
    expect(reasonOf(vi)).not.toBe(en);
  });

  it('ac09_f with a previous response that choice is enabled', async () => {
    await open();
    const select = await compareSelect();
    expect(
      [...select.options].find((o) => o.value === 'previous')?.disabled,
    ).toBe(false);
  });

  it('ac09_f examples of the request are offered from example_list and diffed as an example source', async () => {
    await open({
      examples: [example(EXAMPLE, 'Success')],
      over: { previous_snapshot_id: null },
    });
    await compareSelect();
    await waitFor(() =>
      expect(calls('example_list').map((c: Json) => c.requestId)).toContain(
        REQ,
      ),
    );
    const select = one('resp-compare-with') as HTMLSelectElement;
    await waitFor(() =>
      expect([...select.options].map((o) => o.value)).toContain(
        `example:${EXAMPLE}`,
      ),
    );
    const option = [...select.options].find(
      (o) => o.value === `example:${EXAMPLE}`,
    )!;
    expect(option.disabled).toBe(false);
    expect(option.textContent).toContain('Success');

    await compareWith(`example:${EXAMPLE}`);
    await waitFor(() => expect(calls('response_diff')).toHaveLength(1));
    expect(last('response_diff').current).toEqual({
      type: 'snapshot',
      id: CURRENT,
    });
    expect(last('response_diff').baseline).toEqual({
      type: 'example',
      id: EXAMPLE,
    });
  });

  it('ac09_g the summary counts added and removed lines', async () => {
    const rows = [
      row('equal', 1, 1, 'a'),
      row('delete', 2, null, 'b'),
      row('insert', null, 2, 'x'),
      row('insert', null, 3, 'y'),
      row('insert', null, 4, 'z'),
      row('equal', 3, 5, 'c'),
    ];
    await open({ rows: rowsOf(rows) });
    await compareWith('previous');
    const summary = await find('diff-summary');
    await waitFor(() => expect(summary.textContent).toMatch(/3/));
    expect(summary.textContent).toMatch(/1/);
    expect(one('diff-empty')).toBeNull();
  });

  it('ac09_g identical bodies show the empty state', async () => {
    await open({
      rows: rowsOf([row('equal', 1, 1, 'a'), row('equal', 2, 2, 'b')]),
    });
    await compareWith('previous');
    await find('diff-empty');
  });

  it('ac09_h a running comparison can be cancelled with its job id; a null result is not an error', async () => {
    const d = deferred<null>();
    await open({ extra: { response_diff: () => d.promise } });
    await compareWith('previous');
    const cancel = await find('resp-transform-cancel');
    const job = last('response_diff').job;
    await fireEvent.click(cancel);
    await waitFor(() =>
      expect(last('response_transform_cancel')?.job).toBe(job),
    );
    d.resolve(null);
    await settle(50);
    expect(get(notify.errors)).toHaveLength(0);
    expect(one('response-body')).not.toBeNull();
  });
});

describe('AC-11 large diff', () => {
  it('ac11_e a 200,000-row diff keeps at most 200 rows in the DOM', async () => {
    const total = 200_000;
    await open({
      rows: { total, at: (i) => (i === 0 ? row('insert', null, 1, 'x') : row('equal', i, i + 1, `line-${i}`)) },
    });
    await compareWith('previous');
    await find('diff-view');
    await waitFor(() => expect(all('diff-row').length).toBeGreaterThan(0));
    expect(all('diff-row').length).toBeLessThanOrEqual(200);
    for (const c of calls('response_diff_page') as Json[])
      expect(c.count).toBeLessThanOrEqual(1000);
  });
});

describe('AC-18 history baselines', () => {
  it('ac18_a the stored sends of the request are offered as history choices, at most per_request', async () => {
    await open({ history: HISTORY, perRequest: 5 });
    const select = await compareSelect();
    await waitFor(() =>
      expect(historyChoices(select)).toEqual(HISTORY.map((e) => `history:${e.id}`)),
    );
    const query = (calls('history_list') as Json[]).at(-1).query;
    expect(query.request_id).toBe(REQ);
    expect(query.limit).toBe(5);
    const label = (value: string) =>
      [...select.options].find((o) => o.value === value)?.textContent ?? '';
    expect(label(`history:${H1}`)).toContain('201');
    expect(label(`history:${H2}`)).toContain('404');
    expect(label(`history:${H3}`)).toContain('500');
    // "time · status": the send time in the UI language's short time form.
    for (const e of HISTORY) expect(label(`history:${e.id}`)).toContain(clock(e.started_unix_ms));
    expect(label(`history:${H1}`)).toContain('·');
  });

  it('ac18_a a stored entry being shown is not offered against itself', async () => {
    await openStored(H1, stored(H1, false), { history: HISTORY });
    await find('history-view-badge');
    const select = await compareSelect();
    await waitFor(() =>
      expect(historyChoices(select)).toEqual([`history:${H2}`, `history:${H3}`]),
    );
  });

  it('ac18_a a live response is not offered against the stored send it was recorded as', async () => {
    await open({ history: HISTORY, over: { history_id: H1 } });
    const select = await compareSelect();
    await waitFor(() =>
      expect(historyChoices(select)).toEqual([`history:${H2}`, `history:${H3}`]),
    );
  });

  it('ac18_c on the first send of a tab compare picks the newest other stored send, never itself', async () => {
    await open({ history: HISTORY, over: { previous_snapshot_id: null, history_id: H1 } });
    const select = await compareSelect();
    await waitFor(() => expect(calls('response_diff')).toHaveLength(1));
    expect(last('response_diff').baseline).toEqual({ type: 'history', id: H2 });
    expect(select.value).toBe(`history:${H2}`);
  });

  it('ac18_b picking a history choice diffs against that stored entry', async () => {
    await open({ history: HISTORY });
    await compareWith(`history:${H2}`);
    await waitFor(() =>
      expect(last('response_diff')?.baseline).toEqual({ type: 'history', id: H2 }),
    );
    expect(last('response_diff').current).toEqual({ type: 'snapshot', id: CURRENT });
    await shownRows(4);
  });

  it('turning compare on picks the previous response when there is one', async () => {
    await open({ history: HISTORY });
    const select = await compareSelect();
    expect(one('resp-compare')?.getAttribute('aria-pressed')).toBe('true');
    await waitFor(() => expect(calls('response_diff')).toHaveLength(1));
    expect(last('response_diff').baseline).toEqual({ type: 'snapshot', id: PREVIOUS });
    expect(select.value).toBe('previous');
  });

  it('turning compare on without a previous response picks the newest stored send', async () => {
    await open({ history: HISTORY, over: { previous_snapshot_id: null } });
    const select = await compareSelect();
    await waitFor(() => expect(calls('response_diff')).toHaveLength(1));
    expect(last('response_diff').baseline).toEqual({ type: 'history', id: H1 });
    expect(select.value).toBe(`history:${H1}`);
  });

  it('ac18_d a request never sent offers only None and turning compare on diffs nothing', async () => {
    await open({ over: { previous_snapshot_id: null } });
    const select = await compareSelect();
    await waitFor(() => expect(calls('history_list')).not.toHaveLength(0));
    await settle(50);
    expect([...select.options].filter((o) => !o.disabled).map((o) => o.value)).toEqual(['']);
    expect(select.value).toBe('');
    expect(calls('response_diff')).toHaveLength(0);
    expect(get(notify.errors)).toHaveLength(0);
  });

  it('ac18_a with more stored sends than per_request at most per_request history choices are offered', async () => {
    const many = [...HISTORY, entry('01HXDIFFH00000000000000H4', 4, 200), entry('01HXDIFFH00000000000000H5', 5, 200)];
    await open({ history: many, perRequest: 3 });
    const select = await compareSelect();
    await waitFor(() => expect(historyChoices(select).length).toBeGreaterThan(0));
    await settle(50);
    expect(historyChoices(select).length).toBeLessThanOrEqual(3);
    expect(historyChoices(select)).toEqual(HISTORY.map((e) => `history:${e.id}`));
  });

  it('ac18_a a shown stored send with more sends than per_request leaves at most per_request minus itself', async () => {
    const many = [...HISTORY, entry('01HXDIFFH00000000000000H4', 4, 200), entry('01HXDIFFH00000000000000H5', 5, 200)];
    await openStored(H1, stored(H1, false), { history: many, perRequest: 3 });
    await find('history-view-badge');
    const select = await compareSelect();
    await waitFor(() => expect(historyChoices(select).length).toBeGreaterThan(0));
    await settle(50);
    expect(historyChoices(select).length).toBeLessThanOrEqual(2);
    expect(historyChoices(select)).toEqual([`history:${H2}`, `history:${H3}`]);
  });
});

describe('AC-16 stored response in the viewer', () => {
  it('ac16_d openHistory installs the entry in a new viewer marked as history, with the truncated note', async () => {
    const viewId = await openStored(H1, stored(H1, true));
    expect(viewId).not.toBeNull();
    expect(calls('history_view')).toHaveLength(1);
    expect(last('history_view')).toMatchObject({ viewId, id: H1 });
    expect(get(responses)[viewId!]?.state).toBe('completed');
    await find('history-view-badge');
    await find('history-truncated');
    expect(one('example-view-badge')).toBeNull();
  });

  it('ac16_d an entry stored whole has the badge but no truncated note', async () => {
    await openStored(H2, stored(H2, false));
    await find('history-view-badge');
    expect(one('history-truncated')).toBeNull();
  });

  it('ac16_d a live response has no history badge', async () => {
    await open();
    expect(one('history-view-badge')).toBeNull();
    expect(one('history-truncated')).toBeNull();
  });

  it('ac16_d a failed entry has no response: openHistory gives null and no view is kept', async () => {
    const viewId = await openStored(H3, null);
    expect(viewId).toBeNull();
    expect(calls('history_view')).toHaveLength(1);
    expect(Object.keys(get(responses))).toHaveLength(0);
  });

  it('ac16_d closing the viewer frees it in the engine', async () => {
    const viewId = await openStored(H1, stored(H1, false));
    await responses.close(viewId!);
    expect(last('response_close')).toMatchObject({ tabId: viewId });
    expect(get(responses)[viewId!]).toBeUndefined();
  });
});
