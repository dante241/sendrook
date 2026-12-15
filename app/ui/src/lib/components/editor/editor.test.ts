import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import type {
  AutoHeader_Serialize,
  InheritedAuth_Serialize,
  InheritedHeader_Serialize,
  KeyValue_Serialize,
  RequestEdit_Deserialize,
  Request_Serialize,
  VariableContext,
} from '../../bindings';
import { setLang } from '../../i18n';
import { defineCommands } from '../../commands';
import type { CommandName } from '../../ipc';
import RequestEditor from './RequestEditor.svelte';
import { responses } from '../../stores/responses';
import { tabs } from '../../stores/tabs';
import { notify } from '../../stores/notify';
import { workspace } from '../../stores/workspace';

// Body and settings panels belong to their own regions; the editor is tested on its own.
vi.mock('../body/BodyEditor.svelte', () => ({ default: () => {} }));
vi.mock('../request-settings/RequestSettings.svelte', () => ({ default: () => {} }));

const REQ = '01HXEDITR00000000000000R1';

/** `vars_context` of REQ: `known` is defined, anything else is not. */
const CTX: VariableContext = {
  request_id: REQ,
  revision: 1,
  variables: [{ name: 'known', layer: 'global', value: 'K-value', prompt: false, secret: false }],
  requests: [],
  issues: [],
};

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
      } else if ('Auth' in edit && edit.Auth) {
        current = { ...current, auth: edit.Auth as NonNullable<Request_Serialize['auth']> };
      }
      return draft();
    },
    request_auto_headers: () => autoHeaders,
    request_inherited_headers: () => [],
    request_inherited_auth: () => ({ auth: { type: 'none' }, owner: null }),
    vars_context: () => CTX,
    ...extra,
  };
}

/** Mounts the editor; `onsend` stands in for the app's `send` command. */
async function mount(handlers: Handlers, props: { onsend?: () => void } = {}) {
  cleanup();
  mockCommands(handlers);
  defineCommands(props.onsend ? { send: { run: props.onsend } } : {});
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

  describe('undoing a pasted cURL', () => {
    const curl = `curl 'https://h/p' -X POST -H 'Content-Type: application/json' --data-raw '{"a":1}'`;
    const imported = request({
      method: 'POST',
      url: 'https://h/p',
      params: [],
      path_params: [],
      headers: [{ key: 'Content-Type', value: 'application/json' }],
      body: { type: 'raw', lang: 'json', text: '{"a":1}' },
    } as Partial<Request_Serialize>);

    afterEach(() => {
      notify.clear();
      tabs.restore([], null);
    });

    /** Opens the request in a tab (which carries its unsaved-edits mark) and pastes the cURL into its URL bar. */
    async function paste(handlers: Handlers) {
      tabs.restore([], null);
      tabs.openPinned(REQ);
      await mount(handlers);
      const input = urlInput();
      input.focus();
      await pasteText(input, curl);
      await waitFor(() => expect(get(notify.current)?.key).toBe('notify-curl-imported'));
      await waitFor(() => expect(urlInput().value).toBe('https://h/p'));
      return get(notify.current)!;
    }

    it('reports what was pasted as a success with an Undo; Undo on a request without edits returns to its saved version', async () => {
      const saved = request();
      const base = engine(saved);
      const status = await paste({
        ...base,
        request_get: () => ({ request: structuredClone(saved), dirty: false, conflict: null }),
        request_import_curl: () => [{ request: imported, dirty: true, conflict: null }, []],
        request_discard: () => ({ request: structuredClone(saved), dirty: false, conflict: null }),
      });
      expect(status.args).toEqual({ method: 'POST', headers: 1, body: 'json' });
      expect(status.tone).toBe('ok');
      expect(status.icon).toBe('check');
      expect(notify.canUndo()).toBe(true);
      const editsBefore = calls('request_edit').length;

      expect(notify.undoLatest()).toBe(true);
      await waitFor(() => expect(calls('request_discard')).toEqual([{ id: REQ }]));
      await waitFor(() => expect(urlInput().value).toBe(saved.url));
      expect(calls('request_edit')).toHaveLength(editsBefore);
      expect(get(notify.current)).toBeNull();
    });

    it('Undo on a request with unsaved edits puts back every field of the draft it had', async () => {
      const edited = request({ method: 'PUT', url: 'https://api.x/users/:id', headers: [{ key: 'X-Mine', value: '1' }] });
      const base = engine(edited);
      await paste({
        ...base,
        request_import_curl: () => [{ request: imported, dirty: true, conflict: null }, []],
        request_discard: () => {
          throw new Error('a draft with edits must not be discarded');
        },
      });

      expect(notify.undoLatest()).toBe(true);
      expect(get(tabs).items.find((tab) => tab.requestId === REQ)?.dirty).toBe(true);
      await waitFor(() => expect(edits().some((e) => 'Description' in e)).toBe(true));
      const restored = edits().slice(-10);
      expect(restored).toContainEqual({ Method: 'PUT' });
      expect(restored).toContainEqual({ Url: 'https://api.x/users/:id' });
      expect(restored).toContainEqual({ Headers: [{ key: 'X-Mine', value: '1', enabled: true }] });
      expect(restored).toContainEqual({ Body: { type: 'none' } });
      expect(calls('request_discard')).toEqual([]);
      await waitFor(() => expect(urlInput().value).toBe('https://api.x/users/:id'));
    });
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
    notify.clear();

    // The engine's answer arrives before its `removed` event.
    await workspace.resolveConflict(REQ, 'TakeDisk');

    await waitFor(() => expect(get(tabs).items.map((t) => t.requestId)).not.toContain(REQ));
    expect(get(notify.errors)).toEqual([]);
  });
});

