// Per-window UI session: UI-generated tab ids, window-targeted listeners, the window bootstrap,
// detaching / opening tabs in new windows, the window close flow and example views.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { mockWindows } from '@tauri-apps/api/mocks';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, emitEvent, listenerTargets, mockCommands, setWindowLabel } from '../test/ipc-mock';
import ConfirmDialog from './components/common/ConfirmDialog.svelte';
import { holdEdits } from './components/editor/pending';
import { DETACH_THRESHOLD_PX, bootstrapWindow, detachTab, ipc, isOutside, listenWindow, newTabId, openInNewWindow } from './ipc';
import { responses } from './stores/responses';
import { tabs, type Tab } from './stores/tabs';
import { workspace } from './stores/workspace';

type Json = any;

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const REQ_A = '01HXWINDOWR0000000000000RA';
const REQ_B = '01HXWINDOWR0000000000000RB';
const REQ_C = '01HXWINDOWR0000000000000RC';
const EXAMPLE = '01HXWINDOWE0000000000000E1';
const OTHER = 'workspace-01HXWINDOWW0000000000000W2';

/** Commands in call order (event-plugin traffic excluded), reset by `mock`. */
let order: string[] = [];

function arg(a: Json, snake: string): Json {
  const camel = snake.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
  return a?.[snake] ?? a?.[camel];
}

function last(cmd: string): Json {
  const all = calls(cmd as never) as Json[];
  return all[all.length - 1];
}

function count(cmd: string): number {
  return calls(cmd as never).length;
}

function tree(): Json {
  const leaf = (id: string, name: string) => ({
    id,
    kind: 'Request',
    name,
    method: 'GET',
    url: 'https://api.x',
    children: [],
  });
  return {
    root: '/w',
    name: 'W',
    read_only: false,
    nodes: [
      {
        id: '01HXWINDOWC0000000000000C1',
        kind: 'Collection',
        name: 'C',
        method: null,
        url: null,
        children: [leaf(REQ_A, 'A'), leaf(REQ_B, 'B'), leaf(REQ_C, 'C')],
      },
    ],
  };
}

function settingsSnapshot(): Json {
  return {
    settings: {
      language: 'en',
      theme: 'Light',
      editor_font: null,
      editor_font_size: 13,
      ui_zoom_pct: 100,
      layout: {
        orientation: 'Vertical',
        sidebar_visible: true,
        sidebar_px: 260,
        split_ratio: 0.5,
      },
      defaults: {},
      ca_cert_path: null,
      display_limit_bytes: 2097152,
      allow_outside_workspace: false,
      recent_workspaces: ['/w'],
    },
    revision: 0,
  };
}

function view(patch: Json = {}): Json {
  return {
    snapshot_id: '01HXWINDOWS0000000000000S1',
    previous_snapshot_id: null,
    source: { type: 'live' },
    status: 200,
    reason: 'OK',
    version: 'HTTP/1.1',
    url: 'https://api.x',
    headers: [],
    cookies: [],
    size: { headers: 0, wire: 2, body: 2 },
    timing: null,
    redirects: [],
    tls: null,
    sent: null,
    warnings: [],
    body: {
      kind: 'Text',
      mime: 'application/json',
      charset: 'utf-8',
      truncated: false,
      spilled: false,
      len: 2,
    },
    ...patch,
  };
}

function bootstrap(patch: Json = {}): Json {
  return {
    label: 'main',
    window_key: 'main',
    workspace: null,
    tabs: [],
    active_tab: null,
    secondary_tab: null,
    settings: settingsSnapshot(),
    transfer_id: null,
    ...patch,
  };
}

