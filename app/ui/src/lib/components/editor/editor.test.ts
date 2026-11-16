import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import type { AutoHeader_Serialize, KeyValue_Serialize, RequestEdit_Deserialize, Request_Serialize } from '../../bindings';
import type { CommandName } from '../../ipc';
import RequestEditor from './RequestEditor.svelte';
import { tabs } from '../../stores/tabs';
import { toasts } from '../../stores/toasts';
import { workspace } from '../../stores/workspace';

// Body and settings panels belong to their own regions; the editor is tested on its own.
vi.mock('../body/BodyEditor.svelte', () => ({ default: () => {} }));
vi.mock('../request-settings/RequestSettings.svelte', () => ({ default: () => {} }));

const REQ = '01HXEDITR00000000000000R1';

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

function request(patch: Partial<Request_Serialize> = {}): Request_Serialize {
  return {
    id: REQ,
    name: 'Get user',
    method: 'GET',
    url: 'https://api.x/users/:id',
    params: [],
    path_params: [{ key: 'id', value: '' }],
    headers: [],
    ...patch,
  };
}

/** Stands in for the engine: `request_edit` applies the edit the way `Request::apply` would for these inputs. */
function engine(initial: Request_Serialize, autoHeaders: AutoHeader_Serialize[] = [], extra: Handlers = {}): Handlers {
  let current = structuredClone(initial);
  const draft = () => ({ request: structuredClone(current), dirty: true, conflict: null });
  return {
    request_get: () => draft(),
    request_edit: ({ edit }: { edit: RequestEdit_Deserialize }) => {
      if ('Url' in edit && edit.Url !== undefined) {
        const [base, query] = edit.Url.split('?');
        const params = query
          ? query.split('&').map((p) => ({ key: p.split('=')[0], value: decodeURIComponent(p.split('=')[1] ?? '') }))
          : [];
        const path_params = base
          .split('/')
          .filter((s) => /^:[A-Za-z0-9_]+$/.test(s))
          .map((s) => ({ key: s.slice(1), value: '' }));
        current = { ...current, url: base, params, path_params };
      } else if ('Params' in edit && edit.Params) {
        current = { ...current, params: edit.Params as KeyValue_Serialize[] };
      } else if ('Headers' in edit && edit.Headers) {
        current = { ...current, headers: edit.Headers as KeyValue_Serialize[] };
      }
      return draft();
    },
    request_auto_headers: () => autoHeaders,
    ...extra,
  };
}

async function mount(handlers: Handlers) {
  cleanup();
  mockCommands(handlers);
  render(RequestEditor, { id: REQ });
  await waitFor(() => expect(calls('request_get').length).toBeGreaterThan(0));
}

