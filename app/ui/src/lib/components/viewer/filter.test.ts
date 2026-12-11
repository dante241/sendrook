// Response filter bar (AC-09.a–d, AC-09.h, AC-11.e) and the example-related parts of the viewer
// (AC-14.a save button, AC-14.e example view), driven through `ResponseViewer` with a mocked engine.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ResponseView_Serialize, TransformView } from '../../bindings';
import { setLang, tCode } from '../../i18n';
import type { CommandName } from '../../ipc';
import { responses } from '../../stores/responses';
import { settings } from '../../stores/settings';
import { notify } from '../../stores/notify';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import ResponseViewer from './ResponseViewer.svelte';

vi.mock('@tauri-apps/plugin-dialog', () => ({ save: vi.fn() }));

const TAB = '01HXFILTT00000000000000T1';
const REQ = '01HXFILTR00000000000000R1';
const CURRENT = '01HXFILTS00000000000000S2';
const PREVIOUS = '01HXFILTS00000000000000S1';
const BODY = '{"id":7,"name":"original-body-text"}';

type Json = any;
type Handlers = Partial<Record<CommandName, (args: Json) => unknown>>;

function base64(text: string): string {
  return btoa(String.fromCharCode(...new TextEncoder().encode(text)));
}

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
    headers: [['content-type', 'application/json']],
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
      headers: [{ name: 'Host', value: 'api.example.test', origin: { kind: 'auto', id: null, name: null } }],
      body_size: 0,
    },
    encoding: null,
    body: {
      len: BODY.length,
      mime: 'application/json',
      is_text: true,
      wire_len: null,
    },
    warnings: [],
    ...over,
  };
}