describe('templates and inherited headers in the editor', () => {
  const templateSel = (state: string) => `[data-template-state="${state}"]`;

  /** The token span of `text` with `state` inside `root`. */
  function tokenIn(root: ParentNode, state: string, text: string): HTMLElement | undefined {
    return [...root.querySelectorAll<HTMLElement>(templateSel(state))].find((s) => (s.textContent ?? '').includes(text));
  }

  it('AC-09.f: url-input stays a native input with a template overlay beside it colouring undefined and defined tokens', async () => {
    await mount(engine(request({ url: 'https://api.x/{{known}}/{{nope}}', path_params: [] })));
    await waitFor(() => expect(calls('vars_context').some((a) => (a as { requestId: string }).requestId === REQ)).toBe(true));
    const input = urlInput();
    expect(input.tagName).toBe('INPUT');
    expect(one('url-input')).toBe(input);
    await waitFor(() => expect(input.value).toBe('https://api.x/{{known}}/{{nope}}'));
    const overlay = await waitFor(() => {
      const el = [...(input.parentElement?.children ?? [])].find((c) => (c as HTMLElement).dataset.testid === 'template-overlay');
      expect(el, 'template-overlay next to url-input').toBeDefined();
      return el as HTMLElement;
    });
    await waitFor(() => {
      expect(tokenIn(overlay, 'undefined', '{{nope}}')).toBeDefined();
      expect(tokenIn(overlay, 'defined', '{{known}}')).toBeDefined();
    });
  });

  it('typing `{{` in url-input lists the variables; Enter inserts the picked one and the URL edit carries it', async () => {
    await mount(engine(request({ url: 'https://api.x/', path_params: [] })));
    await waitFor(() => expect(calls('vars_context').some((a) => (a as { requestId: string }).requestId === REQ)).toBe(true));
    const input = urlInput();
    await waitFor(() => expect(input.value).toBe('https://api.x/'));
    input.focus();
    input.value = 'https://api.x/{{kn';
    input.setSelectionRange(input.value.length, input.value.length);
    await fireEvent.input(input);
    const list = await waitFor(() => {
      const el = one('template-suggest');
      expect(el).not.toBeNull();
      return el as HTMLElement;
    });
    const rows = [...list.querySelectorAll<HTMLElement>('[data-testid="template-suggest-item"]')];
    // The row's own text is the label; the hint is in its `.kbd` child.
    const label = (r: HTMLElement) => [...r.childNodes].filter((n) => n.nodeType === Node.TEXT_NODE).map((n) => n.textContent).join('');
    expect(rows.map(label)).toEqual(['known']);
    expect(rows[0].textContent).toContain('K-value');
    expect(input.getAttribute('aria-activedescendant')).toBe(rows[0].id);
    await fireEvent.keyDown(input, { key: 'Enter' });
    expect(input.value).toBe('https://api.x/{{known}}');
    expect(input.selectionStart).toBe(input.value.length);
    expect(one('template-suggest')).toBeNull();
    await fireEvent.change(input);
    await waitFor(() => expect(lastEdit('Url')).toBe('https://api.x/{{known}}'));
  });

  it('url-input suggestions close on Escape and leave the text as typed', async () => {
    await mount(engine(request({ url: 'https://api.x/', path_params: [] })));
    await waitFor(() => expect(calls('vars_context').some((a) => (a as { requestId: string }).requestId === REQ)).toBe(true));
    const input = urlInput();
    input.focus();
    input.value = 'https://api.x/{{';
    await fireEvent.input(input);
    await waitFor(() => expect(one('template-suggest')).not.toBeNull());
    await fireEvent.keyDown(input, { key: 'Escape' });
    expect(one('template-suggest')).toBeNull();
    expect(input.value).toBe('https://api.x/{{');
  });

  it('AC-09.f: the value cells of the params and headers tables carry the same overlay', async () => {
    const initial = request({
      url: 'https://api.x/users',
      path_params: [],
      params: [{ key: 'q', value: '{{nope}}' }],
      headers: [{ key: 'X-A', value: '{{known}}' }],
    });
    await mount(engine(initial));
    const param = await reveal(kvRowSel('q'));
    await waitFor(() => expect(tokenIn(param, 'undefined', '{{nope}}')).toBeDefined());
    await fireEvent.click(await reveal('[data-testid="req-tab-headers"]'));
    const header = await reveal(kvRowSel('X-A'));
    await waitFor(() => expect(tokenIn(header, 'defined', '{{known}}')).toBeDefined());
  });

  it('AC-09.f: URL and header value tokens the engine flags in ctx.issues show as problems', async () => {
    const warn = (code: string, name: string) => ({ code, args: { name }, message: code });
    const ctx: VariableContext = {
      ...CTX,
      variables: [...CTX.variables, { name: 'loop', layer: 'global', value: '{{loop}}', prompt: false, secret: false }],
      issues: [
        { field: { type: 'url' }, start: 14, end: 23, diagnostic: warn('template.unknown_dynamic', '$nope') },
        { field: { type: 'header', index: 0, part: 'value' }, start: 0, end: 8, diagnostic: warn('template.recursion', 'loop') },
      ],
    };
    const initial = request({ url: 'https://api.x/{{$nope}}', path_params: [], headers: [{ key: 'X-A', value: '{{loop}}' }] });
    await mount(engine(initial, [], { vars_context: () => ctx }));
    await waitFor(() => expect(urlInput().value).toBe('https://api.x/{{$nope}}'));
    const url = urlInput().parentElement!;
    // The problem reads as the token's description; hovering shows it in the variable card.
    const described = (el: HTMLElement | undefined) => document.getElementById(el?.getAttribute('aria-describedby') ?? '')?.textContent;
    await waitFor(() => expect(described(tokenIn(url, 'undefined', '{{$nope}}'))).toContain('$nope'));
    await fireEvent.click(await reveal('[data-testid="req-tab-headers"]'));
    const header = await reveal(kvRowSel('X-A'));
    await waitFor(() => expect(tokenIn(header, 'undefined', '{{loop}}')).toBeDefined());
  });

  it('AC-09.i: the editor never interpolates; sending passes only (tab_id, id, prompt_answers)', async () => {
    const onsend = vi.fn(() => void responses.send('01HXEDITT00000000000000T1', REQ));
    const initial = request({ url: 'https://api.x/{{known}}', path_params: [], headers: [{ key: 'X-A', value: 'a' }] });
    await mount({ ...engine(initial), request_send: () => null }, { onsend });
    await waitFor(() => expect(urlInput().value).toBe('https://api.x/{{known}}'));
    await waitFor(() => expect(one('template-overlay')).not.toBeNull());

    await type(urlInput(), 'https://api.x/{{known}}/v2');
    await waitFor(() => expect(lastEdit('Url')).toBe('https://api.x/{{known}}/v2'));
    await fireEvent.click(await reveal('[data-testid="req-tab-headers"]'));
    await type(cell(await reveal(kvRowSel('X-A')), 'a'), '{{known}}');
    await waitFor(() => expect((lastEdit('Headers') as KeyValue_Serialize[] | undefined)?.[0]?.value).toBe('{{known}}'));

    await fireEvent.click(await reveal('[data-testid="send-button"]'));
    expect(onsend).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(calls('request_send').length).toBe(1));
    const sent = calls('request_send')[0] as Record<string, unknown>;
    expect(Object.keys(sent).sort()).toEqual(['id', 'promptAnswers', 'remember', 'tabId']);
    expect(sent.id).toBe(REQ);
    expect(JSON.stringify(edits())).not.toContain('K-value');
    responses.reset();
  });

  it('AC-11.b: the Headers tab shows the inherited-headers region of the request from request_inherited_headers', async () => {
    const inherited: InheritedHeader_Serialize[] = [
      { name: 'X-Team', value: 'core', origin: { kind: 'collection', id: '01HXEDITC00000000000000C1', name: 'Users' }, state: 'active' },
    ];
    await mount(engine(request({ headers: [{ key: 'Accept', value: 'x' }] }), [], { request_inherited_headers: () => inherited }));
    await fireEvent.click(await reveal('[data-testid="req-tab-headers"]'));
    const area = await reveal('[data-testid="inherited-headers"]');
    expect(calls('request_inherited_headers').some((a) => (a as { id: string }).id === REQ)).toBe(true);
    const rows = await waitFor(() => {
      const found = [...area.querySelectorAll<HTMLElement>('[data-testid="inherited-header-row"]')];
      expect(found).toHaveLength(1);
      return found;
    });
    expect(rows[0].textContent).toContain('X-Team');
    expect(rows[0].textContent).toContain('core');
    const origin = rows[0].querySelector('[data-testid="inherited-origin"]');
    expect(origin?.textContent?.trim()).toBe('Users');
    expect(origin?.getAttribute('title')).toBe('Collection: Users');
  });

  it('AC-09.f: form (urlencoded) and multipart text fields of the real body editor carry the template overlay', async () => {
    const { default: RealBodyEditor } = await vi.importActual<typeof import('../body/BodyEditor.svelte')>('../body/BodyEditor.svelte');
    const bodies = [
      { type: 'form_urlencoded', fields: [{ key: 'a', value: '{{nope}}' }, { key: 'b', value: '{{known}}' }] },
      {
        type: 'multipart',
        parts: [
          { name: 'a', value: { type: 'text', value: '{{nope}}' } },
          { name: 'b', value: { type: 'text', value: '{{known}}' } },
        ],
      },
    ];
    for (const body of bodies) {
      cleanup();
      mockCommands(engine({ ...request(), body } as Request_Serialize));
      render(RealBodyEditor, { id: REQ });
      await waitFor(() => {
        const root = one('body-editor');
        expect(root, body.type).not.toBeNull();
        expect(tokenIn(root!, 'undefined', '{{nope}}'), `${body.type} {{nope}}`).toBeDefined();
        expect(tokenIn(root!, 'defined', '{{known}}'), `${body.type} {{known}}`).toBeDefined();
      });
      expect(calls('vars_context').some((a) => (a as { requestId: string }).requestId === REQ)).toBe(true);
    }
  });

  it('AC-06.e: a request whose URL has an undefined {{nope}} is still sent (not blocked in the editor)', async () => {
    const onsend = vi.fn(() => void responses.send('01HXEDITT00000000000000T2', REQ));
    await mount({ ...engine(request({ url: 'https://api.x/{{nope}}', path_params: [] })), request_send: () => null }, { onsend });
    await waitFor(() => expect(urlInput().value).toBe('https://api.x/{{nope}}'));
    await waitFor(() => expect(calls('vars_context').length).toBeGreaterThan(0));
    const send = await reveal('[data-testid="send-button"]');
    expect((send as HTMLButtonElement).disabled).toBe(false);
    await fireEvent.click(send);
    expect(onsend).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(calls('request_send').length).toBe(1));
    expect((calls('request_send')[0] as { id: string }).id).toBe(REQ);
    responses.reset();
  });
});

