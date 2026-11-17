// The console panel: toggle and labelled region, rows, filters and counts, details, clear and copy,
// keyboard use, evicted/empty states, polite announcements, error toasts and language switching.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ConsoleEntry_Serialize } from '../../bindings';
import { setLang, tCode } from '../../i18n';
import { console as consoleStore } from '../../stores/console';
import { toasts } from '../../stores/toasts';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import ConsolePanel from './ConsolePanel.svelte';

const OK = '01HXCONSOLE0K000000000000001';
const FAILED = '01HXCONSOLEFA000000000000002';
const WARNED = '01HXCONSOLEWA000000000000003';

function entry(id: string, patch: Partial<ConsoleEntry_Serialize> = {}): ConsoleEntry_Serialize {
  return {
    id,
    workspace_id: null,
    workspace_name: 'Demo WS',
    request_id: '01HXREQUEST0000000000000001',
    request_name: 'List users',
    tab_id: null,
    started_unix_ms: 1_700_000_000_000,
    elapsed_us: ELAPSED_US,
    method: 'GET',
    url: 'https://api.x/users',
    outcome: 'completed',
    sent: {
      method: 'GET',
      url: 'https://api.x/users',
      version: 'HTTP/1.1',
      headers: [{ name: 'Authorization', value: '***', origin: { kind: 'request', id: null, name: null } }],
      body_size: 0,
    },
    response: {
      status: 200,
      reason: 'OK',
      headers: [['Content-Type', 'application/json']],
      size: { headers: 100, wire: 22, body: 22 },
      timing: { dns: 0, connect: 0, tls: 0, ttfb: 0, download: 0, total: 1_234_000 },
      body: { text: '{"id": 1, "name": "a"}', original_bytes: 22, truncated: false, omitted: false, redacted: false },
    },
    error: null,
    warnings: [],
    script_logs: [],
    redacted: true,
    truncated: false,
    ...patch,
  } as ConsoleEntry_Serialize;
}

function sample(): ConsoleEntry_Serialize[] {
  return [
    entry(WARNED, {
      request_name: 'Stats',
      url: 'https://api.x/stats',
      warnings: [{ code: 'request.path_param_empty', args: { name: 'id' }, message: 'empty' }],
      truncated: true,
    }),
    entry(FAILED, {
      request_name: 'Đăng nhập',
      method: 'POST',
      url: 'https://api.x/login',
      outcome: 'failed',
      sent: null,
      response: null,
      error: { code: 'http.connect', message: 'refused', detail: {} },
    }),
    entry(OK),
  ];
}

interface World {
  entries: ConsoleEntry_Serialize[];
  revision: number;
  evicted: number;
}

/** A console engine whose `console_list` filters like the real one (query on name/method/URL/error code). */
function engine(patch: Partial<World> = {}, copy?: (ids: string[]) => string): World {
  const w: World = { entries: sample(), revision: 3, evicted: 0, ...patch };
  const byId = (id: string) => {
    const e = w.entries.find((x) => x.id === id);
    if (!e) throw { code: 'engine.console_missing', message: 'missing', detail: { id } };
    return e;
  };
  mockCommands({
    console_list: (a) => {
      const f = a.filter ?? {};
      const q = String(f.query ?? '').toLowerCase();
      const entries = w.entries
        .map((e) => ({
          id: e.id,
          request_id: e.request_id,
          workspace_name: e.workspace_name,
          request_name: e.request_name,
          started_unix_ms: e.started_unix_ms,
          method: e.method,
          url: e.url,
          outcome: e.outcome,
          status: e.response?.status ?? null,
          elapsed_us: e.elapsed_us,
          error_code: e.error?.code ?? null,
          warning_count: e.warnings.length,
          truncated: e.truncated,
        }))
        .filter((s) => !q || [s.request_name, s.method, s.url, s.error_code ?? ''].some((v) => v.toLowerCase().includes(q)))
        .filter((s) => !f.outcome || s.outcome === f.outcome)
        .filter((s) => !f.level || (f.level === 'error' ? s.outcome === 'failed' : f.level === 'warn' ? s.warning_count > 0 : true));
      return { revision: w.revision, entries, retained_bytes: 0, evicted_count: w.evicted };
    },
    console_get: (a) => byId(a.id),
    console_clear: () => {
      w.entries = [];
      w.revision += 1;
      return w.revision;
    },
    console_copy: (a) => (copy ? copy(a.ids) : JSON.stringify((a.ids as string[]).map(byId))),
  });
  return w;
}