function mock(label: string, handlers: Record<string, (a: Json) => unknown> = {}) {
  order = [];
  const all: Record<string, (a: Json) => unknown> = {
    window_bootstrap: () => bootstrap({ label }),
    window_ready: () => null,
    window_close: () => null,
    window_open: () => ({ label: OTHER, transfer_id: null }),
    window_detach: () => ({
      label: OTHER,
      transfer_id: '01HXWINDOWT0000000000000T1',
    }),
    settings_get: () => settingsSnapshot(),
    workspace_open: () => ({ tree: tree(), warnings: [] }),
    workspace_tree: () => tree(),
    workspace_local_get: () => ({ tabs: [], focused_pane: 'primary' }),
    workspace_local_set: () => null,
    workspace_dirty: () => [],
    request_edit: () => null,
    request_send: () => null,
    request_discard: () => ({ request: null, dirty: false, conflict: null }),
    request_save: () => ({ request: null, dirty: false, conflict: null }),
    response_close: () => null,
    example_open: () => view({ source: { type: 'example', example_id: EXAMPLE } }),
    ...handlers,
  };
  const recorded: Record<string, (a: Json) => unknown> = {};
  for (const [cmd, h] of Object.entries(all)) {
    recorded[cmd] = (a) => {
      order.push(cmd);
      return h(a);
    };
  }
  mockCommands(recorded as never);
  mockWindows(label);
  setWindowLabel(label);
}

function tab(id: string, requestId: string, patch: Partial<Tab> = {}): Tab {
  return {
    id,
    requestId,
    preview: false,
    pinned: false,
    dirty: false,
    revision: 0,
    ...patch,
  } as Tab;
}

/** Lets queued promise callbacks and event deliveries run. */
async function settle(ms = 20) {
  await new Promise((r) => setTimeout(r, ms));
}

/** True when `entry` is `value` or holds it (deep-equal) in one of its properties, at any depth. */
function holds(entry: unknown, value: unknown): boolean {
  if (JSON.stringify(entry) === JSON.stringify(value)) return true;
  if (entry && typeof entry === 'object') return Object.values(entry).some((v) => holds(v, value));
  return false;
}

beforeEach(() => {
  mock('main');
  tabs.restore([], null);
  responses.reset();
});

afterEach(() => {
  cleanup();
  tabs.restore([], null);
  responses.reset();
});

describe('tab ids (AC-27.a)', () => {
  it('ac27_a_tab_ids_are_unique_uuids_generated_by_the_ui', () => {
    const ids = Array.from({ length: 200 }, () => newTabId());
    for (const id of ids) expect(id).toMatch(UUID);
    expect(new Set(ids).size).toBe(ids.length);
    expect(ids).not.toContain(REQ_A);
  });

  it('ac27_a_opening_the_same_request_in_two_windows_gives_two_different_tab_ids', async () => {
    const first = newTabId();
    mock(OTHER);
    const second = newTabId();
    expect(first).not.toBe(second);
  });
});

describe('event targets (AC-27.h)', () => {
  it('ac27_h_listen_window_registers_for_the_current_window_and_listen_for_any', async () => {
    mock(OTHER);
    await listenWindow('workspace://changed', () => {});
    await ipc.listen('settings://changed', () => {});
    await ipc.listen('console://changed', () => {});
    expect(listenerTargets('workspace://changed')).toEqual([{ kind: 'WebviewWindow', label: OTHER }]);
    expect(listenerTargets('settings://changed')).toEqual([{ kind: 'Any' }]);
    expect(listenerTargets('console://changed')).toEqual([{ kind: 'Any' }]);
  });

  it('ac27_h_an_event_aimed_at_another_window_does_not_reach_this_window_listener', async () => {
    const heard: unknown[] = [];
    const global: unknown[] = [];
    await listenWindow<number>('workspace://changed', (p) => heard.push(p));
    await ipc.listen<number>('workspace://changed', (p) => global.push(p));

    await emitEvent('workspace://changed', 1, OTHER);
    await settle();
    expect(heard).toEqual([]);
    expect(global).toEqual([1]);

    await emitEvent('workspace://changed', 2, 'main');
    await settle();
    expect(heard).toEqual([2]);
    expect(global).toEqual([1, 2]);
  });

  it('ac27_h_unlisten_stops_a_window_listener', async () => {
    const heard: unknown[] = [];
    const stop = await listenWindow<number>('window://detached', (p) => heard.push(p));
    stop();
    await emitEvent('window://detached', 1, 'main');
    await settle();
    expect(heard).toEqual([]);
  });

  it('ac27_h_window_events_of_the_session_and_responses_are_heard_on_the_current_window', async () => {
    const here = { kind: 'WebviewWindow', label: 'main' };
    await bootstrapWindow();
    await workspace.open('/w');
    const tabId = newTabId();
    tabs.restore([tab(tabId, REQ_A)], tabId);
    await responses.send(tabId, REQ_A);
    for (const name of [`response://${tabId}`, 'workspace://changed', 'window://detached', 'window://close-requested']) {
      await waitFor(() => expect(listenerTargets(name), name).toContainEqual(here));
      expect(
        listenerTargets(name).every((t) => t.kind === 'WebviewWindow' && t.label === 'main'),
        name,
      ).toBe(true);
    }
  });

  it('ac27_h_a_close_request_for_another_window_does_not_run_the_close_handler', async () => {
    await bootstrapWindow();
    await emitEvent('window://close-requested', [], OTHER);
    await settle(50);
    expect(count('window_close')).toBe(0);

    await emitEvent('window://close-requested', [], 'main');
    await waitFor(() => expect(count('window_close')).toBe(1));
  });
});

