// Mock store (AC-26): `loadMocks` joins the saved mocks with their live state and seeds the traffic of
// the running ones; `mock://traffic` / `mock://changed` keep it current through `listenWindow`; a failed
// load is only logged. Plus the bar actions: toggle, knobs debounce, errors on the spec's bar.

import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, emitEvent, listenerTargets, mockCommands } from '../../test/ipc-mock';
import type { MockHit, MockInfo, SavedMock } from '../bindings';
import { notify } from './notify';
import {
  barErrors,
  deleteMock,
  followMocks,
  loadMocks,
  mockFor,
  mocks,
  resetMocks,
  setKnobs,
  stopMock,
  toggleMock,
  traffic,
} from './mock';

type Json = any;

const knobs = { latency_ms: 0, error_rate: null };

function saved(id: string, path: string): SavedMock {
  return { id, workspace_id: 'ws', root: '/w', name: `${id} mock`, source: { type: 'spec', path }, port: 4010, knobs, seed: null };
}

function info(id: string, running: boolean, patch: Partial<MockInfo> = {}): MockInfo {
  return {
    id,
    name: `${id} mock`,
    source: { type: 'spec', path: `specs/${id}.yaml` },
    port: running ? 4011 : 4010,
    url: `http://127.0.0.1:${running ? 4011 : 4010}`,
    running,
    knobs,
    operations: running ? 5 : 0,
    examples: 0,
    error: null,
    warnings: [],
    ...patch,
  } as MockInfo;
}

function hit(mock: string, seq: number): MockHit {
  return { mock, seq, at_ms: seq, method: 'GET', path: '/v1/users', status: 200, ms: 1, source: { kind: 'generated' }, operation: null };
}

const USERS = saved('users', 'specs/users.yaml');
const PETS = saved('pets', 'specs/pets.yaml');

function engine(handlers: Record<string, (a: Json) => unknown> = {}) {
  mockCommands({
    mock_server_list: () => [USERS, PETS],
    mock_list: () => [info('users', true), info('pets', false)],
    mock_traffic: (a: Json) => (a.id === 'users' ? [1, 2, 3, 4].map((s) => hit('users', s)) : []),
    ...handlers,
  } as Json);
}

const seqs = (id: string) => get(traffic).get(id)?.map((h) => h.seq);
const row = (id: string) => get(mocks).find((r) => r.saved.id === id);

let stops: (() => void)[] = [];

beforeEach(() => {
  resetMocks();
  notify.clear();
  engine();
});

afterEach(() => {
  for (const stop of stops.splice(0)) stop();
  vi.useRealTimers();
  vi.restoreAllMocks();
  notify.clear();
});

async function follow() {
  stops.push(await followMocks());
}