const clipboard = { writeText: vi.fn(async (_text: string) => undefined) };

const one = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="console-row"]'));
const rowIds = () => rows().map((r) => r.dataset.executionId);
const rowOf = (id: string) => {
  const r = rows().find((el) => el.dataset.executionId === id);
  if (!r) throw new Error(`no console row ${id}`);
  return r;
};
const selectedIndex = () => rows().findIndex((r) => r.getAttribute('aria-selected') === 'true');
const settle = (ms = 60) => new Promise((r) => setTimeout(r, ms));

async function openPanel(patch: Partial<World> = {}, copy?: (ids: string[]) => string) {
  const world = engine(patch, copy);
  const onclose = vi.fn();
  await consoleStore.open();
  render(ConsolePanel, { props: { onclose } });
  if (world.entries.length > 0) await waitFor(() => expect(rows()).toHaveLength(world.entries.length));
  return { world, onclose };
}

/** Elapsed time of the fixture entries. */
const ELAPSED_US = 1_234_567;

/** A number with en separators (`.` decimal and/or `,` thousands). */
const EN_NUMBER = /\d(?:\d|,\d{3})*\.\d+|\d{1,3}(?:,\d{3})+(?:\.\d+)?/;
/** A number with vi separators (`,` decimal and/or `.` thousands). */
const VI_NUMBER = /\d(?:\d|\.\d{3})*,\d+|\d{1,3}(?:\.\d{3})+(?:,\d+)?/;

beforeEach(() => {
  setLang('en');
  clipboard.writeText.mockClear();
  Object.defineProperty(navigator, 'clipboard', { value: clipboard, configurable: true });
  toasts.clear();
});

afterEach(() => {
  cleanup();
  consoleStore.close();
  consoleStore.setFilter({ query: '', outcome: null, level: null });
  setLang('en');
});

// Clicking `console-toggle` belongs to the mounted App (T20, D56); here: store + mounted panel.
describe('AC-21.a opening and region', () => {
  it('ac21_a_open_reads_the_console_and_the_mounted_panel_lists_it_close_marks_it_closed', async () => {
    engine();
    expect(consoleStore.isOpen).toBe(false);
    await consoleStore.open();
    expect(consoleStore.isOpen).toBe(true);
    expect(calls('console_list').length).toBeGreaterThan(0);
    render(ConsolePanel, { props: { onclose: vi.fn() } });
    await waitFor(() => expect(one('console-panel')).not.toBeNull());
    await waitFor(() => expect(rows()).toHaveLength(3));
    consoleStore.close();
    expect(consoleStore.isOpen).toBe(false);
  });

  it('ac21_a_the_panel_is_a_region_with_a_translated_label', async () => {
    await openPanel();
    const panel = one('console-panel')!;
    expect(panel.getAttribute('role')).toBe('region');
    const en = (panel.getAttribute('aria-label') ?? '').trim();
    expect(en).not.toBe('');
    setLang('vi');
    await waitFor(() => expect((panel.getAttribute('aria-label') ?? '').trim()).not.toBe(en));
    expect((panel.getAttribute('aria-label') ?? '').trim()).not.toBe('');
  });
});

describe('AC-21.b rows', () => {
  it('ac21_b_one_row_per_entry_with_method_url_textual_outcome_and_intl_duration', async () => {
    await openPanel();
    expect(rowIds()).toEqual([WARNED, FAILED, OK]);
    const ok = rowOf(OK);
    expect(ok.textContent).toContain('GET');
    expect(ok.textContent).toContain('https://api.x/users');
    const enDuration = (ok.textContent ?? '').match(EN_NUMBER)?.[0];
    expect(enDuration).toBeDefined();
    const failed = rowOf(FAILED);
    expect(failed.textContent).toContain('POST');
    expect(failed.textContent).toContain('https://api.x/login');
    // A word for the outcome, not only numbers/symbols.
    const words = (failed.textContent ?? '').replace(/POST|https:\/\/api\.x\/login|Đăng nhập|[\d\s.,:/()-]/g, '');
    expect(words.length).toBeGreaterThan(0);
    expect(failed.textContent).not.toBe(ok.textContent);

    setLang('vi');
    await waitFor(() => expect((rowOf(OK).textContent ?? '').match(VI_NUMBER)?.[0]).toBeDefined());
    expect((rowOf(OK).textContent ?? '').match(VI_NUMBER)?.[0]).not.toBe(enDuration);
  });
});

