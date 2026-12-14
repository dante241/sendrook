// A request's kind decides its badge everywhere, the editor in the request pane and what Send / Cancel
// do; the HTTP editor's method and body pop-ups switch the kind.
//
// Clause → test:
//   AC-19.b badges           ac19_b_* (sidebar, tab bar, palette, history, runner)
//   AC-19.c editor by kind   ac19_c_*
//   AC-19.d send by kind     ac19_d_*
//   AC-19.e cancel by kind   ac19_e_*
//   AC-20.d HTTP pop-ups     ac20_d_* (method pop-up kinds, body pop-up GraphQL)

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  bootWorkspace,
  calls,
  callCount,
  emitEvent,
  openRequest,
  reveal,
  request,
  tabs as tabEls,
  tabRequestId,
  type Json,
} from '../../../../tests/acceptance/harness';
import { mockCommands } from '../../../test/ipc-mock';
import RunnerWindow from '../../../RunnerWindow.svelte';
import { executeCommand } from '../../commands';
import { setLang, t } from '../../i18n';
import { tabs } from '../../stores/tabs';
import { view } from '../../stores/view';
import * as fx from '../runner/runner-fixtures';

const session = vi.hoisted(() => ({
  connect: vi.fn(async () => undefined),
  disconnect: vi.fn(async () => undefined),
  send: vi.fn(async () => undefined),
  emit: vi.fn(async () => undefined),
  publish: vi.fn(async () => undefined),
  subscribe: vi.fn(async () => undefined),
  unsubscribe: vi.fn(async () => undefined),
  clearLog: vi.fn(async () => undefined),
  setSessions: (_: Record<string, unknown>) => {},
}));
vi.mock('../../stores/session', async () => {
  const { writable } = await import('svelte/store');
  const sessions = writable<Record<string, unknown>>({});
  session.setSessions = (v) => sessions.set(v);
  return {
    connect: session.connect,
    disconnect: session.disconnect,
    send: session.send,
    emit: session.emit,
    publish: session.publish,
    subscribe: session.subscribe,
    unsubscribe: session.unsubscribe,
    clearLog: session.clearLog,
    sessions: { subscribe: sessions.subscribe },
    // COUNTRIES is a query, so no request here is a subscription.
    setSubscription: () => {},
    isSubscription: async () => false,
  };
});

const id = (s: string) => `01HXRKND${s}`.padEnd(26, '0');
const PROTOCOLS = id('C1');
const COUNTRIES = id('R1');
const CHAT = id('R2');
const PRICES = id('R3');
const JSON_REQ = id('R4');

function requests(): Record<string, Json> {
  return {
    [COUNTRIES]: request(COUNTRIES, 'Countries', 'POST', '{{countriesApi}}/graphql', {
      kind: 'graphql',
      body: { type: 'graphql', query: 'query Countries { continent { name } }' },
    }),
    [CHAT]: request(CHAT, 'Chat stream', 'GET', 'ws://{{chatHost}}/ws/chat?room=ops', { kind: 'websocket' }),
    [PRICES]: request(PRICES, 'Live prices', 'GET', 'http://{{sseHost}}/sse/prices', { kind: 'sse' }),
    [JSON_REQ]: request(JSON_REQ, 'Get JSON', 'GET', '{{countriesApi}}/graphql-html'),
  };
}

function leaf(r: Json): Json {
  return { id: r.id, kind: 'Request', name: r.name, method: r.method, url: r.url, request_kind: r.kind ?? 'http', children: [] };
}

function treeOf(reqs: Record<string, Json>): Json {
  return {
    root: '/w',
    name: 'proto-api',
    read_only: false,
    nodes: [
      {
        id: PROTOCOLS,
        kind: 'Collection',
        name: 'Protocols',
        method: null,
        url: null,
        request_kind: null,
        children: [COUNTRIES, CHAT, PRICES, JSON_REQ].map((k) => leaf(reqs[k])),
      },
    ],
  };
}

const TREE = treeOf(requests());