function one(id: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

const CONTRACT_ROWS = '[data-testid="kv-row"], [data-testid="auto-header-row"], [data-testid="path-param-row"]';

/**
 * Finds `selector`, opening the editor's sections if needed: when it is not rendered, clicks each
 * tab / disclosure (`[role=tab]`, `[aria-controls]`, `[aria-expanded=false]`) in turn until it appears.
 */
async function reveal(selector: string): Promise<HTMLElement> {
  const find = () => document.querySelector<HTMLElement>(selector);
  try {
    return await waitFor(() => find() ?? Promise.reject(new Error(`no ${selector}`)), { timeout: 1000 });
  } catch {
    const toggles = [...document.querySelectorAll<HTMLElement>('[role="tab"], [aria-controls], [aria-expanded="false"]')].filter(
      (el) => !el.hasAttribute('data-testid') && !el.closest(CONTRACT_ROWS),
    );
    for (const toggle of toggles) {
      if (!toggle.isConnected) continue;
      await fireEvent.click(toggle);
      try {
        return await waitFor(() => find() ?? Promise.reject(new Error(`no ${selector}`)), { timeout: 300 });
      } catch {
        // not behind this one
      }
    }
    throw new Error(`${selector} is not shown by the editor`);
  }
}

const kvRowSel = (key: string) => `[data-testid="kv-row"][data-key="${key}"]`;
const autoRowSel = (name: string) => `[data-testid="auto-header-row"][data-name="${name}"]`;
const pathRowSel = (name: string) => `[data-testid="path-param-row"][data-name="${name}"]`;

/** Opens the Headers sub-tab and expands its automatic headers. */
async function showAutoHeaders() {
  await fireEvent.click(await reveal('[data-testid="req-tab-headers"]'));
  await fireEvent.click(await reveal('[data-testid="auto-headers-toggle"]'));
}

function urlInput(): HTMLInputElement {
  const el = one('url-input');
  expect(el).not.toBeNull();
  const input = (el as HTMLElement).matches('input, textarea') ? el : (el as HTMLElement).querySelector('input, textarea');
  expect(input).not.toBeNull();
  return input as HTMLInputElement;
}

/** The text field of `row` currently holding `text` (the key or the value cell). */
function cell(row: HTMLElement, text: string): HTMLInputElement {
  const input = [...row.querySelectorAll<HTMLInputElement>('input, textarea')].find((i) => i.value === text);
  expect(input).toBeDefined();
  return input as HTMLInputElement;
}

/** Whether `el` shows `text`, as text or as the value of one of its fields. */
function shows(el: HTMLElement, text: string): boolean {
  return (el.textContent ?? '').includes(text) || [...el.querySelectorAll<HTMLInputElement>('input, textarea')].some((i) => i.value === text);
}

/** Types `text` and leaves the field, so an edit applied on input, change or blur has happened. */
async function type(input: HTMLInputElement, text: string) {
  input.focus();
  await fireEvent.input(input, { target: { value: text } });
  await fireEvent.change(input, { target: { value: text } });
  await leave(input);
}

async function leave(input: HTMLInputElement) {
  input.blur();
  await fireEvent.blur(input);
  await fireEvent.focusOut(input);
}

function edits(): RequestEdit_Deserialize[] {
  return calls('request_edit').map((a) => (a as { id: string; edit: RequestEdit_Deserialize }).edit);
}

function lastEdit<K extends 'Url' | 'Params' | 'Headers'>(kind: K): any {
  return edits()
    .filter((e) => kind in e)
    .map((e) => (e as Record<string, unknown>)[kind])
    .at(-1);
}

function pasteText(el: HTMLElement, text: string) {
  return fireEvent.paste(el, { clipboardData: { getData: () => text, types: ['text/plain'] } });
}

afterEach(() => cleanup());

describe('request editor', () => {
  it('shows the draft method, URL and path params', async () => {
    await mount(engine(request({ method: 'PATCH' })));
    await waitFor(() => {
      const method = one('method-select');
      expect(method).not.toBeNull();
      const shown = method instanceof HTMLInputElement || method instanceof HTMLSelectElement ? method.value : method?.textContent;
      expect(shown?.trim()).toBe('PATCH');
    });
    expect(urlInput().value).toBe('https://api.x/users/:id');
    await reveal(pathRowSel('id'));
  });

  it('AC-04.h: URL bar edits go through request_edit(Url), the params table through request_edit(Params), and the bar shows the returned draft', async () => {
    const base = engine(request());
    // The engine's answer to a params edit: the bar must show this draft's URL, not anything typed.
    const answered = request({ url: 'https://api.x/v2/users/:id', params: [] });
    await mount({
      ...base,
      request_edit: (args: { edit: RequestEdit_Deserialize }) =>
        'Params' in args.edit ? { request: answered, dirty: true, conflict: null } : base.request_edit?.(args),
    });
    await waitFor(() => expect(urlInput().value).toBe('https://api.x/users/:id'));

    await type(urlInput(), 'https://api.x/users/:id?page=2');
    await waitFor(() => expect(lastEdit('Url')).toBe('https://api.x/users/:id?page=2'));

    await type(cell(await reveal(kvRowSel('page')), '2'), '3');
    await waitFor(() => {
      const params = lastEdit('Params') as KeyValue_Serialize[] | undefined;
      expect(params?.find((p) => p.key === 'page')?.value).toBe('3');
    });
    await waitFor(() => expect(urlInput().value).toBe('https://api.x/v2/users/:id'));
  });

  it('AC-05.h: pasting text that starts with `curl ` imports it, other text edits the URL', async () => {
    const curl = `curl 'https://h/p?x=1' -X POST -H 'Content-Type: application/json' --data-raw '{"a":1}' -k`;
    const imported = request({ method: 'POST', url: 'https://h/p', params: [{ key: 'x', value: '1' }], path_params: [] });
    const world = () =>
      engine(request({ url: '', path_params: [] }), [], {
        request_import_curl: () => [{ request: imported, dirty: true, conflict: null }, []],
      });

    await mount(world());
    const input = urlInput();
    input.focus();
    await pasteText(input, `  ${curl}\n`);
    await waitFor(() => expect(calls('request_import_curl').length).toBeGreaterThan(0));
    const args = calls('request_import_curl').at(-1) as { id: string; text: string };
    expect(args.id).toBe(REQ);
    expect(args.text.trim()).toBe(curl);
    expect(edits().some((e) => 'Url' in e && String(e.Url).trim().startsWith('curl'))).toBe(false);

    await mount(world());
    const plain = 'https://api.x/users';
    const bar = urlInput();
    bar.focus();
    const notCancelled = await pasteText(bar, plain);
    // Default paste inserts the text; jsdom does not, so do it as the browser would.
    if (notCancelled) await type(bar, plain);
    else await leave(bar);
    await waitFor(() => expect(lastEdit('Url')).toBe(plain));
    expect(calls('request_import_curl')).toEqual([]);
  });

  it('AC-06.d: automatic headers from request_auto_headers are listed, disabled ones marked', async () => {
    const auto: AutoHeader_Serialize[] = [
      { name: 'User-Agent', value: 'sendrook/0.1.0', disabled: false, overridden: false },
      { name: 'Accept', value: '*/*', disabled: true, overridden: false },
      { name: 'Host', value: 'api.x', disabled: false, overridden: false },
    ];
    await mount(engine(request(), auto));
    await showAutoHeaders();
    const ua = await reveal(autoRowSel('User-Agent'));
    expect(calls('request_auto_headers').some((a) => (a as { id: string }).id === REQ)).toBe(true);
    const accept = await reveal(autoRowSel('Accept'));
    const host = await reveal(autoRowSel('Host'));
    expect(shows(ua, 'sendrook/0.1.0')).toBe(true);
    expect(shows(accept, '*/*')).toBe(true);
    expect(shows(host, 'api.x')).toBe(true);
    expect(accept.hasAttribute('data-disabled')).toBe(true);
    expect(ua.hasAttribute('data-disabled')).toBe(false);
  });

  it('AC-06.f: an automatic header the user overrides is marked data-overridden', async () => {
    // The engine's reply for a request with the user header `user-agent: x`.
    const auto: AutoHeader_Serialize[] = [
      { name: 'User-Agent', value: 'sendrook/0.1.0', disabled: false, overridden: true },
      { name: 'Accept', value: '*/*', disabled: false, overridden: false },
    ];
    await mount(engine(request({ headers: [{ key: 'user-agent', value: 'x' }] }), auto));
    await showAutoHeaders();
    const ua = await reveal(autoRowSel('User-Agent'));
    expect(calls('request_auto_headers').some((a) => (a as { id: string }).id === REQ)).toBe(true);
    expect(ua.hasAttribute('data-overridden')).toBe(true);
    expect(shows(ua, 'sendrook/0.1.0')).toBe(true);
    expect((await reveal(autoRowSel('Accept'))).hasAttribute('data-overridden')).toBe(false);
    await reveal(kvRowSel('user-agent'));
  });

  it('shows the disk version when its clean tab is reloaded after a change on disk', async () => {
    let current = request();
    await mount({ ...engine(current), request_get: () => ({ request: current, dirty: false, conflict: null }) });
    tabs.restore([], null);
    tabs.openPinned(REQ);
    await waitFor(() => expect(urlInput().value).toBe('https://api.x/users/:id'));

    current = request({ url: 'https://pulled.x/users/:id' });
    tabs.reload([REQ]);

    await waitFor(() => expect(urlInput().value).toBe('https://pulled.x/users/:id'));
    expect(calls('request_get').length).toBe(2);
  });

  it('closes the tab without an error when the disk version taken is a deletion', async () => {
    let gone = false;
    const tree = { root: '/w', name: 'w', read_only: false, nodes: [] };
    await mount({
      ...engine(request()),
      request_get: () => {
        if (gone) throw { code: 'engine.not_found', message: 'gone', detail: { id: REQ } };
        return { request: request(), dirty: true, conflict: null };
      },
      workspace_open: () => ({ tree, warnings: [] }),
      workspace_local_get: () => ({ tabs: [], active_tab: null, secondary_tab: null, focused_pane: 'primary' }),
      workspace_local_set: () => null,
      workspace_dirty: () => [REQ],
      request_resolve_conflict: () => {
        gone = true;
        return { request: request(), dirty: false, conflict: null };
      },
    });
    await workspace.open('/w');
    tabs.openPinned(REQ);
    await emitEvent('workspace://changed', { tree, changed: [], removed: [], conflicts: [[REQ, 'DeletedOnDisk']] });
    await waitFor(() => expect(get(workspace).conflicts[REQ]).toBe('DeletedOnDisk'));
    toasts.clear();

    // The engine's answer arrives before its `removed` event.
    await workspace.resolveConflict(REQ, 'TakeDisk');

    await waitFor(() => expect(get(tabs).items.map((t) => t.requestId)).not.toContain(REQ));
    expect(get(toasts)).toEqual([]);
  });
});