describe('window bootstrap (AC-26.g)', () => {
  it('ac26_g_bootstrap_window_returns_the_window_bootstrap', async () => {
    const boot = bootstrap({
      label: OTHER,
      window_key: 'w-2',
      workspace: '/other',
    });
    mock(OTHER, { window_bootstrap: () => boot });
    expect(await bootstrapWindow()).toEqual(boot);
    expect(count('window_bootstrap')).toBe(1);
  });

  it('ac26_g_a_window_booted_onto_a_workspace_skips_the_recent_one_and_opens_its_bootstrap_tabs', async () => {
    mock(OTHER, {
      window_bootstrap: () =>
        bootstrap({
          label: OTHER,
          window_key: 'w-2',
          workspace: '/other',
          tabs: [{ tab_id: 'tab-b', request_id: REQ_B, pinned: true }],
          active_tab: 'tab-b',
        }),
    });
    await workspace.bootstrap();
    await waitFor(() => expect(get(tabs).items.map((t) => [t.id, t.requestId])).toEqual([['tab-b', REQ_B]]));
    expect(get(tabs).active).toBe('tab-b');
    expect((calls('workspace_open') as Json[]).filter((c) => c.path === '/w')).toEqual([]);
  });

  it('ac29_e_a_window_saves_the_tabs_it_was_opened_with_at_once', async () => {
    const opened = { tab_id: 'tab-b', request_id: REQ_B, pinned: false };
    mock(OTHER, {
      window_bootstrap: () =>
        bootstrap({ label: OTHER, window_key: 'w-2', workspace: '/other', tabs: [opened], active_tab: 'tab-b' }),
    });
    await workspace.bootstrap();
    await waitFor(() => expect(count('workspace_local_set')).toBe(1));
    expect(arg(last('workspace_local_set'), 'state')).toMatchObject({ tabs: [opened], active_tab: 'tab-b' });
  });

  it('a window reopening its own saved tabs does not save them again', async () => {
    const saved = { tabs: [{ tab_id: 'tab-a', request_id: REQ_A, pinned: false }], active_tab: 'tab-a', focused_pane: 'primary' };
    mock('main', { workspace_local_get: () => saved });
    await workspace.open('/w');
    await waitFor(() => expect(get(tabs).items.map((t) => t.id)).toEqual(['tab-a']));
    expect(count('workspace_local_set')).toBe(0);
  });

  it('a window opened onto a workspace with no saved and no bootstrap tabs saves nothing', async () => {
    mock(OTHER, {
      window_bootstrap: () => bootstrap({ label: OTHER, window_key: 'w-2', workspace: '/other' }),
    });
    await workspace.bootstrap();
    await waitFor(() => expect(count('workspace_dirty')).toBe(1));
    await new Promise((r) => setTimeout(r, 0));
    expect(count('workspace_local_set')).toBe(0);
  });

  it('ac28_b_a_window_booted_with_a_transfer_takes_over_the_tab_and_its_response', async () => {
    const TRANSFER = '01HXWINDOWT0000000000000T1';
    const shown = view({ snapshot_id: '01HXWINDOWS0000000000000S1' });
    mock(OTHER, {
      window_bootstrap: () => bootstrap({ label: OTHER, window_key: 'w-2', workspace: '/w', transfer_id: TRANSFER }),
      window_ready: () => ({ tab: { tab_id: 'tab-moved', request_id: REQ_A, pinned: false }, response: shown }),
    });
    await workspace.bootstrap();
    expect(count('window_ready')).toBe(1);
    expect(arg(last('window_ready'), 'transfer_id')).toBe(TRANSFER);
    expect(order.indexOf('window_ready')).toBeGreaterThan(order.indexOf('workspace_local_get'));
    expect(get(tabs).items.map((t) => [t.id, t.requestId])).toEqual([['tab-moved', REQ_A]]);
    expect(get(tabs).active).toBe('tab-moved');
    expect(get(responses)['tab-moved']).toEqual({ state: 'completed', view: shown });
  });
});

