// The request pane of a SOAP request: the request line (kind pop-up, URL, Send), the Operations aside
// (WSDL, Load, Refetch, search, Service › Port › Operation), picking an operation (envelope, operation,
// address; confirmed when the envelope was edited), the sections, and the response's SOAP fault card
// and pretty XML body.
//
// Clause → test:
//   AC-23.a editor, kind pop-up, URL            ac23_a_*
//   AC-23.b Send, Mod+Enter                     ac23_b_*
//   AC-23.c WSDL, Load, Refetch                 ac23_c_*
//   AC-23.d tree, version chips, search         ac23_d_*
//   AC-23.e pick on an unedited envelope        ac23_e_*
//   AC-23.f pick on an edited envelope          ac23_f_*
//   AC-23.g sections, auto headers              ac23_g_*
//   AC-23.h SOAP fault card                     ac23_h_*
//   AC-23.i WSDL load error                     ac23_i_*
//   AC-23.k 200 XML body, pretty                ac23_k_*
//   AC-27.b long operation name                 ac27_b_*

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { ResponseView_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import { responses } from '../../stores/responses';
import { settings } from '../../stores/settings';
import { emitEvent, mockCommands } from '../../../test/ipc-mock';
import {
  arg,
  bootWorkspace,
  callCount,
  calls,
  errorInfo,
  lastCall,
  openRequest,
  press,
  request,
  tr,
  type Json,
} from '../../../../tests/acceptance/harness';
import { choose, faceLabel } from '../../../test/picker';
import { executeCommand } from '../../commands';
import ResponseViewer from '../viewer/ResponseViewer.svelte';

const id = (s: string) => `01HXSOAPED${s}`.padEnd(26, '0');
const PROTOCOLS = id('C1');
const CONVERTER = id('R1');
const FRESH = id('R2');

const URL = 'http://{{soapHost}}/currency.asmx';
const WSDL = 'http://{{soapHost}}/currency.wsdl';
const ACTION = 'http://example.test/currency/ConvertCurrency';
const EMPTY = [
  '<?xml version="1.0" encoding="utf-8"?>',
  '<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">',
  '  <soap:Body/>',
  '</soap:Envelope>',
].join('\n');
const EDITED = EMPTY.replace('<soap:Body/>', '<soap:Body><ConvertCurrency><from>USD</from><to>EUR</to><amount>10</amount></ConvertCurrency></soap:Body>');
const ENVELOPE = EMPTY.replace('<soap:Body/>', '<soap:Body><ConvertCurrency><from>?</from></ConvertCurrency></soap:Body>');
const LIST_ENVELOPE = EMPTY.replace('<soap:Body/>', '<soap:Body><ListCurrencies/></soap:Body>');
const LONG = 'ConvertCurrencyWithAVeryLongOperationNameThatGoesOnAndOnUntilItReachesEightyChar'.slice(0, 80);

const op = (name: string, action = `http://example.test/currency/${name}`) => ({ name, action, style: 'document', input: `{http://example.test/currency}${name}` });
const port = (name: string, version: 'soap11' | 'soap12', ops = [op('ConvertCurrency', ACTION), op('ListCurrencies')]) => ({
  name,
  version,
  address: URL,
  operations: ops,
});
const SERVICES = {
  fetched_unix_ms: new Date(2026, 11, 15, 9, 0).getTime(),
  services: [{ name: 'CurrencyConverter', ports: [port('CurrencyConverterSoap', 'soap11'), port('CurrencyConverterSoap12', 'soap12')] }],
};

function requests(): Record<string, Json> {
  const soap = (rid: string, name: string, spec: Json, text: string) =>
    request(rid, name, 'POST', URL, { kind: 'soap', soap: spec, body: { type: 'raw', lang: 'xml', text } });
  return {
    [CONVERTER]: soap(
      CONVERTER,
      'CurrencyConverter',
      { wsdl: WSDL, service: 'CurrencyConverter', port: 'CurrencyConverterSoap', operation: 'ConvertCurrency', action: ACTION },
      EDITED,
    ),
    [FRESH]: soap(FRESH, 'Fresh', { wsdl: WSDL }, EMPTY),
  };
}

const leaf = (r: Json): Json => ({ id: r.id, kind: 'Request', name: r.name, method: r.method, url: r.url, request_kind: r.kind, children: [] });
const TREE = {
  root: '/w',
  name: 'soap-api',
  read_only: false,
  nodes: [
    {
      id: PROTOCOLS,
      kind: 'Collection',
      name: 'Protocols',
      method: null,
      url: null,
      request_kind: null,
      children: [CONVERTER, FRESH].map((k) => leaf(requests()[k])),
    },
  ],
};
const FIELDS: Record<string, string> = { Soap: 'soap', Url: 'url', Body: 'body', Headers: 'headers', DisabledAutoHeaders: 'disabled_auto_headers' };
const AUTO = [
  { name: 'Content-Type', value: 'text/xml; charset=utf-8', disabled: false, overridden: false },
  { name: 'SOAPAction', value: `"${ACTION}"`, disabled: false, overridden: false },
];

/** IPC commands in call order, among the SOAP ones and `request_edit`. */
let order: string[] = [];

/** Serves the requests and applies `request_edit` to the drafts, like the engine. */
async function boot(handlers: Record<string, (a: Json) => unknown> = {}) {
  order = [];
  const reqs = requests();
  const drafts: Record<string, Json> = {};
  const draft = (rid: string) => ({ request: drafts[rid] ?? reqs[rid], dirty: Boolean(drafts[rid]), conflict: null });
  const logged =
    (name: string, f: (a: Json) => unknown) =>
    (a: Json) => {
      order.push(name);
      return f(a);
    };
  await bootWorkspace({
    requests: reqs,
    autoHeaders: AUTO,
    handlers: {
      workspace_open: () => ({ tree: TREE, warnings: [] }),
      workspace_tree: () => TREE,
      request_get: (a: Json) => draft(a.id),
      request_edit: logged('request_edit', (a: Json) => {
        const [kind, value] = Object.entries(a.edit)[0] as [string, Json];
        const prev = drafts[a.id] ?? reqs[a.id];
        drafts[a.id] = FIELDS[kind] ? { ...prev, [FIELDS[kind]]: value } : prev;
        return draft(a.id);
      }),
      soap_operations: logged('soap_operations', () => SERVICES),
      soap_envelope: logged('soap_envelope', (a: Json) => (a.operation === 'ListCurrencies' ? LIST_ENVELOPE : ENVELOPE)),
      ...handlers,
    },
  });
  await executeCommand('expand-all');
}

const one = (testid: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const all = (testid: string, root: ParentNode = document) => Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`));
const textOf = (el: Element | null | undefined) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const settle = (ms = 50) => new Promise((r) => setTimeout(r, ms));
const find = (testid: string, root: ParentNode = document) =>
  waitFor(() => one(testid, root) ?? Promise.reject(new Error(`no ${testid}`)));
const edits = (kind: string) => (calls('request_edit' as never) as Json[]).map((c) => c.edit).filter((e) => kind in e);

async function editorOf(rid: string): Promise<HTMLElement> {
  await openRequest(rid, true);
  return find('soap-editor');
}

/** Loads the WSDL of the open request and waits for its operations. */
async function loaded(el: HTMLElement) {
  await fireEvent.click(await find('soap-wsdl-load', el));
  await waitFor(() => expect(all('soap-operation', el).length).toBeGreaterThan(0));
}

const operationRow = (el: HTMLElement, name: string, nth = 0) => all('soap-operation', el).filter((r) => textOf(r) === name)[nth]!;

beforeEach(() => setLang('en'));
afterEach(() => {
  cleanup();
  setLang('en');
});

describe('request line', () => {
  it('ac23_a_soap_request_opens_the_soap_editor_with_kind_and_url', async () => {
    await boot();
    const el = await editorOf(CONVERTER);
    expect(one('realtime-editor')).toBeNull();
    expect(faceLabel(one('soap-kind', el)!)).toBe('SOAP');
    expect((one('soap-url', el) as HTMLInputElement).value).toBe(URL);
  });

  it('the kind pop-up switches the request back to HTTP', async () => {
    await boot();
    const el = await editorOf(CONVERTER);
    await choose(one('soap-kind', el)!, 'HTTP');
    await waitFor(() => expect(calls('request_edit')).toContainEqual(expect.objectContaining({ id: CONVERTER, edit: { Kind: 'http' } })));
  });

  it('ac23_b_send_and_mod_enter_send_the_request', async () => {
    await boot();
    const el = await editorOf(CONVERTER);
    await fireEvent.click(await find('soap-send', el));
    await waitFor(() => expect(callCount('request_send')).toBe(1));
    const sent = lastCall('request_send');
    expect(arg(sent, 'id')).toBe(CONVERTER);
    expect(arg(sent, 'tab_id')).toBeTruthy();
    expect(arg(sent, 'prompt_answers')).toEqual({});
    expect(arg(sent, 'remember')).toBe(false);
    // The first send ends before the shortcut, so it sends again rather than cancelling.
    await emitEvent(`response://${arg(sent, 'tab_id')}`, 'Cancelled');
    await settle();
    press('Enter', { mod: true }, one('soap-url', el)!);
    await waitFor(() => expect(callCount('request_send')).toBe(2));
    expect(arg(lastCall('request_send'), 'id')).toBe(CONVERTER);
  });
});