function stored(hid: string, requestId: string | null, method: string): Json {
  return {
    id: hid,
    workspace_id: id('W1'),
    request_id: requestId,
    request_name: 'Countries',
    environment_id: null,
    environment_name: null,
    started_unix_ms: Date.now() - 60_000,
    elapsed_us: 2000,
    method,
    url: 'http://127.0.0.1/graphql',
    outcome: 'completed',
    status: 200,
    reason: 'OK',
    error_code: null,
    body_len: 2,
    truncated: false,
    redacted: false,
    preview: '/graphql',
  };
}

async function boot(handlers: Record<string, (a: Json) => unknown> = {}) {
  await bootWorkspace({
    requests: requests(),
    handlers: { workspace_open: () => ({ tree: TREE, warnings: [] }), workspace_tree: () => TREE, ...handlers },
  });
  await executeCommand('expand-all');
  await waitFor(() => expect(document.querySelector(`[data-testid="tree-row"][data-id="${COUNTRIES}"]`)).not.toBeNull());
}

const one = (testid: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const settle = (ms = 50) => new Promise((r) => setTimeout(r, ms));
const activeTab = () => get(tabs).active!;

/** The badge inside `root` drawn with `cls`, reading `short`. */
function expectBadge(root: Element, cls: 'm-gql' | 'm-stream', short: string) {
  const el = root.querySelector(`.${cls}`);
  expect(el, `${cls} badge`).not.toBeNull();
  expect(el!.textContent?.trim()).toBe(short);
}

function kindEdits(): Json[] {
  return (calls('request_edit') as Json[])
    .map((a) => a.edit)
    .filter((e) => e && 'Kind' in e)
    .map((e) => e.Kind);
}

/** The pane's editor once loaded: GraphQL, Realtime or the HTTP editor (its method pop-up). */
async function paneOf(requestId: string): Promise<HTMLElement> {
  await openRequest(requestId, true);
  return waitFor(() => {
    const el = one('graphql-editor') ?? one('realtime-editor') ?? one('method-select');
    if (!el) throw new Error('no editor');
    return el;
  });
}

beforeEach(() => {
  setLang('en');
  view.set('requests');
  session.setSessions({});
  for (const f of [session.connect, session.disconnect, session.send, session.clearLog]) f.mockClear();
});

afterEach(() => {
  cleanup();
  view.set('requests');
});

describe('badge by kind', () => {
  it('ac19_b_sidebar_rows_show_gql_ws_and_sse', async () => {
    await boot();
    const row = (rid: string) => document.querySelector<HTMLElement>(`[data-testid="tree-row"][data-id="${rid}"]`)!;
    expectBadge(row(COUNTRIES), 'm-gql', 'GQL');
    expectBadge(row(CHAT), 'm-stream', 'WS');
    expectBadge(row(PRICES), 'm-stream', 'SSE');
    expect(row(JSON_REQ).querySelector('.m-gql, .m-stream')).toBeNull();
  });

  it('ac19_b_tab_bar_shows_the_kind_badge', async () => {
    await boot();
    await openRequest(COUNTRIES, true);
    await openRequest(CHAT, true);
    const tab = (rid: string) => tabEls().find((el) => tabRequestId(el) === rid)!;
    await waitFor(() => expectBadge(tab(COUNTRIES), 'm-gql', 'GQL'));
    expectBadge(tab(CHAT), 'm-stream', 'WS');
  });

  it('ac19_b_palette_request_row_shows_gql', async () => {
    await boot();
    await executeCommand('palette');
    const input = await waitFor(() => one('palette-input') ?? Promise.reject(new Error('no palette')));
    await fireEvent.input(input, { target: { value: 'Countries' } });
    const row = await waitFor(
      () =>
        document.querySelector<HTMLElement>(`[data-testid="palette-row"][data-kind="request"][data-id="${COUNTRIES}"]`) ??
        Promise.reject(new Error('no Countries row')),
    );
    expectBadge(row, 'm-gql', 'GQL');
  });

  it('ac19_b_history_rows_take_the_kind_from_the_tree_by_request_id', async () => {
    const entries = [stored(id('H1'), COUNTRIES, 'POST'), stored(id('H2'), id('R9'), 'PURGE')];
    await boot({ history_list: () => ({ entries, next: null, revision: 1 }) });
    view.set('history');
    const rows = await waitFor(() => {
      const r = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="history-row"]'));
      if (r.length < 2) throw new Error('history rows not shown');
      return r;
    });
    const [gql, unknown] = rows;
    expectBadge(gql, 'm-gql', 'GQL');
    // A request no longer in the tree keeps the method badge.
    expect(unknown.querySelector('.m-gql, .m-stream')).toBeNull();
    expect(unknown.textContent).toContain('PURGE');
  });

  it('ac19_b_runner_result_rows_take_the_kind_from_the_tree_by_request_id', async () => {
    cleanup();
    const tree = {
      root: '/w',
      name: 'Team API',
      read_only: false,
      nodes: [
        {
          id: fx.ORDERS,
          kind: 'Collection',
          name: 'Orders',
          method: null,
          url: null,
          request_kind: null,
          children: [
            {
              id: fx.LIST,
              kind: 'Request',
              name: 'List orders',
              method: 'GET',
              url: 'https://api.x/orders',
              request_kind: 'graphql',
              children: [],
            },
          ],
        },
      ],
    };
    mockCommands(
      fx.runnerHandlers(
        { plan: structuredClone(fx.TEAM_API_PLAN), dirty: [], env: fx.envSnapshot() },
        { workspace_tree: () => tree, workspace_open: () => ({ tree, warnings: [] }) },
      ) as never,
    );
    window.history.replaceState(null, '', '/?view=runner&target=workspace');
    try {
      render(RunnerWindow);
      await waitFor(() => expect(fx.all('runner-order-row')).toHaveLength(5));
      await fireEvent.click(fx.byId('runner-run')!);
      await waitFor(() => expect(calls('run_start')).toHaveLength(1));
      await emitEvent(`run://${fx.lastRunId(calls)}`, {
        Completed: fx.runReport([fx.runIteration(0, [fx.runItem(fx.LIST, 100, { tests: [] })])]),
      });
      const row = await waitFor(() => fx.all('runner-item-row')[0] ?? Promise.reject(new Error('no item row')));
      await waitFor(() => expectBadge(row, 'm-gql', 'GQL'));
    } finally {
      window.history.replaceState(null, '', '/');
    }
  });
});

