// The GraphQL editor when the chosen operation is a subscription: Run reads Subscribe / Stop and drives
// the tab's session, the message log takes the response's place, the Subscription group of the Settings
// tab edits `graphql_ws`, and a coded close error reads in the result pane.
//
// Clause → test:
//   AC-21.a Run / Subscribe label   ac21_a_*
//   AC-21.b Subscribe opens          ac21_b_*
//   AC-21.c Stop closes              ac21_c_*
//   AC-21.d message log pane         ac21_d_*
//   AC-21.f Subscription settings    ac21_f_*
//   AC-21.g coded close error        ac21_g_*
//   AC-22.c Vietnamese labels        ac22_c_*

import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  bootWorkspace,
  callCount,
  calls,
  emitEvent,
  errorInfo,
  lastCall,
  openRequest,
  request,
  tr,
  type Json,
} from '../../../../tests/acceptance/harness';
import { executeCommand } from '../../commands';
import { setLang } from '../../i18n';

const id = (s: string) => `01HXGQLSUB${s}`.padEnd(26, '0');
const PROTOCOLS = id('C1');
const PRICES = id('R1');

const DOCUMENT = ['query Countries { countries { code } }', 'subscription OnPrice { price { value at } }'].join('\n');
const PREVIEW = '{"data":{"price":{"value":101,"at":"t1"}}}';

function prices(operation: string, graphqlWs?: Json): Json {
  return request(PRICES, 'Prices', 'POST', 'http://127.0.0.1:4000/graphql', {
    kind: 'graphql',
    body: { type: 'graphql', query: DOCUMENT, variables: '', operation_name: operation },
    ...(graphqlWs ? { graphql_ws: graphqlWs } : {}),
  });
}

async function boot(operation = 'OnPrice', graphqlWs?: Json) {
  const reqs: Record<string, Json> = { [PRICES]: prices(operation, graphqlWs) };
  const leaf = { id: PRICES, kind: 'Request', name: 'Prices', method: 'POST', url: '', request_kind: 'graphql', children: [] };
  const tree = {
    root: '/w',
    name: 'proto-api',
    read_only: false,
    nodes: [{ id: PROTOCOLS, kind: 'Collection', name: 'Protocols', method: null, url: null, request_kind: null, children: [leaf] }],
  };
  const draft = (rid: string) => ({ request: reqs[rid], dirty: false, conflict: null });
  await bootWorkspace({
    requests: reqs,
    handlers: {
      workspace_open: () => ({ tree, warnings: [] }),
      workspace_tree: () => tree,
      graphql_schema: () => {
        throw errorInfo('graphql.introspection_failed', { status: '500', message: 'oops' });
      },
      request_get: (a: Json) => draft(a.id),
      request_edit: (a: Json) => {
        const [kind, value] = Object.entries(a.edit)[0] as [string, Json];
        const next = { ...reqs[a.id] };
        if (kind === 'GraphqlWs') next.graphql_ws = value ?? undefined;
        if (kind === 'Body') next.body = value;
        reqs[a.id] = next;
        return draft(a.id);
      },
      session_open: () => null,
      session_close: () => null,
      session_message: () => ({ format: 'text', data: PREVIEW, size: PREVIEW.length, truncated: false }),
    },
  });
  await executeCommand('expand-all');
  await openRequest(PRICES, true);
  await waitFor(() => expect(one('graphql-editor')).not.toBeNull());
}

