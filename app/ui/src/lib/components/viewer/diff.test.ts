// Comparing a response with the previous one or a saved example (AC-09.e–h, AC-11.e), driven
// through `ResponseViewer` with a mocked engine.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type {
  DiffKind,
  DiffRow_Serialize,
  ExampleSummary_Serialize,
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

function view(
  over: Partial<ResponseView_Serialize> = {},
): ResponseView_Serialize {
  const url = 'https://api.example.test/users';
  return {
    snapshot_id: CURRENT,
    previous_snapshot_id: PREVIOUS,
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

function last(cmd: CommandName): Json {
  return calls(cmd).at(-1);
}

/** The compare choice, shown by the compare action of the body's sub-bar. */
async function compareSelect(): Promise<HTMLSelectElement> {
  if (!one('resp-compare-with')) await fireEvent.click(await reveal('resp-compare'));
  return (await find('resp-compare-with')) as HTMLSelectElement;
}

async function compareWith(value: string) {
  const select = await compareSelect();
  await waitFor(() =>
    expect([...select.options].map((o) => o.value)).toContain(value),
  );
  await fireEvent.change(select, { target: { value } });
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
      rows: { total, at: (i) => row('equal', i + 1, i + 1, `line-${i}`) },
    });
    await compareWith('previous');
    await find('diff-view');
    await waitFor(() => expect(all('diff-row').length).toBeGreaterThan(0));
    expect(all('diff-row').length).toBeLessThanOrEqual(200);
    for (const c of calls('response_diff_page') as Json[])
      expect(c.count).toBeLessThanOrEqual(1000);
  });
});