describe('editor by kind', () => {
  it('ac19_c_graphql_request_shows_the_graphql_editor_in_the_request_pane', async () => {
    await boot();
    const el = await paneOf(COUNTRIES);
    expect(el.dataset.testid).toBe('graphql-editor');
    expect(el.closest('[data-testid="request-pane"]')).not.toBeNull();
  });

  it('ac19_c_websocket_and_sse_requests_show_the_realtime_editor', async () => {
    await boot();
    const chat = await paneOf(CHAT);
    expect(chat.dataset.testid).toBe('realtime-editor');
    expect(chat.closest('[data-testid="request-pane"]')).not.toBeNull();
    await openRequest(PRICES, true);
    await waitFor(() => expect(one('realtime-editor')?.closest('[data-testid="request-pane"]')).toBeTruthy());
    expect(one('graphql-editor')).toBeNull();
  });

  it('ac19_c_http_request_keeps_the_request_editor', async () => {
    await boot();
    const el = await paneOf(JSON_REQ);
    expect(el.closest('[data-testid="request-pane"]')).not.toBeNull();
    expect(one('graphql-editor')).toBeNull();
    expect(one('realtime-editor')).toBeNull();
  });
});

describe('send and cancel by kind', () => {
  it('ac19_d_send_on_graphql_runs_request_send_once', async () => {
    await boot();
    await paneOf(COUNTRIES);
    await executeCommand('send');
    await waitFor(() => expect(callCount('request_send')).toBe(1));
    await settle();
    expect(callCount('request_send')).toBe(1);
    expect(session.connect).not.toHaveBeenCalled();
  });

  it('ac19_e_cancel_on_a_sending_graphql_tab_cancels_the_send', async () => {
    await boot();
    await paneOf(COUNTRIES);
    await executeCommand('send');
    await waitFor(() => expect(callCount('request_send')).toBe(1));
    await executeCommand('cancel');
    await waitFor(() => expect(callCount('request_cancel')).toBe(1));
  });

  it('ac19_d_send_on_a_websocket_not_open_connects_once', async () => {
    await boot();
    await paneOf(CHAT);
    await executeCommand('send');
    await waitFor(() => expect(session.connect).toHaveBeenCalledTimes(1));
    expect(session.connect).toHaveBeenCalledWith(activeTab(), CHAT);
    await settle();
    expect(session.connect).toHaveBeenCalledTimes(1);
    expect(callCount('request_send')).toBe(0);
  });

  it('ac19_d_send_on_an_open_sse_sends_nothing', async () => {
    await boot();
    await paneOf(PRICES);
    session.setSessions({ [activeTab()]: { state: 'live', rows: [], subprotocol: null, openedAt: 1, count: 0 } });
    await executeCommand('send');
    await settle();
    expect(session.send).not.toHaveBeenCalled();
    expect(session.connect).not.toHaveBeenCalled();
    expect(callCount('request_send')).toBe(0);
  });

  it('ac19_e_cancel_on_an_open_websocket_or_sse_disconnects', async () => {
    await boot();
    await paneOf(CHAT);
    const chatTab = activeTab();
    session.setSessions({ [chatTab]: { state: 'live', rows: [], subprotocol: null, openedAt: 1, count: 0 } });
    await executeCommand('cancel');
    await waitFor(() => expect(session.disconnect).toHaveBeenCalledWith(chatTab));

    await paneOf(PRICES);
    const sseTab = activeTab();
    session.setSessions({ [sseTab]: { state: 'live', rows: [], subprotocol: null, openedAt: 1, count: 0 } });
    await executeCommand('cancel');
    await waitFor(() => expect(session.disconnect).toHaveBeenCalledWith(sseTab));
    expect(callCount('request_cancel')).toBe(0);
  });
});