describe('operations aside', () => {
  it('ac23_c_load_commits_the_wsdl_then_lists_operations_and_refetch_refreshes', async () => {
    await boot();
    const el = await editorOf(CONVERTER);
    const field = (await find('soap-wsdl', el)) as HTMLInputElement;
    expect(field.value).toBe(WSDL);
    await fireEvent.input(field, { target: { value: 'wsdl/currency.wsdl' } });
    await loaded(el);
    expect(edits('Soap').at(-1)).toEqual({ Soap: expect.objectContaining({ wsdl: 'wsdl/currency.wsdl', operation: 'ConvertCurrency' }) });
    expect(order.lastIndexOf('request_edit')).toBeLessThan(order.indexOf('soap_operations'));
    const first = lastCall('soap_operations');
    expect(arg(first, 'id')).toBe(CONVERTER);
    expect(arg(first, 'refresh')).toBe(false);
    expect(arg(first, 'draft').soap.wsdl).toBe('wsdl/currency.wsdl');
    await fireEvent.click(await find('soap-refetch', el));
    await waitFor(() => expect(callCount('soap_operations')).toBe(2));
    expect(arg(lastCall('soap_operations'), 'refresh')).toBe(true);
  });

  it('ac23_d_tree_shows_ports_with_version_chips_the_current_operation_and_search', async () => {
    await boot();
    const el = await editorOf(CONVERTER);
    await loaded(el);
    expect(all('soap-service', el).map(textOf)).toEqual(['CurrencyConverter']);
    const ports = all('soap-port', el);
    expect(ports.map((p) => textOf(p).replace(textOf(one('soap-port-version', p)), '').trim())).toEqual([
      'CurrencyConverterSoap',
      'CurrencyConverterSoap12',
    ]);
    expect(all('soap-port-version', el).map(textOf)).toEqual([tr('en', 'soap-version-11'), tr('en', 'soap-version-12')]);
    const current = all('soap-operation', el).filter((r) => r.getAttribute('aria-current') === 'true');
    expect(current.map(textOf)).toEqual(['ConvertCurrency']);
    await fireEvent.input(await find('soap-search', el), { target: { value: 'list' } });
    await waitFor(() => {
      const names = all('soap-operation', el).map(textOf);
      expect(names.length).toBeGreaterThan(0);
      expect(new Set(names)).toEqual(new Set(['ListCurrencies']));
    });
  });

  it('ac23_e_pick_on_an_unedited_envelope_fills_operation_address_and_envelope', async () => {
    await boot();
    const el = await editorOf(FRESH);
    await loaded(el);
    await fireEvent.click(operationRow(el, 'ConvertCurrency'));
    await waitFor(() => expect(edits('Body').length).toBe(1));
    expect(one('soap-envelope-replace')).toBeNull();
    const asked = lastCall('soap_envelope');
    expect(arg(asked, 'id')).toBe(FRESH);
    expect(arg(asked, 'service')).toBe('CurrencyConverter');
    expect(arg(asked, 'port')).toBe('CurrencyConverterSoap');
    expect(arg(asked, 'operation')).toBe('ConvertCurrency');
    expect(arg(asked, 'draft').soap.wsdl).toBe(WSDL);
    expect(edits('Soap').at(-1)!.Soap).toEqual(
      expect.objectContaining({ service: 'CurrencyConverter', port: 'CurrencyConverterSoap', operation: 'ConvertCurrency', version: 'soap11', action: ACTION }),
    );
    expect(edits('Url').at(-1)).toEqual({ Url: URL });
    expect(edits('Body').at(-1)!.Body).toEqual(expect.objectContaining({ type: 'raw', lang: 'xml', text: ENVELOPE }));
    expect(order.indexOf('soap_envelope')).toBeLessThan(order.lastIndexOf('request_edit'));
    await waitFor(() => expect(operationRow(el, 'ConvertCurrency').getAttribute('aria-current')).toBe('true'));
  });

  it('ac23_f_pick_on_an_edited_envelope_asks_first', async () => {
    await boot();
    const el = await editorOf(CONVERTER);
    await loaded(el);
    const before = callCount('request_edit');
    await fireEvent.click(operationRow(el, 'ListCurrencies', 0));
    const dialog = await find('soap-envelope-replace');
    expect(textOf(dialog)).toContain(tr('en', 'soap-envelope-replace-title'));
    await fireEvent.click(one('soap-envelope-replace-cancel', dialog)!);
    await settle();
    expect(one('soap-envelope-replace')).toBeNull();
    expect(callCount('request_edit')).toBe(before);
    expect(callCount('soap_envelope')).toBe(0);

    await fireEvent.click(operationRow(el, 'ListCurrencies', 0));
    await fireEvent.click(one('soap-envelope-replace-confirm', await find('soap-envelope-replace'))!);
    await waitFor(() => expect(edits('Body').length).toBe(1));
    expect(arg(lastCall('soap_envelope'), 'operation')).toBe('ListCurrencies');
    expect(edits('Soap').at(-1)!.Soap).toEqual(expect.objectContaining({ operation: 'ListCurrencies', version: 'soap11' }));
    expect(edits('Body').at(-1)!.Body).toEqual(expect.objectContaining({ text: LIST_ENVELOPE }));
  });

  it('ac23_i_wsdl_fetch_failure_shows_the_coded_error', async () => {
    const detail = { location: WSDL, status: '404' };
    await boot({
      soap_operations: () => {
        throw errorInfo('soap.wsdl_fetch_failed', detail);
      },
    });
    const el = await editorOf(CONVERTER);
    await fireEvent.click(await find('soap-wsdl-load', el));
    const error = await find('soap-error', el);
    expect(textOf(error)).toBe(tr('en', 'soap-wsdl_fetch_failed', detail));
  });

  it('ac27_b_long_operation_name_has_a_title', async () => {
    const long = { ...SERVICES, services: [{ name: 'CurrencyConverter', ports: [port('CurrencyConverterSoap', 'soap11', [op(LONG)])] }] };
    await boot({ soap_operations: () => long });
    const el = await editorOf(FRESH);
    await loaded(el);
    expect(LONG.length).toBe(80);
    expect(operationRow(el, LONG).getAttribute('title')).toBe(LONG);
  });
});

