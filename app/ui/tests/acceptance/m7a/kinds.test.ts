// Request kinds in the main window: `kindLook` badges (sidebar, tab bar, palette), the editor each kind
// opens in the request pane, ⌘↵ / ⌘. per kind, and every way to create a request of a kind or change it
// (sidebar `+`, palette, row context menu, HTTP method and body pop-ups, `GQL ▾`, Realtime `Segmented`).
// World: the Fixture GUI of `helpers.ts`.
//
// | Clause       | Tests |
// | AC-19.a      | ac19_a_* |
// | AC-19.b      | ac19_b_* (sidebar, TabBar, CommandPalette; HistoryRow/runner not here) |
// | AC-19.c      | ac19_c_* |
// | AC-19.d, e, f| ac19_d_*, ac19_e_*, ac19_f_* |
// | AC-20.a–e, g | ac20_* |

import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { calls, menuIds, menuItem, menus, openMenu, press, reveal, row, tabIds, type MenuItem } from '../harness';
import { query, openPalette, runFromPalette, waitOption } from '../m2/helpers';
import { load } from '../m4r/helpers';
import {
  P,
  arg,
  bootProto,
  callCount,
  connect,
  emitEvent,
  find,
  lastCall,
  one,
  openRequest,
  optionTexts,
  pick,
  setText,
  settle,
  text,
  tr,
  type Json,
} from './helpers';

// gRPC and MCP, then Socket.IO, then MQTT and SOAP, join every New Request / Request Kind list.
const KINDS = ['http', 'graphql', 'websocket', 'sse', 'grpc', 'mcp', 'socketio', 'mqtt', 'soap'] as const;
const kindLabel = (k: string) => tr('en', `request-kind-${k}`);

afterEach(async () => {
  cleanup();
  await settle(30);
});

/** `request_edit` calls carrying a `Kind` edit. */
function kindEdits(): Json[] {
  return (calls('request_edit' as never) as Json[]).filter((c) => c.edit && 'Kind' in c.edit);
}

function sub(menu: MenuItem): MenuItem[] {
  return (menu.items ?? []).filter((e) => 'id' in e) as MenuItem[];
}

