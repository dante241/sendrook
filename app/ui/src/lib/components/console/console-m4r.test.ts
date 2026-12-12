// The console strip on the macOS design: the All/Requests/Errors switch and the filter field feeding
// `console_list`, Clear, the entry log, focus going back to the console toggle on close, and the
// empty states.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ConsoleSummary_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import { console as consoleStore } from '../../stores/console';
import { calls, mockCommands } from '../../../test/ipc-mock';
import ConsolePanel from './ConsolePanel.svelte';

const OK = '01HXCONSOLE0K000000000000001';
const FAILED = '01HXCONSOLEFA000000000000002';

function summary(id: string, patch: Partial<ConsoleSummary_Serialize> = {}): ConsoleSummary_Serialize {
  return {
    id,
    request_id: '01HXREQUEST0000000000000001',
    workspace_name: 'Demo WS',
    request_name: 'List users',
    started_unix_ms: Date.UTC(2026, 0, 2, 9, 41),
    method: 'GET',
    url: 'https://api.x/users',
    outcome: 'completed',
    status: 200,
    elapsed_us: 412_000,
    error_code: null,
    warning_count: 0,
    truncated: false,
    script_logs: [],
    ...patch,
  } as ConsoleSummary_Serialize;
}

const SAMPLE = () => [
  summary(FAILED, { method: 'POST', url: 'https://api.x/login', outcome: 'failed', status: null, error_code: 'http.connect' }),
  summary(OK),
];

/** A console whose `console_list` filters like the engine: query, outcome, and `error` = failed. */
function engine(start: ConsoleSummary_Serialize[] = SAMPLE()) {
  let entries = start;
  let revision = 1;
  mockCommands({
    console_list: (a) => {
      const f = a.filter ?? {};
      const q = String(f.query ?? '').toLowerCase();
      const shown = entries
        .filter((s) => !q || [s.request_name, s.method, s.url, s.error_code ?? ''].some((v) => v.toLowerCase().includes(q)))
        .filter((s) => !f.outcome || s.outcome === f.outcome)
        .filter((s) => !f.level || (f.level === 'error') === (s.outcome === 'failed'));
      return { revision, entries: shown, retained_bytes: 0, evicted_count: 0 };
    },
    console_clear: () => {
      entries = [];
      return ++revision;
    },
  });
}

const one = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="console-row"]'));
const rowIds = () => rows().map((r) => r.dataset.executionId);
const lastFilter = () => (calls('console_list').at(-1) as { filter: Record<string, unknown> }).filter;
const searchInput = () => one('console-search') as HTMLInputElement;
const kindButtons = () => Array.from(one('console-filter-kind')!.querySelectorAll('button'));

/** The status bar toggle stands in as a plain button controlling the panel. */
function addToggle(): HTMLButtonElement {
  const toggle = document.createElement('button');
  toggle.dataset.testid = 'console-toggle';
  toggle.setAttribute('aria-controls', 'console-panel');
  document.body.appendChild(toggle);
  return toggle;
}

async function openPanel(entries?: ConsoleSummary_Serialize[]) {
  engine(entries);
  const onclose = vi.fn();
  await consoleStore.open();
  const view = render(ConsolePanel, { props: { onclose } });
  const expected = entries ?? SAMPLE();
  if (expected.length > 0) await waitFor(() => expect(rows()).toHaveLength(expected.length));
  return { onclose, view };
}

beforeEach(() => setLang('en'));

afterEach(() => {
  cleanup();
  consoleStore.close();
  consoleStore.setFilter({ query: '', outcome: null, level: null });
  document.querySelectorAll('[data-testid="console-toggle"]').forEach((t) => t.remove());
  setLang('en');
});