describe('sections', () => {
  it('ac23_g_envelope_headers_auth_scripts_settings_tabs_and_auto_headers', async () => {
    await boot();
    const el = await editorOf(CONVERTER);
    const tabs = all('soap-tabs', el)[0]!;
    const ids = ['envelope', 'headers', 'auth', 'scripts', 'settings'].map((k) => `soap-tab-${k}`);
    for (const t of ids) expect(one(t, tabs)).not.toBeNull();
    expect(textOf(one('soap-tab-envelope', tabs))).toBe(tr('en', 'soap-tab-envelope'));
    const envelope = await find('soap-envelope', el);
    await waitFor(() => expect(envelope.querySelector('.cm-editor')).not.toBeNull());
    expect(textOf(envelope.querySelector('.cm-content'))).toContain('<to>EUR</to>');

    await fireEvent.click(one('soap-tab-headers', tabs)!);
    await fireEvent.click(await find('auto-headers-toggle', el));
    await waitFor(() => expect(all('auto-header-row', el).map((r) => r.dataset.name)).toContain('SOAPAction'));
    expect(callCount('request_auto_headers')).toBeGreaterThan(0);
  });
});

// The response of a sent SOAP request, shown by the HTTP response viewer.
describe('response', () => {
  const TAB = '01HXSOAPRT0000000000000T1';
  const REQ = CONVERTER;
  const RESULT = '<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body><ConvertCurrencyResponse><ConvertCurrencyResult>9.2</ConvertCurrencyResult></ConvertCurrencyResponse></soap:Body></soap:Envelope>';
  const PRETTY = [
    '<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">',
    '  <soap:Body>',
    '    <ConvertCurrencyResponse>',
    '      <ConvertCurrencyResult>9.2</ConvertCurrencyResult>',
    '    </ConvertCurrencyResponse>',
    '  </soap:Body>',
    '</soap:Envelope>',
  ];

  function view(status: number, body: string, warnings: ResponseView_Serialize['warnings'] = []): ResponseView_Serialize {
    return {
      snapshot_id: '01HXSOAPRS0000000000000S1',
      previous_snapshot_id: null,
      history_id: null,
      source: { type: 'live' },
      status,
      reason: status === 200 ? 'OK' : 'Internal Server Error',
      version: 'HTTP/1.1',
      url: 'http://soap.test/currency.asmx',
      headers: [['content-type', 'text/xml; charset=utf-8']],
      cookies: [],
      size: { headers: 120, wire: body.length, body: body.length },
      timing: { dns: 0, connect: 0, tls: 0, ttfb: 0, download: 0, total: 50_000 },
      redirects: [],
      tls: null,
      sent: { method: 'POST', url: 'http://soap.test/currency.asmx', version: 'HTTP/1.1', headers: [], body_size: 0 },
      encoding: null,
      body: { len: body.length, mime: 'text/xml; charset=utf-8', is_text: true, wire_len: null },
      warnings,
    };
  }

  async function open(v: ResponseView_Serialize, body: string) {
    const bytes = new TextEncoder().encode(body);
    mockCommands({
      settings_get: () => ({ revision: 0, settings: { language: 'en', display_limit_bytes: 2 * 1024 * 1024, shortcuts: {} } }),
      request_send: () => null,
      response_close: () => null,
      example_list: () => [],
      response_text: ({ mode, start, count }: { mode: string; start: number; count: number }) => {
        const lines = mode === 'Pretty' ? PRETTY : body.split('\n');
        return { start, lines: lines.slice(start, start + count), total_lines: lines.length };
      },
      response_bytes: ({ offset, len }: { offset: number; len: number }) => btoa(String.fromCharCode(...bytes.slice(offset, offset + len))),
      response_search: () => [],
    });
    await settings.load(null);
    const r = render(ResponseViewer, { tabId: TAB, requestId: REQ, onsaveexample: () => {} });
    await responses.send(TAB, REQ);
    await emitEvent(`response://${TAB}`, { Completed: v });
    await find('status-badge', r.container);
    return r.container;
  }

  afterEach(() => responses.reset());

  it('ac23_h_soap_fault_shows_a_card_above_the_body_with_detail_folded', async () => {
    const detail = '<detail><code>XXX</code></detail>';
    const fault = { code: 'soap.fault', args: { code: 'soap:Client', reason: 'Unknown currency XXX', detail }, message: 'SOAP fault' };
    const c = await open(view(500, RESULT, [fault]), RESULT);
    const card = await find('soap-fault', c);
    expect(textOf(card)).toContain(tr('en', 'soap-fault-title'));
    expect(textOf(one('soap-fault-code', card))).toBe('soap:Client');
    expect(textOf(one('soap-fault-reason', card))).toBe('Unknown currency XXX');
    const panel = c.querySelector('[role="tabpanel"]')!;
    expect(card.compareDocumentPosition(panel) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(all('response-warning', c).filter((w) => w.dataset.code === 'soap.fault')).toEqual([]);

    const toggle = one('soap-fault-detail', card)!;
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(textOf(card)).not.toContain(detail);
    await fireEvent.click(toggle);
    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    expect(card.textContent).toContain(detail);
  });

  it('ac23_k_200_xml_envelope_shows_pretty_xml_without_fault', async () => {
    const c = await open(view(200, RESULT), RESULT);
    await waitFor(() => expect(c.textContent).toContain('<ConvertCurrencyResult>9.2</ConvertCurrencyResult>'));
    const pretty = (calls('response_text' as never) as Json[]).map((a) => a.mode);
    expect(pretty).toContain('Pretty');
    expect(c.textContent).toContain('      <ConvertCurrencyResult>9.2</ConvertCurrencyResult>');
    expect(one('soap-fault', c)).toBeNull();
  });
});
