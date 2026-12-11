// Comparing two stored responses of one request in the History view: the A/B choices, the part and
// layout switches, the counts footer and the single-entry state, driven with a mocked engine.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import type { Component } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { DiffKind, DiffRow_Serialize, HistorySummary_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import { calls, mockCommands } from '../../../test/ipc-mock';

type Json = any;

const modules = import.meta.glob('./*.svelte') as Record<string, () => Promise<{ default: Component<Json> }>>;

async function component(): Promise<Component<Json>> {
  const load = modules['./HistoryCompare.svelte'];
  expect(load, 'components/history/HistoryCompare.svelte').toBeDefined();
  return (await load()).default;
}

const WS = '01HXHCMPW00000000000000W1';
const REQ = '01HXHCMPR00000000000000R1';
const H1 = '01HXHCMPH00000000000000H1';
const H2 = '01HXHCMPH00000000000000H2';
const H3 = '01HXHCMPH00000000000000H3';
const OTHER_REQ = '01HXHCMPR00000000000000R2';
const OTHER = '01HXHCMPH00000000000000X1';
const HOUR = 3_600_000;
const NOW = Date.UTC(2026, 11, 11, 16, 4);

function entry(id: string, ago: number, status: number): HistorySummary_Serialize {
  return {
    id,
    workspace_id: WS,
    request_id: REQ,
    request_name: 'Login',
    environment_id: null,
    environment_name: 'Development',
    started_unix_ms: NOW - ago * HOUR,
    elapsed_us: 182_000,
    method: 'POST',
    url: 'https://api.example.test/auth/login',
    outcome: 'completed',
    status,
    reason: status === 401 ? 'Unauthorized' : 'OK',
    error_code: null,
    body_len: 64,
    truncated: false,
    redacted: true,
    preview: '"access_token": "***"',
  };
}

/** Newest first, as `history_list` returns them. */
const ENTRIES = [entry(H1, 0, 200), entry(H2, 1, 401), entry(H3, 23, 200)];

function row(kind: DiffKind, old_line: number | null, new_line: number | null, text: string): DiffRow_Serialize {
  return { kind, old_line, new_line, text, newline: true };
}

/** Two lines changed: "+2 −2". */
const ROWS = [
  row('equal', 1, 1, '{'),
  row('delete', 2, null, 'old-one'),
  row('delete', 3, null, 'old-two'),
  row('insert', null, 2, 'new-one'),
  row('insert', null, 3, 'new-two'),
  row('equal', 4, 4, '}'),
];

function backend(entries: HistorySummary_Serialize[] = ENTRIES) {
  mockCommands({
    history_list: ({ query }: Json) => ({
      // Like the engine: newest first, at most `limit`.
      entries: entries.filter((e) => e.request_id === query.request_id).slice(0, query.limit),
      next: null,
      revision: 1,
    }),
    // Like the engine: every diff, Body included, counts the changed header names.
    response_diff: ({ job }: Json) => ({
      id: job,
      total_lines: ROWS.length,
      bytes: 64,
      changed_headers: 3,
    }),
    response_diff_page: ({ start, count }: Json) => ({
      start,
      rows: ROWS.slice(start, start + count),
      total_rows: ROWS.length,
    }),
    response_document_close: () => null,
    response_transform_cancel: () => true,
  });
}

async function mount(selected: HistorySummary_Serialize = ENTRIES[0], entries = ENTRIES, perRequest = 10) {
  backend(entries);
  const HistoryCompare = await component();
  return render(HistoryCompare, { entry: selected, perRequest });
}

function one(id: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

async function find(id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id);
    expect(el).not.toBeNull();
    return el!;
  });
}

/** Short local time of `ms` in English, as `Intl` writes it. */
function clock(ms: number): string {
  return new Intl.DateTimeFormat('en', { timeStyle: 'short' }).format(new Date(ms));
}

async function select(id: string): Promise<HTMLSelectElement> {
  const el = await find(id);
  expect(el.tagName).toBe('SELECT');
  return el as HTMLSelectElement;
}

/** The `i`-th option of a switch group (Body / Headers, Unified / Side by Side). */
function option(group: string, i: number): HTMLButtonElement {
  const buttons = [...one(group)!.querySelectorAll<HTMLButtonElement>('button')];
  expect(buttons.length).toBeGreaterThanOrEqual(2);
  return buttons[i];
}

async function settle(ms = 30) {
  await new Promise((r) => setTimeout(r, ms));
}

function diffs(): Json[] {
  return calls('response_diff') as Json[];
}

function partOf(call: Json): string {
  return call.part ?? 'body';
}

/** Rows inside `root` once all six are shown. */
async function rowsIn(root: () => HTMLElement | null, n = ROWS.length): Promise<HTMLElement[]> {
  return waitFor(() => {
    const el = root();
    expect(el).not.toBeNull();
    const rows = [...el!.querySelectorAll<HTMLElement>('[data-testid="diff-row"]')];
    if (rows.length !== n) throw new Error(`${rows.length} rows`);
    return rows;
  });
}