describe('mock store', () => {
  it('ac26_a_load_lists_saved_and_live_mocks_then_traffic_of_running_ones_only', async () => {
    await loadMocks();
    expect(calls('mock_server_list')).toHaveLength(1);
    expect(calls('mock_list')).toHaveLength(1);
    expect(calls('mock_traffic')).toEqual([{ id: 'users' }]);
  });

  it('ac26_b_rows_join_by_id_and_a_stopped_mock_has_no_info', async () => {
    await loadMocks();
    expect(get(mocks).map((r) => r.saved.id)).toEqual(['users', 'pets']);
    expect(row('users')?.info).toMatchObject({ id: 'users', running: true, port: 4011 });
    expect(row('pets')?.info).toBeNull();
    expect(get(mockFor('specs/pets.yaml'))?.saved.id).toBe('pets');
    expect(get(mockFor('specs/none.yaml'))).toBeNull();
    expect(get(mockFor(null))).toBeNull();
  });

  it('ac26_c_seed_and_events_overlap_keep_last_five_oldest_first_once_per_seq', async () => {
    await follow();
    await loadMocks();
    for (const s of [4, 5, 6]) await emitEvent('mock://traffic', hit('users', s));
    expect(seqs('users')).toEqual([2, 3, 4, 5, 6]);
  });

  it('ac26_d_a_hit_of_another_mock_goes_to_that_mock_only', async () => {
    await follow();
    await loadMocks();
    await emitEvent('mock://traffic', hit('pets', 1));
    expect(seqs('pets')).toEqual([1]);
    expect(seqs('users')).toEqual([1, 2, 3, 4]);
  });

  it('ac26_e_changed_stopped_clears_info_and_traffic_restart_counts_from_one', async () => {
    await follow();
    await loadMocks();
    await emitEvent('mock://traffic', hit('users', 5));
    await emitEvent('mock://changed', info('users', false));
    expect(row('users')?.info).toBeNull();
    expect(get(traffic).has('users')).toBe(false);
    await emitEvent('mock://changed', info('users', true, { port: 4020 }));
    expect(row('users')?.info).toMatchObject({ running: true, port: 4020 });
    await emitEvent('mock://traffic', hit('users', 1));
    expect(seqs('users')).toEqual([1]);
  });

  it('ac26_f_follow_listens_on_this_window_and_the_stop_removes_both', async () => {
    const stop = await followMocks();
    for (const e of ['mock://traffic', 'mock://changed']) {
      expect(listenerTargets(e)).toHaveLength(1);
      expect(listenerTargets(e)[0].kind).not.toBe('Any');
    }
    stop();
    await Promise.resolve();
    expect(listenerTargets('mock://traffic')).toHaveLength(0);
    expect(listenerTargets('mock://changed')).toHaveLength(0);
  });

  it('ac26_g_failed_load_logs_keeps_empty_and_does_not_notify', async () => {
    await loadMocks();
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    engine({
      mock_server_list: () => {
        throw { code: 'engine.internal', message: 'down', detail: {} };
      },
    });
    await expect(loadMocks()).resolves.toBeUndefined();
    expect(warn).toHaveBeenCalled();
    expect(get(mocks)).toEqual([]);
    expect(get(traffic).size).toBe(0);
    expect(get(notify.errors)).toEqual([]);
    expect(get(notify.current)).toBeNull();
  });

  it('toggle_without_a_saved_mock_creates_it_then_starts_it', async () => {
    const order: string[] = [];
    engine({
      mock_server_list: () => [],
      mock_list: () => [],
      mock_server_create: (a) => (order.push('create'), saved('docs', a.path)),
      mock_start: (a) => (order.push('start'), info(a.id, true)),
    });
    await loadMocks();
    await toggleMock('specs/docs.yaml');
    expect(order).toEqual(['create', 'start']);
    expect(calls('mock_server_create')).toEqual([{ path: 'specs/docs.yaml' }]);
    expect(get(mockFor('specs/docs.yaml'))?.info?.running).toBe(true);
  });

  it('a_double_toggle_without_a_saved_mock_creates_one_row_and_starts_once', async () => {
    let running = false;
    engine({
      mock_server_list: () => [],
      mock_list: () => [],
      mock_server_create: (a) => saved('docs', a.path),
      mock_start: (a) => {
        if (running) throw { code: 'mock.already_running', message: 'running', detail: {} };
        running = true;
        return info(a.id, true);
      },
    });
    await loadMocks();
    await Promise.all([toggleMock('specs/docs.yaml'), toggleMock('specs/docs.yaml')]);
    expect(get(mocks).map((r) => r.saved.id)).toEqual(['docs']);
    expect(calls('mock_start')).toEqual([{ id: 'docs' }]);
    expect(get(barErrors).has('specs/docs.yaml')).toBe(false);
    expect(get(notify.errors)).toEqual([]);
    expect(row('docs')?.info?.running).toBe(true);
  });

  it('toggle_of_a_running_mock_stops_it_and_drops_its_traffic', async () => {
    engine({ mock_stop: () => true });
    await loadMocks();
    await toggleMock('specs/users.yaml');
    expect(calls('mock_stop')).toEqual([{ id: 'users' }]);
    expect(row('users')?.info).toBeNull();
    expect(get(traffic).has('users')).toBe(false);
  });

  it('a_failed_toggle_sets_the_bar_error_and_an_error_card_then_success_clears_it', async () => {
    let fail = true;
    engine({
      mock_start: (a) => {
        if (fail) throw { code: 'mock.port_in_use', message: 'busy', detail: {} };
        return info(a.id, true);
      },
    });
    await loadMocks();
    await toggleMock('specs/pets.yaml');
    expect(get(barErrors).get('specs/pets.yaml')?.code).toBe('mock.port_in_use');
    expect(get(notify.errors).map((e) => e.error.code)).toEqual(['mock.port_in_use']);
    fail = false;
    await toggleMock('specs/pets.yaml');
    expect(get(barErrors).has('specs/pets.yaml')).toBe(false);
    expect(row('pets')?.info?.running).toBe(true);
  });

  it('stop_and_delete_send_the_id', async () => {
    engine({ mock_stop: () => true, mock_server_delete: () => null });
    await loadMocks();
    await stopMock('users');
    expect(calls('mock_stop')).toEqual([{ id: 'users' }]);
    await deleteMock('pets');
    expect(calls('mock_server_delete')).toEqual([{ id: 'pets' }]);
    expect(get(mocks).map((r) => r.saved.id)).toEqual(['users']);
  });

  it('set_knobs_shows_at_once_and_sends_one_update_300_ms_after_the_last_change', async () => {
    engine({ mock_update: (a) => info(a.id, true, { knobs: a.knobs }) });
    await loadMocks();
    vi.useFakeTimers();
    setKnobs('users', { latency_ms: 10, error_rate: null });
    setKnobs('users', { latency_ms: 20, error_rate: 5 });
    expect(row('users')?.saved.knobs).toEqual({ latency_ms: 20, error_rate: 5 });
    await vi.advanceTimersByTimeAsync(299);
    expect(calls('mock_update')).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(1);
    expect(calls('mock_update')).toEqual([{ id: 'users', knobs: { latency_ms: 20, error_rate: 5 } }]);
    expect(row('users')?.info?.knobs).toEqual({ latency_ms: 20, error_rate: 5 });
  });
});