describe('panes in the window local state (AC-10.h)', () => {
  it('ac10_h_secondary_tab_and_focused_pane_are_restored_and_saved_with_the_window_local_state', async () => {
    const saved = {
      tabs: [
        { tab_id: 'tab-a', request_id: REQ_A, pinned: false },
        { tab_id: 'tab-b', request_id: REQ_B, pinned: false },
        { tab_id: 'tab-c', request_id: REQ_C, pinned: false },
      ],
      active_tab: 'tab-a',
      secondary_tab: 'tab-b',
      focused_pane: 'secondary',
    };
    mock('main', { workspace_local_get: () => saved });
    await workspace.open('/w');
    await waitFor(() => expect(get(tabs).items.map((t) => t.id)).toEqual(['tab-a', 'tab-b', 'tab-c']));

    // An unrelated change (another tab becomes active in the primary pane) triggers a save.
    tabs.activate('tab-c');
    await waitFor(() => expect(count('workspace_local_set')).toBeGreaterThan(0));
    const state = arg(last('workspace_local_set'), 'state');
    expect(state).toMatchObject({
      secondary_tab: 'tab-b',
      focused_pane: 'secondary',
    });
    expect(state.tabs).toEqual(saved.tabs);
  });
});

describe('moving tabs to other windows (AC-28.e, AC-28.f, AC-28.h)', () => {
  it('ac28_e_detach_hands_the_pending_edit_to_the_engine_before_window_detach', async () => {
    const release = holdEdits(() =>
      ipc.call('request_edit', {
        id: REQ_A,
        edit: { Url: 'https://api.x/?p=9' },
      }),
    );
    try {
      await detachTab('tab-a');
    } finally {
      release();
    }
    expect(arg(last('window_detach'), 'tab_id')).toBe('tab-a');
    expect(order.indexOf('request_edit')).toBeGreaterThanOrEqual(0);
    expect(order.indexOf('request_edit')).toBeLessThan(order.indexOf('window_detach'));
  });

  it('ac28_b_detach_waits_for_the_tab_list_save_so_the_pin_travels', async () => {
    let landed = false;
    mock('main', {
      workspace_local_set: () =>
        new Promise((resolve) =>
          setTimeout(() => {
            landed = true;
            resolve(null);
          }, 50),
        ),
      window_detach: () => {
        order.push(landed ? 'saved' : 'unsaved');
        return { label: OTHER, transfer_id: '01HXWINDOWT0000000000000T1' };
      },
    });
    await workspace.open('/w');
    tabs.restore([tab('tab-a', REQ_A)], 'tab-a');
    tabs.restore([tab('tab-a', REQ_A, { pinned: true })], 'tab-a');
    await detachTab('tab-a');
    expect(order).toContain('saved');
    expect(arg(last('workspace_local_set'), 'state').tabs[0].pinned).toBe(true);
  });

  it('ac28_h_open_in_new_window_asks_for_a_request_window_and_keeps_the_tab', async () => {
    tabs.restore([tab('tab-a', REQ_A)], 'tab-a');
    await openInNewWindow({ type: 'request', request_id: REQ_A });
    expect(count('window_open')).toBe(1);
    expect(last('window_open').target).toEqual({
      type: 'request',
      request_id: REQ_A,
    });
    expect(get(tabs).items.map((t) => t.id)).toEqual(['tab-a']);
  });

  it('ac28_f_is_outside_and_the_drag_threshold', () => {
    const rect = { left: 0, top: 0, right: 800, bottom: 600 };
    expect(DETACH_THRESHOLD_PX).toBe(24);
    expect(isOutside({ x: 400, y: 300 }, rect)).toBe(false);
    expect(isOutside({ x: 0, y: 0 }, rect)).toBe(false);
    expect(isOutside({ x: 799, y: 599 }, rect)).toBe(false);
    expect(isOutside({ x: 900, y: 300 }, rect)).toBe(true);
    expect(isOutside({ x: -10, y: 300 }, rect)).toBe(true);
    expect(isOutside({ x: 400, y: -50 }, rect)).toBe(true);
    expect(isOutside({ x: 400, y: 700 }, rect)).toBe(true);
  });

  it('a tab the target window took leaves without closing its response', async () => {
    await bootstrapWindow();
    tabs.restore([tab('tab-a', REQ_A), tab('tab-b', REQ_B)], 'tab-a');
    await responses.send('tab-a', REQ_A);
    await emitEvent('response://tab-a', { Completed: view() });
    await waitFor(() => expect(holds(get(responses)['tab-a'], view())).toBe(true));

    await emitEvent('window://detached', { tab_id: 'tab-a' }, 'main');
    await waitFor(() => expect(get(tabs).items.map((t) => t.id)).toEqual(['tab-b']));
    await settle();
    expect(count('response_close')).toBe(0);
  });
});

