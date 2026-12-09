// Inherited headers of one request (AC-11.b, AC-11.c): the read-only rows from
// `request_inherited_headers` with the source name, its translated kind and state, and Override/Disable turning a row
// into a request header through `request_edit`.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { InheritedHeader_Serialize, KeyValue_Serialize, RequestEdit_Deserialize, Request_Serialize } from '../../bindings';
import { setLang, t } from '../../i18n';
import type { CommandName } from '../../ipc';
import InheritedHeaders from './InheritedHeaders.svelte';

const REQ = '01HXINHRT00000000000000R1';
const USERS_ID = '01HXINHRT00000000000000C1';
const AUTH_ID = '01HXINHRT00000000000000F1';

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

const INHERITED: InheritedHeader_Serialize[] = [
  { name: 'X-Team', value: 'core', origin: { kind: 'collection', id: USERS_ID, name: 'Users' }, state: 'active' },
  { name: 'Authorization', value: 'Bearer a', origin: { kind: 'folder', id: AUTH_ID, name: 'Xác thực' }, state: 'overridden' },
  { name: 'X-Trace', value: '1', origin: { kind: 'folder', id: AUTH_ID, name: 'Xác thực' }, state: 'suppressed' },
];

const OWN: KeyValue_Serialize[] = [{ key: 'Accept', value: 'x' }];

function request(): Request_Serialize {
  return { id: REQ, name: 'Đăng nhập', method: 'POST', url: 'https://api.x/login', params: [], path_params: [], headers: OWN };
}

/** Engine double: the request draft, its inherited headers and `request_edit` applying header edits. */
function engine(): Handlers {
  let current = request();
  const draft = () => ({ request: structuredClone(current), dirty: true, conflict: null });
  return {
    request_get: () => draft(),
    request_inherited_headers: () => INHERITED,
    request_auto_headers: () => [],
    vars_context: () => ({ request_id: REQ, revision: 1, variables: [], requests: [], issues: [] }),
    request_edit: ({ edit }: { edit: RequestEdit_Deserialize }) => {
      if ('Headers' in edit && edit.Headers) current = { ...current, headers: edit.Headers as KeyValue_Serialize[] };
      return draft();
    },
  };
}

function byTestId(id: string, root: ParentNode = document): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
}

/** Mounts the region for REQ in `language` and waits for every inherited row. */
async function rows(language = 'en'): Promise<HTMLElement[]> {
  cleanup();
  setLang(language);
  mockCommands(engine());
  render(InheritedHeaders, { requestId: REQ });
  return waitFor(() => {
    const area = byTestId('inherited-headers')[0];
    expect(area).toBeDefined();
    const found = byTestId('inherited-header-row', area);
    expect(found).toHaveLength(INHERITED.length);
    return found;
  });
}

function rowOf(all: HTMLElement[], name: string): HTMLElement {
  const r = all.find((el) => (el.textContent ?? '').includes(name));
  expect(r, `inherited row ${name}`).toBeDefined();
  return r!;
}

function title(r: HTMLElement): string {
  return byTestId('inherited-origin', r)[0]?.getAttribute('title') ?? '';
}

function cell(r: HTMLElement, id: string): string {
  return (byTestId(id, r)[0]?.textContent ?? '').trim();
}

function headerEdits(): KeyValue_Serialize[][] {
  return calls('request_edit')
    .filter((a) => (a as { id: string }).id === REQ)
    .map((a) => (a as { edit: RequestEdit_Deserialize }).edit)
    .filter((e): e is { Headers: KeyValue_Serialize[] } => 'Headers' in e && !!e.Headers)
    .map((e) => e.Headers);
}

afterEach(() => {
  cleanup();
  setLang('en');
});

describe('AC-11.b inherited header rows', () => {
  it('AC-11.b lists request_inherited_headers(requestId) in order with name, value and translated origin (en)', async () => {
    const all = await rows();
    expect(calls('request_inherited_headers').some((a) => (a as { id: string }).id === REQ)).toBe(true);
    expect(all.map((r) => INHERITED.findIndex((h) => (r.textContent ?? '').includes(h.name)))).toEqual([0, 1, 2]);
    for (const h of INHERITED) {
      const text = rowOf(all, h.name).textContent ?? '';
      expect(text).toContain(h.name);
      expect(text).toContain(h.value);
    }
    // The From cell is the source name as written; its tooltip names the kind of source.
    expect(cell(rowOf(all, 'X-Team'), 'inherited-origin')).toBe('Users');
    expect(cell(rowOf(all, 'Authorization'), 'inherited-origin')).toBe('Xác thực');
    expect(title(rowOf(all, 'X-Team'))).toBe('Collection: Users');
    expect(title(rowOf(all, 'X-Team'))).toBe(t('sent-origin-collection', { name: 'Users' }));
    expect(title(rowOf(all, 'Authorization'))).toBe('Folder: Xác thực');
    expect(title(rowOf(all, 'X-Trace'))).toBe(t('sent-origin-folder', { name: 'Xác thực' }));
  });

  it('AC-11.b origins follow vi through sent-origin-* and keep the user names verbatim', async () => {
    const all = await rows('vi');
    const collection = title(rowOf(all, 'X-Team'));
    const folder = title(rowOf(all, 'X-Trace'));
    expect(collection).toBe(t('sent-origin-collection', { name: 'Users' }));
    expect(folder).toBe(t('sent-origin-folder', { name: 'Xác thực' }));
    expect(collection).toContain('Users');
    expect(folder).toContain('Xác thực');
  });

  it('AC-11.b inherited-state names overridden and suppressed in translated words, not only colour', async () => {
    const en = await rows('en');
    const enOverridden = cell(rowOf(en, 'Authorization'), 'inherited-state');
    const enSuppressed = cell(rowOf(en, 'X-Trace'), 'inherited-state');
    const vi = await rows('vi');
    const viOverridden = cell(rowOf(vi, 'Authorization'), 'inherited-state');
    const viSuppressed = cell(rowOf(vi, 'X-Trace'), 'inherited-state');
    for (const text of [enOverridden, enSuppressed, viOverridden, viSuppressed]) expect(text).not.toBe('');
    expect(enOverridden).not.toBe(enSuppressed);
    expect(viOverridden).not.toBe(viSuppressed);
  });
});

describe('AC-11.c override and disable', () => {
  it('AC-11.c inherited-override appends an enabled request header with the same name and value', async () => {
    const all = await rows();
    const button = byTestId('inherited-override', rowOf(all, 'X-Team'))[0];
    expect(button).toBeDefined();
    await fireEvent.click(button);
    await waitFor(() => expect(headerEdits().length).toBe(1));
    const headers = headerEdits()[0];
    expect(headers[0]).toMatchObject({ key: 'Accept', value: 'x' });
    expect(headers).toHaveLength(2);
    expect(headers[1]).toMatchObject({ key: 'X-Team', value: 'core' });
    expect(headers[1].enabled ?? true).toBe(true);
    expect(calls('request_send')).toEqual([]);
  });

  it('AC-11.c inherited-disable appends a disabled request header with the same name', async () => {
    const all = await rows();
    const button = byTestId('inherited-disable', rowOf(all, 'X-Team'))[0];
    expect(button).toBeDefined();
    await fireEvent.click(button);
    await waitFor(() => expect(headerEdits().length).toBe(1));
    const headers = headerEdits()[0];
    expect(headers[0]).toMatchObject({ key: 'Accept', value: 'x' });
    expect(headers).toHaveLength(2);
    expect(headers[1]).toMatchObject({ key: 'X-Team', enabled: false });
    expect(calls('request_send')).toEqual([]);
  });
});