describe('AC-21.c filters and count', () => {
  it('ac21_c_query_is_sent_to_the_console_and_matches_case_insensitively_with_a_shown_of_total_count', async () => {
    await openPanel();
    await fireEvent.input(one('console-filter')!, { target: { value: 'HTTP.CONNECT' } });
    await waitFor(() =>
      expect(calls('console_list')).toContainEqual({ filter: { query: 'HTTP.CONNECT', outcome: null, level: null } }),
    );
    await waitFor(() => expect(rowIds()).toEqual([FAILED]));
    const count = one('console-count')!.textContent ?? '';
    expect(count).toMatch(/(^|\D)1(\D|$)/);
    expect(count).toMatch(/(^|\D)3(\D|$)/);
  });

  it('ac21_c_outcome_and_level_selects_offer_every_value_and_pass_it_to_console_list', async () => {
    await openPanel();
    const outcome = one('console-outcome') as HTMLSelectElement;
    const level = one('console-level') as HTMLSelectElement;
    const outcomes = ['completed', 'failed', 'cancelled', 'running'];
    const levels = ['error', 'warn', 'info'];
    expect(Array.from(outcome.options).map((o) => o.value)).toEqual(expect.arrayContaining(outcomes));
    expect(Array.from(level.options).map((o) => o.value)).toEqual(expect.arrayContaining(levels));
    const filters = () => calls('console_list').map((c) => (c as { filter: Record<string, unknown> }).filter);

    for (const value of outcomes) {
      await fireEvent.change(outcome, { target: { value } });
      await waitFor(() => expect(filters().some((f) => f.outcome === value)).toBe(true));
    }
    for (const value of levels) {
      await fireEvent.change(level, { target: { value } });
      await waitFor(() => expect(filters().some((f) => f.level === value)).toBe(true));
    }
  });
});

describe('AC-21.d detail', () => {
  it('ac21_d_click_loads_the_redacted_detail_with_headers_preview_translated_warning_and_truncation', async () => {
    await openPanel();
    await fireEvent.click(rowOf(WARNED));
    await waitFor(() => expect(calls('console_get')).toContainEqual({ id: WARNED }));
    await waitFor(() => expect(one('console-detail')).not.toBeNull());
    const detail = one('console-detail')!;
    await waitFor(() => expect(detail.textContent).toContain('***'));
    expect(detail.textContent).toContain('Authorization');
    expect(detail.textContent).toContain('Content-Type');
    expect(one('console-response-preview', detail)?.textContent).toContain('"name": "a"');
    expect(one('console-warning', detail)?.textContent).toContain(tCode('request.path_param_empty', { name: 'id' }));
    expect(one('console-truncated', detail)).not.toBeNull();
  });

  it('ac21_d_enter_on_a_row_loads_it_and_an_untruncated_entry_shows_no_truncation_mark', async () => {
    await openPanel();
    rowOf(OK).focus();
    await fireEvent.keyDown(rowOf(OK), { key: 'Enter' });
    await waitFor(() => expect(calls('console_get')).toContainEqual({ id: OK }));
    await waitFor(() => expect(one('console-response-preview')).not.toBeNull());
    expect(one('console-truncated')).toBeNull();
  });
});

// `console_clear` returns the new revision and the store adopts it (D56).
describe('AC-21.e clear and copy', () => {
  it('ac21_e_clear_calls_console_clear_and_every_row_disappears', async () => {
    await openPanel();
    await fireEvent.click(one('console-clear')!);
    await waitFor(() => expect(calls('console_clear')).toHaveLength(1));
    await waitFor(() => expect(rows()).toHaveLength(0));
  });

  it('ac21_e_copy_writes_the_selected_entry_and_copy_filtered_the_listed_ids_in_order', async () => {
    await openPanel({}, (ids) => `copied:${ids.join(',')}`);
    await fireEvent.click(rowOf(FAILED));
    await fireEvent.click(one('console-copy')!);
    await waitFor(() => expect(calls('console_copy')).toContainEqual({ ids: [FAILED] }));
    await waitFor(() => expect(clipboard.writeText).toHaveBeenLastCalledWith(`copied:${FAILED}`));

    await fireEvent.click(one('console-copy-filtered')!);
    await waitFor(() => expect(calls('console_copy')).toContainEqual({ ids: [WARNED, FAILED, OK] }));
    await waitFor(() => expect(clipboard.writeText).toHaveBeenLastCalledWith(`copied:${WARNED},${FAILED},${OK}`));
  });
});