describe('AC-19 kind looks and editors', () => {
  it('ac19_a_kind_look_maps_kinds_and_falls_back_to_method_look', async () => {
    const m = await load<Json>('lib/ui/method.ts');
    expect(m.kindLook('graphql', 'POST')).toEqual({ cls: 'm-gql', short: 'GQL' });
    expect(m.kindLook('websocket', 'GET')).toEqual({ cls: 'm-stream', short: 'WS' });
    expect(m.kindLook('sse', 'GET')).toEqual({ cls: 'm-stream', short: 'SSE' });
    expect(m.kindLook('http', 'PURGE')).toEqual(m.methodLook('PURGE'));
  });

  it('ac19_b_countries_shows_gql_in_sidebar_tab_bar_and_palette', async () => {
    await bootProto();
    const r = await row(P.countries);
    expect(text(r.querySelector('.m-gql'))).toBe('GQL');
    expect(text((await row(P.chat)).querySelector('.m-stream'))).toBe('WS');
    expect(text((await row(P.prices)).querySelector('.m-stream'))).toBe('SSE');

    await openRequest(P.countries, true);
    const tab = await waitFor(() => {
      const t = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="tab"]')).find((el) => (el.dataset.requestId ?? el.dataset.id) === P.countries);
      if (!t) throw new Error('no Countries tab');
      return t;
    });
    expect(text(tab.querySelector('.m-gql'))).toBe('GQL');

    await openPalette();
    await query('Countries');
    const hit = await waitFor(() => {
      const el = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="palette-row"]')).find((o) => text(o).includes('Countries'));
      if (!el) throw new Error('no Countries palette row');
      return el;
    });
    expect(text(hit.querySelector('.m-gql'))).toBe('GQL');
  });

  it('ac19_c_each_kind_opens_its_editor_in_the_request_pane', async () => {
    await bootProto();
    const cases: [string, string][] = [
      [P.countries, 'graphql-editor'],
      [P.chat, 'realtime-editor'],
      [P.prices, 'realtime-editor'],
      [P.getJson, 'request-editor'],
    ];
    for (const [id, testid] of cases) {
      await openRequest(id, true);
      const editor = await find(testid);
      expect(editor.closest('[data-testid="request-pane"]'), testid).not.toBeNull();
      if (testid !== 'graphql-editor') expect(one('graphql-editor')).toBeNull();
      if (testid !== 'realtime-editor') expect(one('realtime-editor')).toBeNull();
    }
  });

  it('ac19_d_mod_enter_sends_graphql_and_opens_websocket', async () => {
    await bootProto();
    await openRequest(P.countries, true);
    await find('graphql-editor');
    press('Enter', { mod: true }, document.body);
    await waitFor(() => expect(callCount('request_send')).toBe(1));
    expect(arg(lastCall('request_send'), 'id')).toBe(P.countries);

    await openRequest(P.chat, true);
    await find('realtime-editor');
    press('Enter', { mod: true }, document.body);
    await waitFor(() => expect(callCount('session_open')).toBe(1));
    await settle(100);
    expect(callCount('session_open')).toBe(1);
    expect(arg(lastCall('session_open'), 'id')).toBe(P.chat);
  });

  it('ac19_d_mod_enter_on_an_open_sse_tab_sends_nothing', async () => {
    await bootProto();
    await connect(P.prices);
    const opens = callCount('session_open');
    press('Enter', { mod: true }, document.body);
    await settle(150);
    expect(callCount('session_send')).toBe(0);
    expect(callCount('session_open')).toBe(opens);
  });

  it('ac19_f_mod_enter_on_an_open_websocket_with_composer_text_sends_it', async () => {
    await bootProto();
    const tab = await connect(P.chat);
    await setText(await find('composer-text'), 'hello');
    press('Enter', { mod: true }, document.body);
    await waitFor(() => expect(callCount('session_send')).toBe(1));
    expect(arg(lastCall('session_send'), 'tab_id')).toBe(tab);
    expect(lastCall('session_send').message.text).toBe('hello');
  });

  it('ac19_e_mod_period_cancels_graphql_and_closes_sessions', async () => {
    await bootProto();
    await openRequest(P.countries, true);
    await find('graphql-editor');
    press('Enter', { mod: true }, document.body);
    await waitFor(() => expect(callCount('request_send')).toBe(1));
    await emitEvent(`response://${arg(lastCall('request_send'), 'tab_id')}`, 'Started');
    await settle();
    press('.', { mod: true, code: 'Period' }, document.body);
    await waitFor(() => expect(callCount('request_cancel')).toBe(1));

    const tab = await connect(P.chat);
    press('.', { mod: true, code: 'Period' }, document.body);
    await waitFor(() => expect(callCount('session_close')).toBe(1));
    expect(arg(lastCall('session_close'), 'tab_id')).toBe(tab);

    await connect(P.prices);
    press('.', { mod: true, code: 'Period' }, document.body);
    await waitFor(() => expect(callCount('session_close')).toBe(2));
  });
});

