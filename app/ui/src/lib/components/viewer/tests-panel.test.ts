// Response Tests tab: the pass/fail list of the send's tests and assertions.
//
// Clause → test:
//   AC-21.a Tests always, after Timeline, 3/3   ac21_a the Tests tab follows Timeline…; ac21_a three passing tests…
//   AC-21.b failure: 1/2, reason in the row     ac21_b a failing test counts 1/2…
//           (error tone, mono: visual, checked by the fidelity pair)
//           error-tone count, error dot, error-coloured  ac21_b the failing count, mark and name take the error tone…
//           name and mono reason (structure)
//   AC-21.c columns ✓ | Test | Source | Time     ac21_c the table has the columns… (✓ header: any text)…
//   AC-21.d time in ms, one decimal, by locale  ac21_d the time reads 0.4 ms in en and 0,4 ms in vi
//   AC-21.e no tests → no count, tests-empty    ac21_e a response without tests…
//   AC-21.f skipped untrusted → notice above    ac21_f scripts skipped as untrusted…; ac21_f no skip warning…
//   AC-21.g selected style on the Tests tab     ac21_g picking Tests selects it…; --err on --sel-bg pair in
//                                               src/lib/styles/contrast.test.ts (response Tests tab)…
//   AC-24.b viewer.ftl Tests keys en + vi,     ac24_b every Tests tab key of viewer.ftl…
//           non-empty, no em dash
//   AC-12.f assertion row Source = Assertion;   ac12_f_failing_assertion_row_is_source_assertion…;
//           fail shows `reason` translated      ac12_f_failing_assertion_without_reason…
//           (vi ≠ en); no `reason` → `error`