beforeEach(() => setLang('en'));

afterEach(() => {
  cleanup();
  setLang('en');
});

describe('AC-17 history compare', () => {
  it('ac17_a A is the selected entry and B the next older entry of the same request', async () => {
    await mount();
    await find('history-compare');
    const a = await select('compare-a');
    const b = await select('compare-b');
    await waitFor(() => expect(a.value).toBe(H1));
    await waitFor(() => expect(b.value).toBe(H2));
  });

  it('ac17_a A and B each lead with their own tag', async () => {
    await mount();
    const tagOf = async (id: string) => {
      const pop = (await select(id)).closest('.pop');
      expect(pop, id).not.toBeNull();
      const tag = pop!.querySelector<HTMLElement>('.tag');
      expect(tag, `${id} tag`).not.toBeNull();
      expect(tag!.textContent?.trim()).not.toBe('');
      return tag!;
    };
    const a = await tagOf('compare-a');
    const b = await tagOf('compare-b');
    expect(a.textContent?.trim()).not.toBe(b.textContent?.trim());
    expect(`${a.className}|${a.getAttribute('style') ?? ''}`).not.toBe(`${b.className}|${b.getAttribute('style') ?? ''}`);
  });

  it('ac17_a selecting an older entry makes the one after it the default B', async () => {
    await mount(ENTRIES[1]);
    const a = await select('compare-a');
    const b = await select('compare-b');
    await waitFor(() => expect(a.value).toBe(H2));
    await waitFor(() => expect(b.value).toBe(H3));
  });

  it('ac17_a choosing a middle entry as A makes B the next older one', async () => {
    await mount();
    const a = await select('compare-a');
    const b = await select('compare-b');
    await waitFor(() => expect(b.value).toBe(H2));
    await fireEvent.change(a, { target: { value: H2 } });
    await waitFor(() => expect(b.value).toBe(H3));
    await waitFor(() => expect(diffs().at(-1)?.baseline).toEqual({ type: 'history', id: H3 }));
  });

  it('ac17_b B offers the other entries of the request, newest first, labelled with their status, at most per_request', async () => {
    // A send of another request sits among them; history_list answers per request_id.
    const all = [ENTRIES[0], { ...entry(OTHER, 0.5, 500), request_id: OTHER_REQ }, ...ENTRIES.slice(1)];
    await mount(ENTRIES[0], all, 7);
    await waitFor(() => expect(calls('history_list')).not.toHaveLength(0));
    const query = (calls('history_list') as Json[]).at(-1).query;
    expect(query.request_id).toBe(REQ);
    expect(query.limit).toBe(7);
    const returned = all.filter((e) => e.request_id === query.request_id).map((e) => e.id);

    const b = await select('compare-b');
    await waitFor(() => expect([...b.options].map((o) => o.value)).toEqual(returned.filter((id) => id !== H1)));
    expect([...b.options].map((o) => o.value)).toEqual([H2, H3]);
    expect(b.options[0].textContent).toContain('401');
    expect(b.options[1].textContent).toContain('200');
    // "time · status": the send time in the UI language's short time form.
    expect(b.options[0].textContent).toContain(clock(ENTRIES[1].started_unix_ms));
    expect(b.options[1].textContent).toContain(clock(ENTRIES[2].started_unix_ms));
    expect(b.options[0].textContent).toContain('·');
  });

  it('ac17_c the part switch picks Body or Headers and the headers count is changed_headers', async () => {
    await mount();
    await find('compare-part');
    await waitFor(() => expect(diffs()).toHaveLength(1));
    expect(partOf(diffs()[0])).toBe('body');
    expect(option('compare-part', 0).getAttribute('aria-pressed')).toBe('true');
    const shown = await find('compare-headers-count');
    await waitFor(() => expect(shown.textContent, 'counted while Body is selected').toContain('3'));

    await fireEvent.click(option('compare-part', 1));
    await waitFor(() => expect(diffs()).toHaveLength(2));
    expect(partOf(diffs()[1])).toBe('headers');
    const count = await find('compare-headers-count');
    await waitFor(() => expect(count.textContent).toContain('3'));
  });

  it('ac17_d unified rows mark deletions with a minus and insertions with a plus', async () => {
    await mount();
    await find('compare-layout');
    expect(option('compare-layout', 0).getAttribute('aria-pressed')).toBe('true');
    const rows = await rowsIn(() => one('compare-rows'));
    expect(rows.map((r) => r.dataset.kind)).toEqual(['equal', 'delete', 'delete', 'insert', 'insert', 'equal']);
    for (const r of rows.filter((r) => r.dataset.kind === 'delete')) expect(r.textContent).toMatch(/[−-]/);
    for (const r of rows.filter((r) => r.dataset.kind === 'insert')) expect(r.textContent).toContain('+');
    expect(rows[0].textContent).not.toMatch(/[+−-]/);
  });

  it('ac17_e side by side shows old and new in two horizontally scrolling columns, paired by row', async () => {
    await mount();
    await find('compare-layout');
    await waitFor(() => expect(diffs()).toHaveLength(1));
    await fireEvent.click(option('compare-layout', 1));
    expect(option('compare-layout', 1).getAttribute('aria-pressed')).toBe('true');

    const columns = await waitFor(() => {
      const cols = [...one('compare-rows')!.querySelectorAll<HTMLElement>('[data-hscroll]')];
      expect(cols).toHaveLength(2);
      return cols;
    });
    const [left, right] = columns;
    await waitFor(() => expect(left.textContent).toContain('old-one'));
    expect(left.textContent).toContain('old-two');
    expect(left.textContent).not.toContain('new-one');
    expect(right.textContent).toContain('new-one');
    expect(right.textContent).toContain('new-two');
    expect(right.textContent).not.toContain('old-one');

    const leftRows = [...left.querySelectorAll<HTMLElement>('[data-testid="diff-row"]')];
    const rightRows = [...right.querySelectorAll<HTMLElement>('[data-testid="diff-row"]')];
    const at = (rows: HTMLElement[], text: string) => rows.findIndex((r) => r.textContent?.includes(text));
    expect(at(leftRows, 'old-one')).toBeGreaterThanOrEqual(0);
    expect(at(leftRows, 'old-one')).toBe(at(rightRows, 'new-one'));
    expect(at(leftRows, 'old-two')).toBe(at(rightRows, 'new-two'));
    // Switching the layout redraws the same rows; the engine is not asked again.
    expect(diffs()).toHaveLength(1);

    // Back to Unified: the marked rows come back from the same diff.
    await fireEvent.click(option('compare-layout', 0));
    expect(option('compare-layout', 0).getAttribute('aria-pressed')).toBe('true');
    const unified = await rowsIn(() => one('compare-rows'));
    for (const r of unified.filter((r) => r.dataset.kind === 'delete')) expect(r.textContent).toMatch(/[−-]/);
    for (const r of unified.filter((r) => r.dataset.kind === 'insert')) expect(r.textContent).toContain('+');
    expect(one('compare-rows')!.querySelectorAll('[data-hscroll]')).toHaveLength(0);
    expect(diffs()).toHaveLength(1);
  });

  it('ac17_f the footer counts added and removed lines and suggests full-text search', async () => {
    await mount();
    const summary = await find('compare-summary');
    await waitFor(() => expect(summary.textContent).toMatch(/\+\s*2/));
    expect(summary.textContent).toMatch(/[−-]\s*2/);
    const rest = (summary.textContent ?? '').replace(/\+\s*2|[−-]\s*2/g, '');
    expect(rest).toMatch(/\p{L}{3,}/u);
  });

  it('ac17_g changing A, B or the part runs exactly one history diff each', async () => {
    await mount();
    await waitFor(() => expect(diffs()).toHaveLength(1));
    let call = diffs()[0];
    expect(call.current).toEqual({ type: 'history', id: H1 });
    expect(call.baseline).toEqual({ type: 'history', id: H2 });
    expect(partOf(call)).toBe('body');

    await fireEvent.change(await select('compare-b'), { target: { value: H3 } });
    await settle();
    expect(diffs()).toHaveLength(2);
    call = diffs()[1];
    expect(call.current).toEqual({ type: 'history', id: H1 });
    expect(call.baseline).toEqual({ type: 'history', id: H3 });
    expect(partOf(call)).toBe('body');

    await fireEvent.change(await select('compare-a'), { target: { value: H2 } });
    await settle();
    expect(diffs()).toHaveLength(3);
    call = diffs()[2];
    expect(call.current).toEqual({ type: 'history', id: H2 });
    expect(call.baseline).toEqual({ type: 'history', id: H3 });
    expect(partOf(call)).toBe('body');

    await fireEvent.click(option('compare-part', 1));
    await settle();
    expect(diffs()).toHaveLength(4);
    call = diffs()[3];
    expect(call.current).toEqual({ type: 'history', id: H2 });
    expect(call.baseline).toEqual({ type: 'history', id: H3 });
    expect(partOf(call)).toBe('headers');
  });

  it('ac17_b with more stored sends than per_request, B offers at most per_request minus A', async () => {
    const many = [
      ...ENTRIES,
      entry('01HXHCMPH00000000000000H4', 30, 200),
      entry('01HXHCMPH00000000000000H5', 40, 200),
    ];
    await mount(many[0], many, 3);
    const b = await select('compare-b');
    await waitFor(() => expect(b.options.length).toBeGreaterThan(0));
    await settle();
    expect(b.options.length).toBeLessThanOrEqual(2);
    expect([...b.options].map((o) => o.value)).toEqual([H2, H3]);
  });

  it('ac17_h a request with a single entry shows the empty state and never diffs', async () => {
    await mount(ENTRIES[0], [ENTRIES[0]]);
    await find('compare-empty');
    await waitFor(() => expect(calls('history_list')).not.toHaveLength(0));
    await settle();
    expect(diffs()).toHaveLength(0);
  });
});
