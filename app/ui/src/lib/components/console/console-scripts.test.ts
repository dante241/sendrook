// Script logs in the console strip: the Scripts kind, the `HH:MM [script] <text>` lines under
// their request in All, warn/error logs counted in Errors, the filter over log text and the
// empty Scripts state. The backend below filters like the engine: the query also searches log
// text and a warn/error log makes its entry an error.
//
// Clause → test:
//   AC-18.c All · Requests · Scripts · Errors; Scripts = script lines   ac18_c the kind switch…; ac18_c Scripts shows…
//   AC-18.d All: log lines right after their request, HH:MM [script]   ac18_d All shows each log line…
//   AC-18.e warn/error logs count in Errors                            ac18_e a warn log counts…
//   AC-18.f Filter matches log text                                    ac18_f the filter finds…
//   AC-18.g no logs → Scripts shows console-empty                       ac18_g a session without logs…
//   AC-24.b console.ftl keys en + vi, no em dash                         ac24_b the Scripts keys…

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ConsoleLevel, ConsoleScriptLog, ConsoleSummary_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import { console as consoleStore } from '../../stores/console';
import { mockCommands } from '../../../test/ipc-mock';
import ConsolePanel from './ConsolePanel.svelte';

const ECHO = '01HXCONSOLESC000000000000001';
const LIST = '01HXCONSOLESC000000000000002';
const WARNED = '01HXCONSOLESC000000000000003';
const START = Date.UTC(2026, 0, 2, 9, 41, 50);

const log = (text: string, level: ConsoleLevel = 'log', elapsed_us = 20_000_000): ConsoleScriptLog => ({
  level,
  text,
  elapsed_us,
});

type Summary = ConsoleSummary_Serialize & { script_logs: ConsoleScriptLog[] };

function summary(id: string, patch: Partial<Summary> = {}): Summary {
  return {
    id,
    request_id: '01HXREQUEST0000000000000001',
    workspace_name: 'Demo WS',
    request_name: 'Echo user',
    started_unix_ms: START,
    method: 'POST',
    url: 'https://httpbin.org/post',
    outcome: 'completed',
    status: 200,
    elapsed_us: 412_000,
    error_code: null,
    warning_count: 0,
    truncated: false,
    script_logs: [],
    ...patch,
  };
}

/** Newest first, as the engine lists them. */
const SAMPLE = (): Summary[] => [
  summary(ECHO, { script_logs: [log('lastUser = "Sendrook"')] }),
  summary(LIST, {
    request_name: 'List users',
    method: 'GET',
    url: 'https://httpbin.org/get?page=1',
    started_unix_ms: START - 60_000,
  }),
];

const isError = (s: Summary) =>
  s.outcome === 'failed' || s.script_logs.some((l) => l.level === 'warn' || l.level === 'error');

function engine(entries: Summary[]) {
  mockCommands({
    console_list: (a) => {
      const f = a.filter ?? {};
      const q = String(f.query ?? '').toLowerCase();
      const shown = entries
        .filter(
          (s) =>
            !q ||
            [s.request_name, s.method, s.url, s.error_code ?? '', ...s.script_logs.map((l) => l.text)].some((v) =>
              v.toLowerCase().includes(q),
            ),
        )
        .filter((s) => !f.outcome || s.outcome === f.outcome)
        .filter((s) => !f.level || (f.level === 'error') === isError(s));
      return { revision: 1, entries: shown, retained_bytes: 0, evicted_count: 0 };
    },
    console_get: (a) => {
      const s = entries.find((e) => e.id === a.id)!;
      return {
        ...s,
        workspace_id: null,
        tab_id: null,
        sent: null,
        response: null,
        error: null,
        warnings: [],
        redacted: false,
      };
    },
    console_clear: () => 2,
  });
}

const one = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const all = (id: string) => Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const kindButtons = () => Array.from(one('console-filter-kind')!.querySelectorAll('button'));
/** Request rows and script lines in page order, as `row:<id>` / `script:<text>`. */
const sequence = () =>
  Array.from(
    document.querySelectorAll<HTMLElement>('[data-testid="console-row"], [data-testid="console-script-line"]'),
  ).map((el) => (el.dataset.testid === 'console-row' ? `row:${el.dataset.executionId}` : `script:${text(el)}`));
