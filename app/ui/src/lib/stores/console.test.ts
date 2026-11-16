// The console store: revision-ordered refresh (subscribe, then snapshot), coalesced reloads only
// while open, filters, details, clear and copy through the engine then the clipboard.

import { waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ConsoleFilter_Serialize, ConsoleSummary_Serialize } from '../bindings';
import { calls, emitEvent, mockCommands } from '../../test/ipc-mock';
import { console as consoleStore } from './console';
import { toasts } from './toasts';

const A = '01HXCONSOLEA000000000000001';
const B = '01HXCONSOLEB000000000000002';

function summary(id: string, patch: Partial<ConsoleSummary_Serialize> = {}): ConsoleSummary_Serialize {
  return {
    id,
    request_id: '01HXREQUEST0000000000000001',
    workspace_name: 'Demo',
    request_name: 'List users',
    started_unix_ms: 1_700_000_000_000,
    method: 'GET',
    url: 'https://api.x/users',
    outcome: 'completed',
    status: 200,
    elapsed_us: 1000,
    error_code: null,
    warning_count: 0,
    truncated: false,
    ...patch,
  };
}

const NO_FILTER: ConsoleFilter_Serialize = { query: '', outcome: null, level: null };

const clipboard = { writeText: vi.fn(async (_text: string) => undefined) };

/** An engine console at `revision` holding `entries`; `onList` runs inside each `console_list`. */
function engine(opts: { revision?: number; entries?: ConsoleSummary_Serialize[]; onList?: () => void; copy?: (ids: string[]) => string } = {}) {
  const world = { revision: opts.revision ?? 5, entries: opts.entries ?? [summary(B), summary(A)] };
  mockCommands({
    console_list: () => {
      const snap = { revision: world.revision, entries: world.entries, retained_bytes: 0, evicted_count: 0 };
      opts.onList?.();
      return snap;
    },
    console_get: (a) => ({ id: a.id, outcome: world.entries.find((e) => e.id === a.id)?.outcome }),
    console_clear: () => {
      world.entries = [];
      world.revision += 1;
      return world.revision;
    },
    console_copy: (a) => (opts.copy ? opts.copy(a.ids) : JSON.stringify(a.ids)),
  });
  return world;
}

const settle = (ms = 60) => new Promise((r) => setTimeout(r, ms));
const lists = () => calls('console_list').length;

beforeEach(() => {
  clipboard.writeText.mockClear();
  Object.defineProperty(navigator, 'clipboard', { value: clipboard, configurable: true });
  toasts.clear();
});

afterEach(() => {
  consoleStore.close();
  consoleStore.setFilter(NO_FILTER);
});

describe('opening (AC-21.a)', () => {
  it('ac21_a_open_reads_the_console_and_close_marks_it_closed', async () => {
    engine();
    expect(consoleStore.isOpen).toBe(false);
    await consoleStore.open();
    expect(consoleStore.isOpen).toBe(true);
    expect(lists()).toBe(1);
    consoleStore.close();
    expect(consoleStore.isOpen).toBe(false);
  });
});

describe('revision ordering (AC-20.b, UI side)', () => {
  it('ac20_b_events_at_or_below_the_snapshot_revision_are_ignored_newer_ones_reload', async () => {
    engine({ revision: 5 });
    await consoleStore.open();
    expect(lists()).toBe(1);

    await emitEvent('console://changed', { revision: 5 });
    await emitEvent('console://changed', { revision: 3 });
    await settle();
    expect(lists()).toBe(1);

    await emitEvent('console://changed', { revision: 6 });
    await waitFor(() => expect(lists()).toBe(2));
  });

  it('ac20_b_a_change_published_while_the_snapshot_is_being_read_is_not_lost', async () => {
    // The listener must exist before `console_list` runs: a change emitted during the read, newer
    // than the snapshot it returns, triggers one more read.
    let first = true;
    const world = engine({
      revision: 5,
      onList: () => {
        if (!first) return;
        first = false;
        world.revision = 6;
        void emitEvent('console://changed', { revision: 6 });
      },
    });
    await consoleStore.open();
    await waitFor(() => expect(lists()).toBe(2));
    await settle();
    expect(lists()).toBe(2);
  });
});