describe('console strip', () => {
  it('the kind switch is a segmented All, Requests, Scripts, Errors with All pressed and the error count', async () => {
    await openPanel();
    const kinds = one('console-filter-kind')!;
    expect(kinds.classList.contains('seg')).toBe(true);
    expect(kindButtons().map((b) => b.textContent?.trim())).toEqual(['All', 'Requests', 'Scripts', 'Errors 1']);
    expect(kindButtons().map((b) => b.getAttribute('aria-pressed'))).toEqual(['true', 'false', 'false', 'false']);
    expect(kinds.getAttribute('aria-label')).toBe('Show');
    setLang('vi');
    await waitFor(() => expect(kindButtons().map((b) => b.textContent?.trim())).toEqual(['Tất cả', 'Request', 'Script', 'Lỗi 1']));
  });

  it('Errors lists only failed entries through the error level, Requests and All drop it', async () => {
    await openPanel();
    await fireEvent.click(one('console-kind-errors')!);
    await waitFor(() => expect(lastFilter()).toEqual({ query: '', outcome: null, level: 'error' }));
    await waitFor(() => expect(rowIds()).toEqual([FAILED]));
    expect(one('console-kind-errors')!.getAttribute('aria-pressed')).toBe('true');

    await fireEvent.click(one('console-kind-requests')!);
    await waitFor(() => expect(lastFilter()).toEqual({ query: '', outcome: null, level: null }));
    await waitFor(() => expect(rowIds()).toEqual([FAILED, OK]));

    await fireEvent.click(one('console-kind-errors')!);
    await waitFor(() => expect(rowIds()).toEqual([FAILED]));
    await fireEvent.click(one('console-kind-all')!);
    await waitFor(() => expect(lastFilter().level).toBeNull());
    await waitFor(() => expect(rowIds()).toEqual([FAILED, OK]));
  });

  it('a reopened panel keeps the Errors kind of the store filter', async () => {
    await openPanel();
    await fireEvent.click(one('console-kind-errors')!);
    await waitFor(() => expect(rowIds()).toEqual([FAILED]));
    cleanup();
    render(ConsolePanel, { props: { onclose: vi.fn() } });
    expect(one('console-kind-errors')!.getAttribute('aria-pressed')).toBe('true');
  });

  it('the search field filters by query, keeps the kind, and Escape on it clears before closing', async () => {
    const { onclose } = await openPanel();
    const input = searchInput();
    expect(input.closest('.search')).not.toBeNull();
    expect(document.activeElement).toBe(input);
    expect(input.getAttribute('aria-label')).toBe('Filter console by name, method, URL, error code or script log');
    await fireEvent.click(one('console-kind-errors')!);
    await fireEvent.input(input, { target: { value: 'login' } });
    await waitFor(() => expect(lastFilter()).toEqual({ query: 'login', outcome: null, level: 'error' }));
    await waitFor(() => expect(rowIds()).toEqual([FAILED]));

    await fireEvent.keyDown(input, { key: 'Escape' });
    await waitFor(() => expect(lastFilter()).toEqual({ query: '', outcome: null, level: 'error' }));
    expect(input.value).toBe('');
    expect(onclose).not.toHaveBeenCalled();
  });

  it('Clear empties the console and leaves the empty state', async () => {
    await openPanel();
    await fireEvent.click(one('console-clear')!);
    await waitFor(() => expect(calls('console_clear')).toHaveLength(1));
    await waitFor(() => expect(one('console-empty')?.textContent).toBe('No requests sent yet in this session'));
    expect((one('console-clear') as HTMLButtonElement).disabled).toBe(true);
  });

  it('entries are lines of a code log with the time, method colour and the failure in the error tone', async () => {
    await openPanel();
    const log = document.querySelector('[role="listbox"]')!;
    expect(log.classList.contains('code')).toBe(true);
    const [failed, ok] = rows();
    expect(ok.classList.contains('cl')).toBe(true);
    expect(ok.querySelector('.no')?.textContent).toMatch(/^\d{2}:\d{2}$/);
    expect(ok.querySelector('.m-get')?.textContent).toBe('GET');
    expect(ok.querySelector('.s')?.textContent).toBe('200');
    expect(ok.textContent).toContain('412 ms');
    expect(failed.classList.contains('failed')).toBe(true);
    expect(failed.textContent).toContain('Failed');
    expect(failed.textContent).toContain('http.connect');
    // The detail opens beside the log only once an entry is picked.
    expect(one('console-detail')).toBeNull();
  });
});

describe('closing', () => {
  it('Escape closes and puts the focus on the console toggle', async () => {
    const toggle = addToggle();
    const { onclose } = await openPanel();
    rows()[0].focus();
    await fireEvent.keyDown(rows()[0], { key: 'Escape' });
    expect(onclose).toHaveBeenCalledTimes(1);
    expect(document.activeElement).toBe(toggle);
  });

  it('removing the panel while it holds the focus hands it to the console toggle', async () => {
    const toggle = addToggle();
    const { view } = await openPanel();
    expect(document.activeElement).toBe(searchInput());
    view.unmount();
    expect(one('console-panel')).toBeNull();
    expect(document.activeElement).toBe(toggle);
  });

  it('removing the panel leaves the focus alone when it is elsewhere', async () => {
    addToggle();
    const elsewhere = document.createElement('input');
    document.body.appendChild(elsewhere);
    try {
      const { view } = await openPanel();
      elsewhere.focus();
      view.unmount();
      expect(document.activeElement).toBe(elsewhere);
    } finally {
      elsewhere.remove();
    }
  });
});

describe('empty states', () => {
  it('no entries shows the shared empty state', async () => {
    await openPanel([]);
    await waitFor(() => expect(one('console-empty')).not.toBeNull());
    const empty = one('console-empty')!;
    expect(empty.classList.contains('empty')).toBe(true);
    expect(empty.textContent).toBe('No requests sent yet in this session');
    expect(rows()).toHaveLength(0);
  });

  it('a filter matching nothing says so instead', async () => {
    await openPanel([summary(OK)]);
    await fireEvent.click(one('console-kind-errors')!);
    await waitFor(() => expect(one('console-empty')?.textContent).toBe('No entries match the filter'));
  });
});
