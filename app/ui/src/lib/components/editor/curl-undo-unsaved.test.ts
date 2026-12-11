// Undoing a pasted cURL on a tab showing an unsaved request (reopened from history): the request has no
// saved version to go back to, so its fields are put back one by one and the request lives on, still
// editable and sendable from its tab.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { RequestEdit_Deserialize, Request_Serialize } from '../../bindings';
import { defineCommands } from '../../commands';
import { notify } from '../../stores/notify';
import { tabs } from '../../stores/tabs';
import RequestEditor from './RequestEditor.svelte';

vi.mock('../body/BodyEditor.svelte', () => ({ default: () => {} }));
vi.mock('../request-settings/RequestSettings.svelte', () => ({ default: () => {} }));

const REQ = '01HXCUNDOR0000000000000R01';
const COLL = '01HXCUNDOC0000000000000C01';
const CURL = `curl 'https://h/p' -X POST -H 'Content-Type: application/json' --data-raw '{"a":1}'`;

const opened: Request_Serialize = { id: REQ, name: 'Login', method: 'GET', url: 'https://api.x/login', params: [], path_params: [], headers: [] };
const imported: Request_Serialize = {
  ...opened,
  method: 'POST',
  url: 'https://h/p',
  headers: [{ key: 'Content-Type', value: 'application/json' }],
  body: { type: 'raw', lang: 'json', text: '{"a":1}' },
} as Request_Serialize;

/** Request field each edit kind sets. */
const FIELD: Record<string, keyof Request_Serialize> = {
  Name: 'name',
  Method: 'method',
  Url: 'url',
  Params: 'params',
  PathParams: 'path_params',
  Headers: 'headers',
  DisabledAutoHeaders: 'disabled_auto_headers',
  Body: 'body',
  Auth: 'auth',
  Settings: 'settings',
  Description: 'description',
};

/** The engine holding the unsaved request: discarding it removes it, after which every call is NotFound. */
function engine() {
  const held: { request: Request_Serialize | null } = { request: structuredClone(opened) };
  const gone = () => ({ code: 'engine.not_found', message: 'gone', detail: { id: REQ } });
  const draft = () => {
    if (!held.request) throw gone();
    return { request: structuredClone(held.request), dirty: false, conflict: null };
  };
  const handlers = {
    request_get: draft,
    request_edit: ({ edit }: { edit: RequestEdit_Deserialize }) => {
      if (!held.request) throw gone();
      const [kind, value] = Object.entries(edit)[0]!;
      held.request = { ...held.request, [FIELD[kind]!]: structuredClone(value) } as Request_Serialize;
      return draft();
    },
    request_import_curl: () => {
      held.request = structuredClone(imported);
      return [{ request: structuredClone(imported), dirty: true, conflict: null }, []];
    },
    request_discard: () => {
      held.request = null;
      return { request: null, dirty: false, conflict: null };
    },
    request_auto_headers: () => [],
    request_inherited_headers: () => [],
    request_inherited_auth: () => ({ auth: { type: 'none' }, owner: null }),
    vars_context: () => ({ request_id: REQ, revision: 1, variables: [], requests: [], issues: [] }),
  };
  return { held, handlers };
}

/** What a request says, with absent fields read as their defaults. */
function content(r: Request_Serialize | null) {
  if (!r) return null;
  const rows = (list?: { key: string; value: string; enabled?: boolean }[]) => (list ?? []).map((x) => ({ ...x, enabled: x.enabled ?? true }));
  return {
    method: r.method,
    url: r.url,
    params: rows(r.params),
    path_params: rows(r.path_params),
    headers: rows(r.headers),
    body: r.body ?? { type: 'none' },
    auth: r.auth ?? { type: 'inherit' },
  };
}

function urlInput(): HTMLInputElement {
  const el = document.querySelector<HTMLElement>('[data-testid="url-input"]');
  const input = el?.matches('input, textarea') ? el : el?.querySelector('input, textarea');
  expect(input).toBeTruthy();
  return input as HTMLInputElement;
}

afterEach(() => {
  cleanup();
  notify.clear();
  tabs.restore([], null);
});

describe('undoing a pasted cURL on an unsaved request', () => {
  it('puts the request back as it was opened without dropping it', async () => {
    tabs.restore([], null);
    tabs.openUnsaved('view-1', REQ, 'Login', COLL);
    const { held, handlers } = engine();
    mockCommands(handlers as never);
    defineCommands({});
    render(RequestEditor, { id: REQ });
    await waitFor(() => expect(urlInput().value).toBe(opened.url));

    const input = urlInput();
    input.focus();
    await fireEvent.paste(input, { clipboardData: { getData: () => CURL, types: ['text/plain'] } });
    await waitFor(() => expect(get(notify.current)?.key).toBe('notify-curl-imported'));
    await waitFor(() => expect(urlInput().value).toBe('https://h/p'));

    expect(notify.undoLatest()).toBe(true);
    await waitFor(() => expect(urlInput().value).toBe(opened.url));
    await waitFor(() => expect(content(held.request)).toEqual(content(opened)));
    expect(calls('request_discard')).toEqual([]);

    // Still there: the tab keeps its unsaved request and an edit after the undo reaches it.
    expect(tabs.draftOf('view-1')).toEqual({ name: 'Login', parent: COLL });
    await fireEvent.input(urlInput(), { target: { value: 'https://api.x/login2' } });
    await fireEvent.change(urlInput(), { target: { value: 'https://api.x/login2' } });
    await waitFor(() => expect(held.request?.url).toBe('https://api.x/login2'));
    expect(get(notify.errors)).toEqual([]);
  });
});