describe('kind from the HTTP pop-ups', () => {
  const KINDS = ['http', 'graphql', 'websocket', 'sse', 'grpc', 'mcp', 'socketio', 'mqtt', 'soap'] as const;

  function selectOf(testid: string): HTMLSelectElement {
    const el = one(testid)!;
    const select = el instanceof HTMLSelectElement ? el : el.querySelector('select');
    if (!select) throw new Error(`${testid} has no <select>`);
    return select;
  }

  async function chooseLabel(select: HTMLSelectElement, label: string) {
    const option = Array.from(select.options).find((o) => o.textContent?.trim() === label);
    if (!option) throw new Error(`no option ${label}`);
    select.value = option.value;
    await fireEvent.change(select, { target: { value: option.value } });
  }

  it('ac20_d_method_popup_lists_the_six_kinds_after_the_methods', async () => {
    await boot();
    await paneOf(JSON_REQ);
    const labels = Array.from(selectOf('method-select').options).map((o) => o.textContent?.trim() ?? '');
    const lastMethod = labels.indexOf('OPTIONS');
    expect(lastMethod).toBeGreaterThanOrEqual(0);
    for (const kind of KINDS) expect(labels.indexOf(t(`request-kind-${kind}`))).toBeGreaterThan(lastMethod);
  });

  it('ac20_d_method_popup_kind_edits_the_kind_and_the_current_kind_does_nothing', async () => {
    await boot();
    await paneOf(JSON_REQ);
    await chooseLabel(selectOf('method-select'), t('request-kind-http'));
    await settle();
    expect(kindEdits()).toEqual([]);
    await chooseLabel(selectOf('method-select'), t('request-kind-graphql'));
    await waitFor(() => expect(kindEdits()).toEqual(['graphql']));
    expect(calls('request_edit')).toContainEqual(expect.objectContaining({ id: JSON_REQ, edit: { Kind: 'graphql' } }));
  });

  it('ac20_d_body_popup_graphql_edits_the_kind', async () => {
    await boot();
    await paneOf(JSON_REQ);
    await reveal('body-mode');
    await chooseLabel(selectOf('body-mode'), 'GraphQL');
    await waitFor(() => expect(kindEdits()).toEqual(['graphql']));
    expect(calls('request_edit')).toContainEqual(expect.objectContaining({ id: JSON_REQ, edit: { Kind: 'graphql' } }));
  });
});