const hhmm = (ms: number) =>
  new Intl.DateTimeFormat('en', { hour: '2-digit', minute: '2-digit', hour12: false }).format(new Date(ms));

async function openPanel(entries: Summary[] = SAMPLE()) {
  engine(entries);
  await consoleStore.open();
  render(ConsolePanel, { props: { onclose: vi.fn() } });
  if (entries.length > 0) await waitFor(() => expect(all('console-row').length).toBeGreaterThan(0));
}

const ftl = import.meta.glob('../../../../../../locales/*/console.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

beforeEach(() => setLang('en'));

afterEach(() => {
  cleanup();
  consoleStore.close();
  consoleStore.setFilter({ query: '', outcome: null, level: null });
  setLang('en');
});

describe('console script logs', () => {
  it('ac18_c the kind switch reads All, Requests, Scripts, Errors with console-kind-scripts', async () => {
    await openPanel();
    expect(kindButtons().map((b) => text(b).replace(/\s*\d+$/, ''))).toEqual(['All', 'Requests', 'Scripts', 'Errors']);
    expect(one('console-kind-scripts')).not.toBeNull();
  });

  it('ac18_c Scripts shows only the script lines, no request rows', async () => {
    await openPanel();
    await fireEvent.click(one('console-kind-scripts')!);
    await waitFor(() => expect(all('console-row')).toHaveLength(0));
    const lines = all('console-script-line');
    expect(lines.map(text)).toEqual([`${hhmm(START + 20_000)} [script] lastUser = "Sendrook"`]);
  });

  it('ac18_d All shows each log line right after its request as HH:MM [script] text', async () => {
    await openPanel();
    await waitFor(() => expect(all('console-script-line')).toHaveLength(1));
    const line = `${hhmm(START + 20_000)} [script] lastUser = "Sendrook"`;
    expect(sequence()).toEqual([`row:${ECHO}`, `script:${line}`, `row:${LIST}`]);
    expect(all('console-script-line')[0].dataset.level).toBe('log');
  });

  it('ac18_e a warn log counts in Errors and its entry is listed there', async () => {
    const entries = [
      ...SAMPLE(),
      summary(WARNED, { request_name: 'Warned', script_logs: [log('slow upstream', 'warn')] }),
    ];
    await openPanel(entries);
    await waitFor(() => expect(text(one('console-kind-errors'))).toMatch(/^Errors\s*1$/));
    await waitFor(() => expect(all('console-script-line').map((l) => l.dataset.level)).toContain('warn'));
    await fireEvent.click(one('console-kind-errors')!);
    await waitFor(() => expect(all('console-row').map((r) => r.dataset.executionId)).toEqual([WARNED]));
  });

  it('ac18_f the filter finds an entry by its log text', async () => {
    await openPanel();
    const search = one('console-search') as HTMLInputElement;
    await fireEvent.input(search, { target: { value: 'lastUser' } });
    await waitFor(() => expect(all('console-row').map((r) => r.dataset.executionId)).toEqual([ECHO]));
    expect(all('console-script-line').map(text)).toEqual([`${hhmm(START + 20_000)} [script] lastUser = "Sendrook"`]);
  });

  it('ac18_g a session without logs shows console-empty under Scripts', async () => {
    await openPanel([summary(LIST, { script_logs: [] })]);
    await fireEvent.click(one('console-kind-scripts')!);
    await waitFor(() => expect(one('console-empty')).not.toBeNull());
    expect(all('console-script-line')).toHaveLength(0);
  });

  it('ac24_b the Scripts keys of console.ftl are in en and vi, without an em dash', () => {
    for (const language of ['en', 'vi']) {
      const [source] = Object.entries(ftl)
        .filter(([path]) => path.split('/').at(-2) === language)
        .map(([, s]) => s);
      for (const key of ['console-kind-scripts', 'console-script-tag']) {
        const value = source?.match(new RegExp(`^${key}\\s*=\\s*(.+)$`, 'm'))?.[1]?.trim();
        expect(value, `${language} ${key}`).toBeTruthy();
        expect(value, `${language} ${key}`).not.toContain('\u2014');
      }
    }
  });
});