// D52: Rust sends `close-requested` with the unsaved requests no other window shows (or closes at once);
// the UI asks only about those: cancel → stay, discard → `window_close`.
describe('closing a window (AC-29.e)', () => {
  it('ac29_e_a_window_with_a_dirty_tab_asks_before_window_close', async () => {
    render(ConfirmDialog);
    await bootstrapWindow();
    tabs.restore([tab('tab-a', REQ_A, { dirty: true }), tab('tab-b', REQ_B)], 'tab-b');

    await emitEvent('window://close-requested', [REQ_A], 'main');
    await screen.findByTestId('confirm-dialog');
    expect(count('window_close')).toBe(0);

    await fireEvent.click(screen.getByTestId('confirm-discard'));
    await waitFor(() => expect(count('window_close')).toBe(1));
  });

  it('ac29_e_cancelling_the_question_keeps_the_window_open', async () => {
    render(ConfirmDialog);
    await bootstrapWindow();
    tabs.restore([tab('tab-a', REQ_A, { dirty: true })], 'tab-a');

    await emitEvent('window://close-requested', [REQ_A], 'main');
    await fireEvent.click(await screen.findByTestId('confirm-cancel'));
    await settle(50);
    expect(count('window_close')).toBe(0);
  });

  it('ac29_e_a_dirty_request_another_window_shows_is_neither_asked_about_nor_discarded', async () => {
    render(ConfirmDialog);
    await bootstrapWindow();
    tabs.restore([tab('tab-a', REQ_A, { dirty: true })], 'tab-a');

    await emitEvent('window://close-requested', [], 'main');
    await waitFor(() => expect(count('window_close')).toBe(1));
    expect(screen.queryByTestId('confirm-dialog')).toBeNull();
    expect(count('request_discard')).toBe(0);
  });

  it('ac29_e_only_the_requests_no_other_window_shows_are_asked_about_and_discarded', async () => {
    render(ConfirmDialog);
    await bootstrapWindow();
    tabs.restore([tab('tab-a', REQ_A, { dirty: true }), tab('tab-b', REQ_B, { dirty: true })], 'tab-a');

    await emitEvent('window://close-requested', [REQ_B], 'main');
    await screen.findByTestId('confirm-dialog');
    await fireEvent.click(screen.getByTestId('confirm-discard'));
    await waitFor(() => expect(count('window_close')).toBe(1));
    expect((calls('request_discard') as Json[]).map((c) => c.id)).toEqual([REQ_B]);
  });
});

describe('example views (AC-13.j)', () => {
  it('ac13_j_open_example_keys_the_view_by_a_new_tab_id_and_closing_frees_it', async () => {
    const viewId = await responses.openExample(EXAMPLE);
    expect(viewId).toMatch(UUID);
    expect(viewId).not.toBe(EXAMPLE);
    const call = last('example_open');
    expect(arg(call, 'view_id')).toBe(viewId);
    expect(call.id).toBe(EXAMPLE);
    expect(holds(get(responses)[viewId], view({ source: { type: 'example', example_id: EXAMPLE } }))).toBe(true);

    await responses.close(viewId);
    expect(arg(last('response_close'), 'tab_id')).toBe(viewId);
    expect(get(responses)[viewId]).toBeUndefined();
  });

  it('ac13_j_each_opened_example_gets_its_own_view_id', async () => {
    const a = await responses.openExample(EXAMPLE);
    const b = await responses.openExample(EXAMPLE);
    expect(a).not.toBe(b);
  });
});