import { cleanup, fireEvent, render, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { Diagnostic_Serialize, ResponseView_Serialize, TestResult_Serialize } from '../../bindings';
import { setLang, t, tCode } from '../../i18n';
import { responses } from '../../stores/responses';
import { settings } from '../../stores/settings';
import { emitEvent, mockCommands } from '../../../test/ipc-mock';
import ResponseViewer from './ResponseViewer.svelte';

const locales = import.meta.glob('../../../../../../locales/*/viewer.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

/** `id → value` of every message of `language`'s viewer.ftl. */
function viewerFtl(language: string): Map<string, string> {
  const [text] = Object.entries(locales)
    .filter(([path]) => path.split('/').at(-2) === language)
    .map(([, t]) => t);
  return new Map([...(text ?? '').matchAll(/^([A-Za-z][\w-]*)\s*=[ \t]*(.*)$/gm)].map((m) => [m[1], m[2].trim()]));
}

/** The Tests tab messages of viewer.ftl (M5A-CONTEXT Fluent contract), with the arguments each takes. */
const TESTS_KEYS: Array<[string, string[]]> = [
  ['viewer-section-tests', []],
  ['tests-col-test', []],
  ['tests-col-source', []],
  ['tests-col-time', []],
  ['tests-source-script', []],
  ['tests-source-assertion', []],
  ['tests-empty', []],
  ['tests-skipped', ['count']],
  ['tests-time', ['ms']],
];

const TAB = '01HXM5ATT00000000000000T1';
const REQ = '01HXM5ATR00000000000000R1';
const URL = 'https://api.example.test/users/1';

const pass = (name: string, source: 'script' | 'assertion' = 'script', elapsed_us = 400): TestResult_Serialize => ({
  name,
  passed: true,
  error: null,
  source,
  owner: 'request',
  elapsed_us,
});

const ECHO = [
  pass('Status == 200', 'assertion', 100),
  pass('Response time < 1000 ms', 'assertion', 100),
  pass('echoes name'),
];
const MISSING = [
  pass('status is 404'),
  {
    ...pass('found'),
    passed: false,
    error: 'expected response to have status code 200 but got 404',
  },
];
const SKIPPED: Diagnostic_Serialize = {
  code: 'script.skipped_untrusted',
  args: { count: '2' },
  message: '2 scripts were skipped because this workspace is not trusted',
};

function view(patch: Partial<ResponseView_Serialize>): ResponseView_Serialize {
  return {
    snapshot_id: '01HXM5ATS00000000000000S1',
    previous_snapshot_id: null,
    history_id: null,
    source: { type: 'live' },
    status: 200,
    reason: 'OK',
    version: 'HTTP/1.1',
    url: URL,
    headers: [['content-type', 'application/json']],
    cookies: [],
    size: { headers: 120, wire: 2, body: 2 },
    timing: {
      dns: 0,
      connect: 0,
      tls: 0,
      ttfb: 0,
      download: 0,
      total: 123_000,
    },
    redirects: [],
    tls: null,
    sent: {
      method: 'GET',
      url: URL,
      version: 'HTTP/1.1',
      headers: [],
      body_size: 0,
    },
    encoding: null,
    body: { len: 2, mime: 'application/json', is_text: true, wire_len: null },
    warnings: [],
    tests: [],
    script_logs: [],
    ...patch,
  };
}

const one = (root: ParentNode, id: string) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const all = (root: ParentNode, id: string) => [...root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

function find(root: ParentNode, id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(root, id);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

/** Renders the viewer of a tab whose send completes with `patch` applied to the response. */
async function open(patch: Partial<ResponseView_Serialize>) {
  mockCommands({
    settings_get: () => ({
      revision: 0,
      settings: {
        language: 'en',
        display_limit_bytes: 2 * 1024 * 1024,
        shortcuts: {},
      },
    }),
    request_send: () => null,
    response_close: () => null,
    example_list: () => [],
    response_text: ({ start }: { start: number }) => ({
      start,
      lines: ['{}'],
      total_lines: 1,
    }),
    response_search: () => [],
  });
  await settings.load(null);
  const r = render(ResponseViewer, {
    tabId: TAB,
    requestId: REQ,
    onsaveexample: () => {},
  });
  await responses.send(TAB, REQ);
  await emitEvent(`response://${TAB}`, { Completed: view(patch) });
  await find(r.container, 'status-badge');
  return r.container;
}

/** Opens the Tests section and returns its panel. */
async function testsPanel(c: HTMLElement): Promise<HTMLElement> {
  await fireEvent.click(one(c, 'resp-tab-tests')!);
  return find(c, 'tests-panel');
}

/** The count after the Tests label: the element inside the tab whose text is `passed/total`. */
const countOf = (tab: HTMLElement) =>
  [...tab.querySelectorAll<HTMLElement>('*')].find((el) => /^\d+\/\d+$/.test(text(el)));

/** The column headers of the tests list, by role, in order. */
const headersOf = (panel: HTMLElement) => within(panel).getAllByRole('columnheader').map(text);

/** A row's cells (data or row header), by role, in document order. */
function cellsOf(row: HTMLElement): HTMLElement[] {
  const q = within(row);
  return [...q.queryAllByRole('cell'), ...q.queryAllByRole('rowheader'), ...q.queryAllByRole('gridcell')].sort(
    (a, b) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1),
  );
}

/** The text of `row`'s cell under the column headed `head`. */
async function cellUnder(panel: HTMLElement, row: HTMLElement, head: string): Promise<string> {
  const i = headersOf(panel).indexOf(head);
  expect(i, `column ${head}`).toBeGreaterThanOrEqual(0);
  return text(cellsOf(row)[i]);
}

beforeEach(() => {
  responses.reset();
  setLang('en');
});

afterEach(() => {
  cleanup();
  responses.reset();
  setLang('en');
});

const MISMATCH: Diagnostic_Serialize = {
  code: 'assert.mismatch',
  args: { actual: '404', op: '==', expected: '200' },
  message: 'expected 200, got 404',
};
const failedAssertion = (reason?: Diagnostic_Serialize): TestResult_Serialize => ({
  ...pass('Status == 200', 'assertion', 100),
  passed: false,
  error: 'expected 200, got 404',
  ...(reason ? { reason } : {}),
});

describe('assertion results', () => {
  it('ac12_f_failing_assertion_row_is_source_assertion_and_shows_the_translated_reason', async () => {
    const c = await open({ status: 404, reason: 'Not Found', tests: [failedAssertion(MISMATCH)] });
    const panel = await testsPanel(c);
    const row = one(panel, 'tests-row')!;
    expect(row.dataset.source).toBe('assertion');
    expect(await cellUnder(panel, row, 'Source')).toBe('Assertion');
    const en = tCode(MISMATCH.code, MISMATCH.args);
    expect(text(one(row, 'tests-row-error'))).toBe(en);
    setLang('vi');
    const vi = tCode(MISMATCH.code, MISMATCH.args);
    expect(vi).not.toBe(en);
    await waitFor(() => expect(text(one(one(c, 'tests-row')!, 'tests-row-error'))).toBe(vi));
  });

  it('ac12_f_failing_assertion_without_reason_shows_its_error', async () => {
    const c = await open({ status: 404, reason: 'Not Found', tests: [failedAssertion()] });
    const row = one(await testsPanel(c), 'tests-row')!;
    expect(text(one(row, 'tests-row-error'))).toBe('expected 200, got 404');
  });
});

describe('Tests tab', () => {
  it('ac21_a the Tests tab follows Timeline in the response tabs', async () => {
    const c = await open({ tests: ECHO });
    const ids = [...one(c, 'response-tabs')!.querySelectorAll<HTMLElement>('[role="tab"]')].map(
      (b) => b.dataset.testid,
    );
    expect(ids.slice(-2)).toEqual(['resp-tab-timeline', 'resp-tab-tests']);
  });

  it('ac21_a three passing tests label the tab Tests 3/3 and list three passing rows', async () => {
    const c = await open({ tests: ECHO });
    const tab = one(c, 'resp-tab-tests')!;
    expect(text(tab).replace(/\s/g, '')).toBe('Tests3/3');
    const rows = all(await testsPanel(c), 'tests-row');
    expect(rows.map((r) => r.dataset.passed)).toEqual(['true', 'true', 'true']);
    expect(all(c, 'tests-row-error')).toHaveLength(0);
  });

  it('ac21_b a failing test counts 1/2 and its row shows the reason', async () => {
    const c = await open({ status: 404, reason: 'Not Found', tests: MISSING });
    const tab = one(c, 'resp-tab-tests')!;
    expect(text(tab).replace(/\s/g, '')).toBe('Tests1/2');

    const rows = all(await testsPanel(c), 'tests-row');
    expect(rows.map((r) => r.dataset.passed)).toEqual(['true', 'false']);
    const failed = rows[1];
    expect(text(failed)).toContain('found');
    const reason = one(failed, 'tests-row-error')!;
    expect(text(reason)).toBe('expected response to have status code 200 but got 404');
    expect(one(rows[0], 'tests-row-error')).toBeNull();
  });

  it('ac21_b the failing count, mark and name take the error tone and the reason is mono', async () => {
    const c = await open({ status: 404, reason: 'Not Found', tests: MISSING });
    const failingCount = countOf(one(c, 'resp-tab-tests')!)!;
    expect(failingCount.classList.contains('err')).toBe(true);
    const rows = all(await testsPanel(c), 'tests-row');
    const [ok, failed] = rows;
    expect(failed.classList.contains('fail')).toBe(true);
    expect(failed.querySelector('td.mark .dot')).not.toBeNull();
    expect(failed.querySelector('td.mark svg')).toBeNull();
    expect(text(failed.querySelector('.title'))).toBe('found');
    expect(one(failed, 'tests-row-error')!.classList.contains('mono')).toBe(true);
    expect(ok.classList.contains('fail')).toBe(false);
    expect(ok.querySelector('td.mark .dot')).toBeNull();
    expect(ok.querySelector('td.mark svg')).not.toBeNull();
    cleanup();
    responses.reset();
    const passing = await open({ tests: ECHO });
    expect(countOf(one(passing, 'resp-tab-tests')!)!.classList.contains('err')).toBe(false);
  });

  it('ac21_c the table has the columns ✓, Test, Source and Time, Source naming Script or Assertion', async () => {
    const c = await open({ tests: ECHO });
    const panel = await testsPanel(c);
    const heads = headersOf(panel);
    expect(heads).toHaveLength(4);
    expect(heads.slice(1)).toEqual(['Test', 'Source', 'Time']);

    const rows = all(panel, 'tests-row');
    expect(rows.map((r) => r.dataset.source)).toEqual(['assertion', 'assertion', 'script']);
    const sources = await Promise.all(rows.map((r) => cellUnder(panel, r, 'Source')));
    expect(sources).toEqual(['Assertion', 'Assertion', 'Script']);
    expect(await cellUnder(panel, rows[2], 'Test')).toBe('echoes name');
  });

  it('ac21_d the time reads 0.4 ms in en and 0,4 ms in vi', async () => {
    const c = await open({ tests: [pass('echoes name', 'script', 400)] });
    // The header follows the UI language (vi "Thời gian").
    const timeCell = async () => {
      const panel = await testsPanel(c);
      return cellUnder(panel, all(panel, 'tests-row')[0], t('tests-col-time'));
    };
    expect(await timeCell()).toBe('0.4 ms');
    setLang('vi');
    await waitFor(async () => expect(await timeCell()).toBe('0,4 ms'));
  });

  it('ac21_e a response without tests keeps the Tests tab, without a count, and shows tests-empty', async () => {
    const c = await open({ tests: [] });
    const tab = one(c, 'resp-tab-tests')!;
    expect(text(tab)).toBe('Tests');
    expect(countOf(tab)).toBeUndefined();
    const panel = await testsPanel(c);
    expect(one(panel, 'tests-empty') ?? one(c, 'tests-empty')).not.toBeNull();
    expect(all(c, 'tests-row')).toHaveLength(0);
  });

  it('ac21_f scripts skipped as untrusted show a notice with their count above the tests list', async () => {
    const c = await open({
      warnings: [SKIPPED],
      tests: [pass('Status == 200', 'assertion', 100)],
    });
    const panel = await testsPanel(c);
    const skipped = one(panel, 'tests-skipped')!;
    expect(skipped).not.toBeNull();
    expect(text(skipped)).toMatch(/\b2\b/);
    const row = one(panel, 'tests-row')!;
    expect(skipped.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it('ac21_f no skip warning, no tests-skipped', async () => {
    const c = await open({ tests: ECHO });
    await testsPanel(c);
    expect(one(c, 'tests-skipped')).toBeNull();
  });

  it('ac24_b every Tests tab key of viewer.ftl is in en and vi, non-empty, without an em dash', () => {
    for (const language of ['en', 'vi']) {
      const messages = viewerFtl(language);
      expect(messages.size, `${language}/viewer.ftl read`).toBeGreaterThan(0);
      for (const [key, args] of TESTS_KEYS) {
        const value = messages.get(key);
        expect(value, `${language}/viewer.ftl ${key}`).toBeTruthy();
        expect(value, `${language}/viewer.ftl ${key} em dash`).not.toContain('\u2014');
        for (const arg of args)
          expect(value, `${language}/viewer.ftl ${key} { $${arg} }`).toMatch(new RegExp(`\\{\\s*\\$${arg}\\b`));
      }
    }
  });

  it('ac21_g picking Tests selects it with the selected style and leaves Body unselected', async () => {
    const c = await open({ tests: MISSING });
    await testsPanel(c);
    const tab = one(c, 'resp-tab-tests')!;
    expect(tab.getAttribute('aria-selected')).toBe('true');
    expect(one(c, 'resp-tab-body')!.getAttribute('aria-selected')).toBe('false');
  });
});