// `aria-selected="true"` marks the selected row (D56).
describe('AC-21.f keyboard', () => {
  it('ac21_f_arrow_keys_move_the_selected_row', async () => {
    await openPanel();
    await fireEvent.click(rows()[0]);
    await waitFor(() => expect(selectedIndex()).toBe(0));
    await fireEvent.keyDown(rows()[0], { key: 'ArrowDown' });
    await waitFor(() => expect(selectedIndex()).toBe(1));
    await fireEvent.keyDown(rows()[1], { key: 'ArrowUp' });
    await waitFor(() => expect(selectedIndex()).toBe(0));
  });

  it('ac21_f_escape_closes_and_returns_focus_to_the_console_toggle_that_opened_it', async () => {
    // The toggle itself is App's; a fixture button with its testid stands in as the opener.
    const toggle = document.createElement('button');
    toggle.dataset.testid = 'console-toggle';
    toggle.textContent = 'console';
    document.body.appendChild(toggle);
    toggle.focus();
    try {
      const { onclose } = await openPanel();
      rows()[0].focus();
      await fireEvent.keyDown(rows()[0], { key: 'Escape' });
      expect(onclose).toHaveBeenCalled();
      await waitFor(() => expect(document.activeElement).toBe(one('console-toggle')));
    } finally {
      toggle.remove();
    }
  });
});

describe('AC-21.h evicted and empty', () => {
  it('ac21_h_evicted_count_is_shown', async () => {
    await openPanel({ evicted: 44 });
    await waitFor(() => expect(one('console-evicted')?.textContent).toContain('44'));
  });

  it('ac21_h_no_entries_shows_the_empty_state', async () => {
    await openPanel({ entries: [] });
    await waitFor(() => expect(one('console-empty')).not.toBeNull());
    expect(one('console-evicted')).toBeNull();
  });
});

describe('AC-21.i announcements', () => {
  it('ac21_i_a_new_entry_updates_the_polite_live_region_with_a_count_and_nothing_is_assertive', async () => {
    const { world } = await openPanel();
    const live = one('console-live')!;
    expect(live.getAttribute('aria-live')).toBe('polite');
    const before = live.textContent;
    world.entries = [entry('01HXCONSOLENW000000000000009'), ...world.entries];
    world.revision += 1;
    await emitEvent('console://changed', { revision: world.revision });
    await waitFor(() => expect(rows()).toHaveLength(4));
    await waitFor(() => expect(live.textContent).not.toBe(before));
    expect(live.textContent).toMatch(/\d/);
    expect(document.querySelector('[aria-live="assertive"]')).toBeNull();
  });
});

describe('AC-21.j limits and language', () => {
  it('ac21_j_console_limit_on_copy_shows_an_error_toast', async () => {
    await openPanel({}, () => {
      throw { code: 'engine.console_limit', message: 'too big', detail: { limit: '1048576' } };
    });
    await fireEvent.click(one('console-copy-filtered')!);
    await waitFor(() =>
      expect(get(toasts).some((t) => t.kind === 'error' && t.error.code === 'engine.console_limit')).toBe(true),
    );
    expect(clipboard.writeText).not.toHaveBeenCalled();
  });

  it('ac21_j_switching_to_vietnamese_relabels_but_keeps_request_names_and_urls', async () => {
    await openPanel();
    const label = one('console-panel')!.getAttribute('aria-label');
    setLang('vi');
    await waitFor(() => expect(one('console-panel')!.getAttribute('aria-label')).not.toBe(label));
    expect(rowOf(FAILED).textContent).toContain('Đăng nhập');
    expect(rowOf(FAILED).textContent).toContain('https://api.x/login');
  });
});

describe('AC-21.g refresh', () => {
  it('ac21_g_a_burst_of_changes_while_the_panel_is_open_reloads_once', async () => {
    const { world } = await openPanel();
    await settle();
    const before = calls('console_list').length;
    for (let r = 4; r <= 8; r++) {
      world.revision = r;
      void emitEvent('console://changed', { revision: r });
    }
    await settle(150);
    expect(calls('console_list').length).toBe(before + 1);
  });
});