/** Engine double: the body in pages, filter results as `filterLines`, plus `extra` overrides. */
function backend(filterLines: string[], extra: Handlers) {
  const lines = BODY.split('\n');
  mockCommands({
    // D38: settings_get returns a SettingsSnapshot (settings + revision).
    settings_get: () => ({ revision: 0, settings: {
      language: 'en',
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
    example_list: () => [],
    response_filter: ({ job }: Json): TransformView => ({
      id: job,
      total_lines: filterLines.length,
      bytes: 10,
    }),
    response_filter_text: ({ start, count }: Json) => ({
      start,
      lines: filterLines.slice(start, start + count),
      total_lines: filterLines.length,
    }),
    response_diff: ({ job }: Json): TransformView => ({
      id: job,
      total_lines: 0,
      bytes: 0,
    }),
    response_diff_page: ({ start }: Json) => ({
      start,
      rows: [],
      total_rows: 0,
    }),
    response_document_close: () => null,
    response_transform_cancel: () => true,
    ...extra,
  });
}

interface Open {
  filterLines?: string[];
  extra?: Handlers;
  over?: Partial<ResponseView_Serialize>;
  onsaveexample?: () => void;
}

/** Renders the viewer of a tab whose send completes with `view(over)`. */
async function open(o: Open = {}) {
  backend(o.filterLines ?? ['"filtered-value"'], o.extra ?? {});
  await settings.load(null);
  const r = render(ResponseViewer, {
    tabId: TAB,
    requestId: REQ,
    onsaveexample: o.onsaveexample ?? (() => {}),
  });
  await responses.send(TAB, REQ);
  await emitEvent(`response://${TAB}`, { Completed: view(o.over) });
  await waitFor(() => expect(one('status-badge')).not.toBeNull());
  return r;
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

async function filterInput(): Promise<HTMLInputElement> {
  return (await reveal('resp-filter-input')) as HTMLInputElement;
}

async function apply(expression: string) {
  const input = await filterInput();
  await fireEvent.input(input, { target: { value: expression } });
  await fireEvent.keyDown(input, { key: 'Enter' });
}

function deferred<T>() {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

function errorToasts(): number {
  return get(notify.errors).length;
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

describe('AC-09 filter bar', () => {
  it('ac09_a typing sends no filter; Enter runs exactly one on the current snapshot in the language the expression starts with', async () => {
    await open();
    await find('resp-filter');
    const input = await filterInput();
    for (const text of ['$', '$.', '$.id'])
      await fireEvent.input(input, { target: { value: text } });
    await settle(200);
    expect(calls('response_filter')).toHaveLength(0);

    await fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(calls('response_filter')).toHaveLength(1));
    expect(last('response_filter').source).toEqual({
      type: 'snapshot',
      id: CURRENT,
    });
    expect(last('response_filter').spec).toEqual({
      language: 'json_path',
      expression: '$.id',
    });

    await fireEvent.input(input, { target: { value: '.id' } });
    await settle(200);
    expect(calls('response_filter')).toHaveLength(1);
    await fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(calls('response_filter')).toHaveLength(2));
    expect(last('response_filter').source).toEqual({
      type: 'snapshot',
      id: CURRENT,
    });
    expect(last('response_filter').spec).toEqual({
      language: 'jq',
      expression: '.id',
    });
  });

  it('ac09_a an expression starting at the root $ runs as JSONPath, anything else as jq, with no language picker', async () => {
    await open();
    await find('resp-filter');
    expect(one('resp-filter-lang')).toBeNull();
    const cases: [string, 'json_path' | 'jq'][] = [
      ['$', 'json_path'],
      ['$[0].id', 'json_path'],
      ['  $.items[*]', 'json_path'],
      ['.[] | .id', 'jq'],
      ['$x', 'jq'],
      ['map(.id)', 'jq'],
    ];
    for (const [expression, language] of cases) {
      const before = calls('response_filter').length;
      await apply(expression);
      await waitFor(() => expect(calls('response_filter')).toHaveLength(before + 1));
      expect(last('response_filter').spec, expression).toEqual({ language, expression });
    }
  });

  it('ac09_b the result is read through response_filter_text beside the original body; clearing the field restores the body and closes the document', async () => {
    await open({ filterLines: ['[1]'] });
    await apply('$.a');
    const result = await find('resp-filter-result');
    await waitFor(() => expect(result.textContent).toContain('[1]'));
    const job = last('response_filter').job;
    expect(last('response_filter_text').document).toBe(job);
    expect(one('response-body')).not.toBeNull();
    expect(one('resp-filter-count')!.textContent).toBe('1 line');

    await fireEvent.click(one('resp-filter-input-clear')!);
    await waitFor(() => expect(one('resp-filter-result')).toBeNull());
    expect(one('resp-filter-count')).toBeNull();
    expect(one('response-body')).not.toBeNull();
    await waitFor(() =>
      expect(
        calls('response_document_close').map((c: Json) => c.document),
      ).toContain(job),
    );
  });

  it('ac09_c an invalid filter shows the translated error inline and keeps the body', async () => {
    const detail = { language: 'json_path', reason: 'unexpected end' };
    await open({
      extra: {
        response_filter: () => {
          throw {
            code: 'response.invalid_filter',
            message: 'invalid filter',
            detail,
          };
        },
      },
    });
    await apply('$.items[');
    const error = await find('resp-filter-error');
    expect(error.textContent).toContain(
      tCode('response.invalid_filter', detail),
    );
    expect(one('response-body')).not.toBeNull();
    expect(one('resp-filter-result')).toBeNull();
  });

  it('ac09_d only the later of two overlapping filters is shown and the earlier document is closed', async () => {
    const pending: Record<string, ReturnType<typeof deferred<null>>> = {};
    const docs: Record<string, string> = {};
    await open({
      extra: {
        response_filter: (a: Json) => {
          const d = deferred<null>();
          pending[a.spec.expression] = d;
          return d.promise.then(() => ({
            id: a.job,
            total_lines: 1,
            bytes: 8,
          }));
        },
        response_filter_text: (a: Json) => {
          const which =
            Object.entries(docs).find(([, id]) => id === a.document)?.[0] ??
            '?';
          return { start: 0, lines: [`result-${which}`], total_lines: 1 };
        },
      },
    });
    await apply('$.a');
    await waitFor(() => expect(pending['$.a']).toBeDefined());
    docs.A = last('response_filter').job;
    await apply('$.b');
    await waitFor(() => expect(pending['$.b']).toBeDefined());
    docs.B = last('response_filter').job;
    expect(docs.A).not.toBe(docs.B);

    pending['$.b'].resolve(null);
    const result = await find('resp-filter-result');
    await waitFor(() => expect(result.textContent).toContain('result-B'));
    pending['$.a'].resolve(null);
    await settle(50);
    expect(one('resp-filter-result')!.textContent).toContain('result-B');
    expect(one('resp-filter-result')!.textContent).not.toContain('result-A');
    await waitFor(() =>
      expect(
        calls('response_document_close').map((c: Json) => c.document),
      ).toContain(docs.A),
    );
    expect(
      calls('response_document_close').map((c: Json) => c.document),
    ).not.toContain(docs.B);
  });

  it('ac09_h a running filter can be cancelled with its job id; a null result is not an error', async () => {
    const d = deferred<null>();
    await open({ extra: { response_filter: () => d.promise } });
    await apply('.items[]');
    const cancel = await find('resp-transform-cancel');
    const job = last('response_filter').job;
    expect(typeof job).toBe('string');
    expect(job).toMatch(/^[0-9A-HJKMNP-TV-Z]{26}$/);
    await fireEvent.click(cancel);
    await waitFor(() =>
      expect(last('response_transform_cancel')?.job).toBe(job),
    );
    d.resolve(null);
    await settle(50);
    expect(errorToasts()).toBe(0);
    expect(one('resp-filter-error')).toBeNull();
    expect(one('response-body')).not.toBeNull();
  });
});

describe('AC-11 large filter result', () => {
  it('ac11_e a 200,000-line filter result keeps at most 200 lines in the DOM', async () => {
    const lines = Array.from({ length: 200_000 }, (_, i) => `"v${i}"`);
    await open({ filterLines: lines });
    await apply('$.items[*].id');
    const result = await find('resp-filter-result');
    await waitFor(() => expect(result.textContent).toContain('"v0"'));
    const shown = new Set(result.textContent!.match(/"v\d+"/g) ?? []);
    expect(shown.size).toBeGreaterThan(0);
    expect(shown.size).toBeLessThanOrEqual(200);
    for (const c of calls('response_filter_text') as Json[])
      expect(c.count).toBeLessThanOrEqual(1000);
  });
});

describe('AC-14 examples in the viewer', () => {
  it('ac14_a a completed response offers resp-save-example, which calls onsaveexample', async () => {
    const onsaveexample = vi.fn();
    await open({ onsaveexample });
    const button = await reveal('resp-save-example');
    expect(onsaveexample).not.toHaveBeenCalled();
    await fireEvent.click(button);
    expect(onsaveexample).toHaveBeenCalledTimes(1);
  });

  it('ac14_e an example view shows its body and a badge, with no Sent section and no timing', async () => {
    const example = '01HXFILTE00000000000000E1';
    await open({
      over: {
        source: { type: 'example', example_id: example },
        sent: null,
        timing: null,
        previous_snapshot_id: null,
      },
    });
    await find('example-view-badge');
    await find('response-body');
    expect(one('resp-time')).toBeNull();
    // Nothing the viewer can reveal shows the sent request or the timing waterfall.
    const tried = new Set<Element>();
    for (let i = 0; i < 100; i++) {
      const next = [...document.querySelectorAll<HTMLElement>(CLICKABLE)].find(
        (el) =>
          !tried.has(el) &&
          !el.dataset.testid &&
          !el.closest('[data-testid="virtual-row"]'),
      );
      if (!next) break;
      tried.add(next);
      await fireEvent.click(next);
      expect(one('sent-panel')).toBeNull();
      expect(
        document.querySelector('[data-testid="waterfall-bar"]'),
      ).toBeNull();
    }
  });

  it('ac14_e a live response has no example badge', async () => {
    await open();
    await find('response-body');
    expect(one('example-view-badge')).toBeNull();
  });
});