describe('AC-20 creating and changing kinds', () => {
  it('ac20_a_plus_menu_offers_four_request_kinds_and_creates_graphql', async () => {
    await bootProto();
    const before = menus.length;
    await fireEvent.click(await find('sidebar-new-request'));
    const plus = await waitFor(() => {
      if (menus.length === before) throw new Error('no + menu');
      return menus[menus.length - 1];
    });
    const items = sub(menuItem(plus, 'new-menu-request'));
    expect(items.map((i) => i.id)).toEqual(KINDS.map((k) => `new-menu-request-${k}`));
    const http = items[0];
    expect(http.accelerator ?? '', 'HTTP carries ⌘N').toMatch(/N$/i);
    for (const other of items.slice(1)) expect(other.accelerator ?? null, other.id).toBeNull();
    await items[1].action();
    await waitFor(() => expect(callCount('item_create')).toBe(1));
    expect(arg(lastCall('item_create'), 'request_kind')).toBe('graphql');
    await waitFor(() => expect(tabIds()).toContain(P.created));
  });

  it('ac20_b_palette_runs_new_request_of_each_kind', async () => {
    await bootProto();
    await openPalette();
    await query('>');
    for (const k of ['graphql', 'websocket', 'sse']) {
      const el = await waitOption(`new-request-${k}`);
      expect(text(el)).toContain(tr('en', `palette-cmd-new-request-${k}`));
    }
    press('Escape', {}, document.activeElement ?? document.body);
    await settle();
    for (const [i, k] of (['graphql', 'websocket', 'sse'] as const).entries()) {
      await runFromPalette(`new-request-${k}`);
      await waitFor(() => expect(callCount('item_create')).toBe(i + 1));
      expect(arg(lastCall('item_create'), 'request_kind')).toBe(k);
    }
  });

  it('ac20_c_row_menu_request_kind_checks_the_current_kind_and_edits', async () => {
    await bootProto();
    const { menu } = await openMenu(await row(P.countries));
    expect(menuIds(menu)).toContain('ctx-request-kind');
    const items = sub(menuItem(menu, 'ctx-request-kind'));
    expect(items.map((i) => i.id)).toEqual(KINDS.map((k) => `ctx-request-kind-${k}`));
    expect(items.filter((i) => i.checked).map((i) => i.id)).toEqual(['ctx-request-kind-graphql']);
    await items[2].action();
    await waitFor(() => expect(kindEdits()).toHaveLength(1));
    expect(kindEdits()[0]).toEqual({ id: P.countries, edit: { Kind: 'websocket' } });
  });

  it('ac20_d_http_method_and_body_pop_ups_change_the_kind', async () => {
    await bootProto();
    await openRequest(P.getJson, true);
    const method = await find('method-select');
    const select = method instanceof HTMLSelectElement ? method : method.querySelector('select')!;
    const enabled = Array.from(select.options).filter((o) => !o.disabled).map((o) => text(o));
    expect(enabled.slice(-KINDS.length)).toEqual(KINDS.map(kindLabel));
    expect(enabled).toContain('GET');
    await pick(method, kindLabel('http'));
    await settle(60);
    expect(kindEdits()).toHaveLength(0);
    // The editor rebuilds on a pick, so the pop-up is looked up again.
    await pick(await find('method-select'), kindLabel('graphql'));
    await waitFor(() => expect(kindEdits()).toHaveLength(1));
    expect(kindEdits()[0]).toEqual({ id: P.getJson, edit: { Kind: 'graphql' } });

    await openRequest(P.postJson, true);
    const body = await reveal('body-mode');
    expect(optionTexts(body)).toContain(kindLabel('graphql'));
    await pick(body, kindLabel('graphql'));
    await waitFor(() => expect(kindEdits()).toHaveLength(2));
    expect(kindEdits()[1]).toEqual({ id: P.postJson, edit: { Kind: 'graphql' } });
  });

  it('ac20_g_graphql_kind_pop_up_changes_the_kind_except_to_itself', async () => {
    await bootProto();
    await openRequest(P.countries, true);
    // The pop-up reads `GQL ▾` (AC-20.g): it lists the kinds by their short labels.
    const short = ['HTTP', 'GQL', 'WS', 'SSE'];
    const kind = await find('graphql-kind');
    expect(optionTexts(kind).filter((t) => short.includes(t))).toEqual(short);
    await pick(kind, 'GQL');
    await settle(60);
    expect(kindEdits()).toHaveLength(0);
    // The editor rebuilds on a pick, so the pop-up is looked up again.
    await pick(await find('graphql-kind'), 'WS');
    await waitFor(() => expect(kindEdits()).toHaveLength(1));
    expect(kindEdits()[0]).toEqual({ id: P.countries, edit: { Kind: 'websocket' } });
  });

  it('ac20_e_realtime_segmented_switches_to_sse_and_to_mqtt', async () => {
    await bootProto();
    await openRequest(P.chat, true);
    const seg = await find('realtime-kind');
    const labelled = (key: string) => Array.from(seg.querySelectorAll<HTMLElement>('button')).find((e) => text(e) === tr('en', key));
    // MQTT and Socket.IO can be picked: each has its own session dialect.
    for (const key of ['realtime-kind-mqtt', 'realtime-kind-socketio']) {
      expect(labelled(key), key).toBeDefined();
      expect(labelled(key)!.getAttribute('aria-disabled'), key).not.toBe('true');
    }
    await pick(seg, tr('en', 'realtime-kind-sse'));
    await waitFor(() => expect(kindEdits()).toHaveLength(1));
    expect(kindEdits()[0]).toEqual({ id: P.chat, edit: { Kind: 'sse' } });
    await fireEvent.click(labelled('realtime-kind-mqtt')!);
    await waitFor(() => expect(kindEdits()).toHaveLength(2));
    expect(kindEdits()[1]).toEqual({ id: P.chat, edit: { Kind: 'mqtt' } });
  });
});