const one = (testid: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const textOf = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const runText = () => textOf(one('graphql-run'));

async function subscribe(): Promise<string> {
  await waitFor(() => expect(runText()).toBe(tr('en', 'graphql-subscribe')));
  await fireEvent.click(one('graphql-run')!);
  await waitFor(() => expect(callCount('session_open')).toBe(1));
  return lastCall('session_open').tabId as string;
}

async function emit(tab: string, event: Json) {
  emitEvent(`session://${tab}`, event);
  await new Promise((r) => setTimeout(r, 20));
}

const openEvent = { type: 'open', handshake: { subprotocol: 'graphql-transport-ws' } };
const nextRow = {
  type: 'message',
  seq: 1,
  dir: 'received',
  at_unix_us: Date.now() * 1000,
  kind: 'data',
  preview: PREVIEW,
  size: PREVIEW.length,
  sse_event: null,
  sse_id: null,
  event: 'next',
  op_id: '1',
};

async function settingsGroup(): Promise<HTMLElement> {
  await fireEvent.click(one('graphql-tab-settings')!);
  return waitFor(() => one('graphql-ws-group') ?? Promise.reject(new Error('no graphql-ws-group')));
}

const wsEdits = () => (calls('request_edit') as Json[]).filter((c) => 'GraphqlWs' in c.edit).map((c) => c.edit.GraphqlWs);

beforeEach(() => setLang('en'));
afterEach(() => {
  cleanup();
  setLang('en');
});

describe('Run / Subscribe / Stop', () => {
  it('ac21_a_the_chosen_operation_picks_the_label', async () => {
    await boot('Countries');
    await waitFor(() => expect(runText()).toBe(tr('en', 'graphql-run')));
    const select = one('graphql-operation') as HTMLSelectElement;
    await waitFor(() => expect(Array.from(select.options).map((o) => o.value)).toContain('OnPrice'));
    await fireEvent.change(select, { target: { value: 'OnPrice' } });
    await waitFor(() => expect(runText()).toBe(tr('en', 'graphql-subscribe')));
  });

  it('ac21_b_subscribe_opens_the_tab_session_and_sends_nothing', async () => {
    await boot();
    const tab = await subscribe();
    expect(lastCall('session_open')).toEqual({ tabId: tab, id: PRICES, promptAnswers: {}, remember: false });
    expect(callCount('request_send')).toBe(0);
  });

  it('ac21_c_stop_closes_and_closed_brings_subscribe_back', async () => {
    await boot();
    const tab = await subscribe();
    await emit(tab, openEvent);
    await waitFor(() => expect(runText()).toBe(tr('en', 'graphql-stop')));
    await fireEvent.click(one('graphql-run')!);
    await waitFor(() => expect(lastCall('session_close')).toEqual({ tabId: tab }));
    await emit(tab, { type: 'closed', code: 1000, reason: null, by: { kind: 'client' } });
    await waitFor(() => expect(runText()).toBe(tr('en', 'graphql-subscribe')));
    // The log of the ended subscription stays in the result pane.
    expect(one('graphql-subscription')).not.toBeNull();
  });

  it('ac21_d_the_log_replaces_the_response_and_a_row_opens_pretty_json', async () => {
    await boot();
    expect(one('response-viewer')).not.toBeNull();
    const tab = await subscribe();
    await emit(tab, openEvent);
    await emit(tab, nextRow);
    const pane = await waitFor(() => one('graphql-subscription') ?? Promise.reject(new Error('no pane')));
    expect(one('response-viewer')).toBeNull();
    const row = await waitFor(
      () => pane.querySelector<HTMLElement>('[data-testid="message-log-row"]') ?? Promise.reject(new Error('no row')),
    );
    await fireEvent.click(row);
    await waitFor(() => expect(textOf(one('message-detail'))).toContain('"value": 101'));
  });

  it('ac21_g_a_rejected_subscription_reads_its_fluent_text', async () => {
    await boot();
    const tab = await subscribe();
    await emit(tab, openEvent);
    const detail = { code: '4403', reason: 'Forbidden' };
    await emit(tab, {
      type: 'closed',
      code: 4403,
      reason: 'Forbidden',
      by: { kind: 'error', error: errorInfo('graphql.subscription_rejected', detail) },
    });
    await waitFor(() => expect(textOf(one('graphql-subscription'))).toContain(tr('en', 'graphql-subscription_rejected', detail)));
  });
});

describe('Subscription settings', () => {
  it('ac21_f_fields_edit_graphql_ws_keeping_the_others', async () => {
    await boot();
    const group = await settingsGroup();
    const url = one('graphql-ws-url', group)!;
    const urlInput = (url.matches('input') ? url : url.querySelector('input')) as HTMLInputElement;
    expect(urlInput.placeholder).toBe(tr('en', 'graphql-ws-url-placeholder'));
    await fireEvent.change(urlInput, { target: { value: ' ws://127.0.0.1:4000/subs ' } });
    await waitFor(() => expect(wsEdits().at(-1)).toEqual({ url: 'ws://127.0.0.1:4000/subs' }));

    const protocol = one('graphql-ws-protocol', group)!;
    const select = (protocol.matches('select') ? protocol : protocol.querySelector('select')) as HTMLSelectElement;
    expect(select.title).toBe(tr('en', 'graphql-ws-protocol-hint'));
    await fireEvent.change(select, { target: { value: 'transport_ws' } });
    await waitFor(() => expect(wsEdits().at(-1)).toEqual({ url: 'ws://127.0.0.1:4000/subs', protocol: 'transport_ws' }));

    const init = one('graphql-ws-init', group) as HTMLTextAreaElement;
    await fireEvent.change(init, { target: { value: '{"token":"{{apiKey}}"}' } });
    await waitFor(() =>
      expect(wsEdits().at(-1)).toEqual({
        url: 'ws://127.0.0.1:4000/subs',
        protocol: 'transport_ws',
        init_payload: '{"token":"{{apiKey}}"}',
      }),
    );
  });

  it('ac21_f_auto_and_empty_fields_remove_the_block', async () => {
    await boot('OnPrice', { protocol: 'legacy' });
    const group = await settingsGroup();
    const protocol = one('graphql-ws-protocol', group)!;
    const select = (protocol.matches('select') ? protocol : protocol.querySelector('select')) as HTMLSelectElement;
    await fireEvent.change(select, { target: { value: 'auto' } });
    await waitFor(() => expect(wsEdits().at(-1)).toBeNull());
  });
});

describe('Vietnamese', () => {
  it('ac22_c_subscribe_and_stop_read_in_vietnamese', async () => {
    await boot();
    setLang('vi');
    await waitFor(() => expect(runText()).toBe(tr('vi', 'graphql-subscribe')));
    expect(tr('vi', 'graphql-subscribe')).not.toBe(tr('en', 'graphql-subscribe'));
    await fireEvent.click(one('graphql-run')!);
    await waitFor(() => expect(callCount('session_open')).toBe(1));
    await emit(lastCall('session_open').tabId as string, openEvent);
    await waitFor(() => expect(runText()).toBe(tr('vi', 'graphql-stop')));
    expect(tr('vi', 'graphql-stop')).not.toBe(tr('en', 'graphql-stop'));
  });
});
