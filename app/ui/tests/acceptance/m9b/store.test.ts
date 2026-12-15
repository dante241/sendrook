// The mock store over mocked IPC: `loadMocks` (saved mocks joined with running ones by id, traffic seeded
// for running mocks only), `followMocks` (`mock://traffic`, `mock://changed` through `listenWindow`), at
// most 5 hits per mock, oldest first, unique by `seq`, and a failing `loadMocks` that stays quiet.
//
// | Clause  | Tests |
// | AC-26.a | ac26_a_* |
// | AC-26.b | ac26_b_* |
// | AC-26.c | ac26_c_* |
// | AC-26.d | ac26_d_* |
// | AC-26.e | ac26_e_* |
// | AC-26.f | ac26_f_* |
// | AC-26.g | ac26_g_* |

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { notify } from '../../../src/lib/stores/notify';
import { listenerTargets, mockCommands, setWindowLabel } from '../../../src/test/ipc-mock';
import { LABEL, calls, changedEvent, errorInfo, hit, mockHandlers, mockInfo, mockStore, savedMocks, seqs, trafficEvent, value, type MockStore } from './helpers';

type Handler = (args: any) => unknown;

/** Commands in the order they were invoked. */
const order: string[] = [];
let stops: Array<() => void> = [];

function world(patch: Record<string, Handler> = {}) {
  order.length = 0;
  const all: Record<string, Handler> = { ...mockHandlers(), ...patch };
  const logged: Record<string, Handler> = {};
  for (const [cmd, h] of Object.entries(all)) {
    logged[cmd] = (a) => {
      order.push(cmd);
      return h(a);
    };
  }
  setWindowLabel(LABEL);
  mockCommands(logged as never);
}

async function loaded(patch: Record<string, Handler> = {}): Promise<MockStore> {
  world(patch);
  const store = await mockStore();
  store.resetMocks();
  await store.loadMocks();
  return store;
}

async function following(store: MockStore): Promise<void> {
  stops.push(await store.followMocks());
}

beforeEach(() => {
  stops = [];
});

afterEach(async () => {
  for (const stop of stops) stop();
  (await mockStore()).resetMocks();
  vi.restoreAllMocks();
});

describe('AC-26 mock store', () => {
  it('ac26_a_load_mocks_asks_saved_then_running_then_traffic_of_running_mocks_only', async () => {
    await loaded();
    expect(order.slice(0, 2)).toEqual(['mock_server_list', 'mock_list']);
    expect(order.slice(2)).toEqual(['mock_traffic']);
    expect(calls('mock_traffic')).toEqual([{ id: 'm-users' }]);
  });

  it('ac26_b_mocks_join_saved_and_running_by_id_and_a_stopped_mock_has_no_info', async () => {
    const store = await loaded();
    const [users, pets] = savedMocks();
    expect(value(store.mocks)).toEqual([
      { saved: users, info: mockInfo() },
      { saved: pets, info: null },
    ]);
  });

  it('ac26_c_seed_and_events_overlap_without_duplicates_and_keep_the_last_five', async () => {
    const store = await loaded({ mock_traffic: ({ id }) => (id === 'm-users' ? [1, 2, 3, 4].map((s) => hit(s)) : []) });
    await following(store);
    await trafficEvent(hit(4));
    await trafficEvent(hit(5));
    await trafficEvent(hit(6));
    expect(seqs(store, 'm-users')).toEqual([2, 3, 4, 5, 6]);
  });

  it('ac26_d_a_hit_of_another_mock_goes_to_that_mocks_list_only', async () => {
    const store = await loaded({ mock_traffic: ({ id }) => (id === 'm-users' ? [1, 2, 3, 4].map((s) => hit(s)) : []) });
    await following(store);
    await trafficEvent(hit(1, { mock: 'm-pets', path: '/pets' }));
    expect(seqs(store, 'm-pets')).toEqual([1]);
    expect(seqs(store, 'm-users')).toEqual([1, 2, 3, 4]);
  });

  it('ac26_e_mock_changed_replaces_info_and_a_stop_clears_the_traffic_of_that_id', async () => {
    const store = await loaded({ mock_traffic: ({ id }) => (id === 'm-users' ? [1, 2, 3, 4].map((s) => hit(s)) : []) });
    await following(store);
    await trafficEvent(hit(5));
    expect(seqs(store, 'm-users')).toEqual([1, 2, 3, 4, 5]);

    await changedEvent(mockInfo({ running: false }));
    expect(value(store.mocks).find((r) => r.saved.id === 'm-users')?.info).toBeNull();
    expect(value(store.traffic).has('m-users')).toBe(false);

    const restarted = mockInfo({ running: true, port: 4020, url: 'http://127.0.0.1:4020' });
    await changedEvent(restarted);
    expect(value(store.mocks).find((r) => r.saved.id === 'm-users')?.info).toEqual(restarted);

    await trafficEvent(hit(1));
    expect(seqs(store, 'm-users')).toEqual([1]);
  });

  it('ac26_f_follow_mocks_listens_on_this_window_and_its_stop_removes_both_listeners', async () => {
    const store = await loaded();
    const stop = await store.followMocks();
    for (const event of ['mock://traffic', 'mock://changed']) {
      const targets = listenerTargets(event);
      expect(targets, event).toHaveLength(1);
      expect(targets[0].label, event).toBe(LABEL);
    }
    stop();
    await Promise.resolve();
    expect(listenerTargets('mock://traffic')).toEqual([]);
    expect(listenerTargets('mock://changed')).toEqual([]);
  });

  it('ac26_g_a_refused_mock_server_list_keeps_mocks_empty_without_throwing_or_notifying', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    const error = vi.spyOn(notify, 'error');
    world({
      mock_server_list: () => {
        throw errorInfo('engine.internal');
      },
    });
    const store = await mockStore();
    store.resetMocks();
    await expect(store.loadMocks()).resolves.toBeUndefined();
    expect(value(store.mocks)).toEqual([]);
    expect(error).not.toHaveBeenCalled();
    expect(warn).toHaveBeenCalled();
  });
});