describe('AC-10 auth tab', () => {
  const ALL_TYPES = ['inherit', 'none', 'basic', 'bearer', 'api_key', 'digest', 'oauth2', 'oauth1', 'aws_sigv4', 'jwt'];
  const FROM_USERS: InheritedAuth_Serialize = {
    auth: { type: 'basic', username: 'u', password: 'p' },
    owner: { kind: 'collection', id: '01HXEDITC00000000000000C1', name: 'Users' },
  };

  /** Mounts the editor on a request with `auth` and opens its Auth sub-tab; resolves with `auth-editor`. */
  async function authTab(auth: Request_Serialize['auth'], extra: Handlers = {}): Promise<HTMLElement> {
    await mount(engine(request({ auth }), [], extra));
    await fireEvent.click(await reveal('[data-testid="req-tab-auth"]'));
    return reveal('[data-testid="auth-editor"]');
  }

  function authType(root: ParentNode): HTMLSelectElement {
    const el = root.querySelector('[data-testid="auth-type"]');
    if (!(el instanceof HTMLSelectElement)) throw new Error('auth-type is not a select');
    return el;
  }

  function authField(key: string): HTMLInputElement {
    const el = [...document.querySelectorAll<HTMLElement>('[data-testid="auth-field"]')].find((f) => f.dataset.key === key);
    if (!el) throw new Error(`no auth-field ${key}`);
    return (el.matches('input, textarea, select') ? el : el.querySelector('input, textarea, select')) as HTMLInputElement;
  }

  function authEdits(): any[] {
    return edits()
      .filter((e) => 'Auth' in e)
      .map((e) => (e as Record<string, unknown>).Auth);
  }

  afterEach(() => setLang('en'));

  it('AC-10.a: the Auth tab shows auth-editor with every auth type and the request auth selected', async () => {
    const editor = await authTab({ type: 'bearer', token: 't' });
    expect([...authType(editor).options].map((o) => o.value)).toEqual(ALL_TYPES);
    expect(authType(editor).value).toBe('bearer');
  });

  it('AC-10.b: choosing Basic and typing username/password goes through request_edit {Auth}', async () => {
    const editor = await authTab({ type: 'none' });
    await fireEvent.change(authType(editor), { target: { value: 'basic' } });
    await waitFor(() => expect(authEdits().at(-1)).toMatchObject({ type: 'basic' }));
    expect((calls('request_edit').at(-1) as { id: string }).id).toBe(REQ);
    await type(await waitFor(() => authField('username')), 'alice');
    await waitFor(() => expect(authEdits().at(-1)).toMatchObject({ type: 'basic', username: 'alice' }));
    await type(authField('password'), 'p@ss');
    await waitFor(() => expect(authEdits().at(-1)).toMatchObject({ type: 'basic', username: 'alice', password: 'p@ss' }));
    expect(calls('request_send')).toEqual([]);
  });

  it('AC-10.b: the password field is a masked input with a template overlay', async () => {
    await authTab({ type: 'basic', username: 'u', password: '{{known}}' });
    const password = await waitFor(() => authField('password'));
    expect(password.tagName).toBe('INPUT');
    expect(password.type).toBe('password');
    await waitFor(() =>
      expect([...document.querySelectorAll<HTMLElement>('[data-testid="template-overlay"]')].some((o) => o.parentElement?.contains(password))).toBe(true),
    );
    expect(authField('username').type).not.toBe('password');
  });

  it('AC-10.c: Inherit shows auth-inherited from request_inherited_auth', async () => {
    await authTab({ type: 'inherit' }, { request_inherited_auth: () => FROM_USERS });
    const line = await reveal('[data-testid="auth-inherited"]');
    await waitFor(() => expect(line.textContent).toContain('Using Basic Auth from collection Users'));
    expect(calls('request_inherited_auth').some((a) => (a as { id: string }).id === REQ)).toBe(true);
  });

  it('AC-10.c: auth-inherited-open opens item-config-dialog of the owner item', async () => {
    await authTab(
      { type: 'inherit' },
      {
        request_inherited_auth: () => FROM_USERS,
        item_config_get: ({ id }: { id: string }) => ({ id, variables: [], headers: [], auth: { type: 'basic', username: 'u', password: 'p' }, revision: 1 }),
      },
    );
    await fireEvent.click(await reveal('[data-testid="auth-inherited-open"]'));
    await reveal('[data-testid="item-config-dialog"]');
    await waitFor(() => expect(calls('item_config_get').length).toBeGreaterThan(0));
    expect((calls('item_config_get').at(-1) as { id: string }).id).toBe(FROM_USERS.owner!.id);
  });

  it('AC-10.c: Inherit with no owner shows No auth', async () => {
    await authTab({ type: 'inherit' }, { request_inherited_auth: () => ({ auth: { type: 'none' }, owner: null }) });
    const line = await reveal('[data-testid="auth-inherited"]');
    await waitFor(() => expect(line.textContent).toContain('No auth'));
  });

  it('AC-10.c: the inherited line is translated in vi and keeps the collection name', async () => {
    setLang('vi');
    await authTab({ type: 'inherit' }, { request_inherited_auth: () => FROM_USERS });
    const line = await reveal('[data-testid="auth-inherited"]');
    await waitFor(() => expect(line.textContent).toContain('Users'));
    expect(line.textContent).not.toContain('Using Basic Auth from collection Users');
  });
});
