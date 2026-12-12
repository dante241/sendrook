// A stored send reopened from History shows its tests as the original send did.
//
// Clause → test:
//   AC-17.d history → Tests 3/3   ac17_d the stored response of a send with three passing tests…

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import type { HistorySummary_Serialize, ResponseView_Serialize, TestResult_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import { historyMode, historySelected } from '../../stores/history-view';
import { responses } from '../../stores/responses';
import { settings } from '../../stores/settings';
import { mockCommands } from '../../../test/ipc-mock';
import HistoryView from './HistoryView.svelte';

const ENTRY = '01HXM5AHE00000000000000E1';
const REQ = '01HXM5AHR00000000000000R1';
const URL = 'https://api.example.test/users';

const result = (name: string, source: 'script' | 'assertion'): TestResult_Serialize => ({
  name,
  passed: true,
  error: null,
  source,
  owner: 'request',
  elapsed_us: 100,
});

const SUMMARY: HistorySummary_Serialize = {
  id: ENTRY,
  workspace_id: '01HXM5AHW00000000000000W1',
  request_id: REQ,
  request_name: 'Echo user',
  environment_id: null,
  environment_name: null,
  started_unix_ms: 1_765_000_000_000,
  elapsed_us: 123_000,
  method: 'POST',
  url: URL,
  outcome: 'completed',
  status: 200,
  reason: 'OK',
  error_code: null,
  body_len: 2,
  truncated: false,
  redacted: false,
  preview: 'Echo user',
};

const STORED: ResponseView_Serialize = {
  snapshot_id: '01HXM5AHS00000000000000S1',
  previous_snapshot_id: null,
  history_id: ENTRY,
  source: { type: 'history', history_id: ENTRY, truncated: false },
  status: 200,
  reason: 'OK',
  version: 'HTTP/1.1',
  url: URL,
  headers: [['content-type', 'application/json']],
  cookies: [],
  size: { headers: 120, wire: 2, body: 2 },
  timing: { dns: 0, connect: 0, tls: 0, ttfb: 0, download: 0, total: 123_000 },
  redirects: [],
  tls: null,
  sent: { method: 'POST', url: URL, version: 'HTTP/1.1', headers: [], body_size: 0 },
  encoding: null,
  body: { len: 2, mime: 'application/json', is_text: true, wire_len: null },
  warnings: [],
  tests: [
    result('Status == 200', 'assertion'),
    result('Response time < 1000 ms', 'assertion'),
    result('echoes name', 'script'),
  ],
  script_logs: [{ level: 'log', text: 'lastUser = "***"', elapsed_us: 50 }],
};

const one = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const all = (id: string) => [...document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

function present(id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id);
    if (!el) throw new Error(`no ${id}`);
    return el;
  });
}

afterEach(() => {
  cleanup();
  historySelected.set(null);
  historyMode.set('response');
  responses.reset();
});

describe('History: stored tests', () => {
  it('ac17_d the stored response of a send with three passing tests shows Tests 3/3 and their rows', async () => {
    mockCommands({
      settings_get: () => ({
        revision: 0,
        settings: { language: 'en', display_limit_bytes: 2 * 1024 * 1024, shortcuts: {} },
      }),
      history_view: () => STORED,
      response_close: () => null,
      example_list: () => [],
      response_text: ({ start }: { start: number }) => ({ start, lines: ['{}'], total_lines: 1 }),
      response_search: () => [],
    });
    await settings.load(null);
    setLang('en');
    responses.reset();
    historyMode.set('response');
    historySelected.set(SUMMARY);
    render(HistoryView);

    await present('status-badge');
    const tab = await present('resp-tab-tests');
    expect(text(tab).replace(/\s/g, '')).toBe('Tests3/3');
    await fireEvent.click(tab);
    await present('tests-panel');
    const rows = all('tests-row');
    expect(rows.map((r) => r.dataset.passed)).toEqual(['true', 'true', 'true']);
    expect(rows.map((r) => r.dataset.source)).toEqual(['assertion', 'assertion', 'script']);
  });
});