describe('coalescing (AC-21.g)', () => {
  it('ac21_g_five_consecutive_changes_while_open_read_the_console_once', async () => {
    const world = engine({ revision: 3 });
    await consoleStore.open();
    await settle();
    const before = lists();
    for (let r = 4; r <= 8; r++) {
      world.revision = r;
      void emitEvent('console://changed', { revision: r });
    }
    await settle(150);
    expect(lists()).toBe(before + 1);
  });

  it('ac21_g_changes_while_closed_read_nothing', async () => {
    engine({ revision: 3 });
    await consoleStore.open();
    consoleStore.close();
    const before = lists();
    for (let r = 4; r <= 8; r++) void emitEvent('console://changed', { revision: r });
    await settle(150);
    expect(lists()).toBe(before);
  });
});

describe('filter and detail (AC-21.c, AC-21.d)', () => {
  it('ac21_c_the_filter_is_passed_to_console_list', async () => {
    engine();
    await consoleStore.open();
    const filter: ConsoleFilter_Serialize = { query: 'HTTP.CONNECT', outcome: 'failed', level: 'error' };
    consoleStore.setFilter(filter);
    await waitFor(() => expect(calls('console_list')).toContainEqual({ filter }));
  });

  it('ac21_d_select_reads_the_entry_by_id', async () => {
    engine();
    await consoleStore.open();
    await consoleStore.select(A);
    expect(calls('console_get')).toEqual([{ id: A }]);
  });

  it('ac21_d_the_selected_detail_follows_its_entry_when_it_finishes', async () => {
    const world = engine({ revision: 5, entries: [summary(A, { outcome: 'running', status: null, elapsed_us: null })] });
    await consoleStore.open();
    await consoleStore.select(A);
    expect(get(consoleStore).detail?.outcome).toBe('running');

    world.entries = [summary(A)];
    world.revision = 6;
    await emitEvent('console://changed', { revision: 6 });
    await waitFor(() => expect(get(consoleStore).detail?.outcome).toBe('completed'));
    expect(get(consoleStore).selected).toBe(A);
  });
});

describe('clear and copy (AC-21.e)', () => {
  it('ac21_e_clear_calls_console_clear_and_its_revision_supersedes_older_events', async () => {
    engine({ revision: 5 });
    await consoleStore.open();
    await consoleStore.clear();
    expect(calls('console_clear')).toHaveLength(1);
    const before = lists();
    // console_clear answered revision 6: an event at 6 is already reflected.
    await emitEvent('console://changed', { revision: 6 });
    await settle();
    expect(lists()).toBe(before);
    await emitEvent('console://changed', { revision: 7 });
    await waitFor(() => expect(lists()).toBe(before + 1));
  });

  it('ac21_e_copy_selected_sends_the_selected_id_then_writes_the_result_to_the_clipboard', async () => {
    engine({ copy: (ids) => `copied:${ids.join(',')}` });
    await consoleStore.open();
    await consoleStore.select(A);
    await consoleStore.copySelected();
    expect(calls('console_copy')).toEqual([{ ids: [A] }]);
    expect(clipboard.writeText).toHaveBeenCalledWith(`copied:${A}`);
  });

  it('ac21_e_copy_filtered_sends_the_listed_ids_in_order_then_writes_the_result', async () => {
    engine({ entries: [summary(B), summary(A)], copy: (ids) => `copied:${ids.join(',')}` });
    await consoleStore.open();
    await consoleStore.copyFiltered();
    expect(calls('console_copy')).toEqual([{ ids: [B, A] }]);
    expect(clipboard.writeText).toHaveBeenCalledWith(`copied:${B},${A}`);
  });
});

describe('copy limit (AC-21.j)', () => {
  it('ac21_j_console_limit_on_copy_shows_an_error_toast_and_writes_nothing', async () => {
    engine({
      copy: () => {
        throw { code: 'engine.console_limit', message: 'too big', detail: { limit: '1048576' } };
      },
    });
    await consoleStore.open();
    await consoleStore.copyFiltered();
    expect(clipboard.writeText).not.toHaveBeenCalled();
    const shown = get(toasts);
    expect(shown.some((t) => t.kind === 'error' && t.error.code === 'engine.console_limit')).toBe(true);
  });
});
