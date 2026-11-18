import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mockCommands } from '../../../test/ipc-mock';
import type { AutoHeader_Serialize, KeyValue_Serialize, RequestEdit_Deserialize, Request_Serialize } from '../../bindings';
import { t } from '../../i18n';
import RequestEditor from './RequestEditor.svelte';

// Body and settings panels are covered by their own tests; here they only need to exist as panels.
vi.mock('../body/BodyEditor.svelte', () => ({ default: () => {} }));
vi.mock('../request-settings/RequestSettings.svelte', () => ({ default: () => {} }));

type RequestTab = 'params' | 'auth' | 'headers' | 'body' | 'settings' | 'docs' | 'examples';

/** Shape of `./request-tabs.ts`, loaded lazily so a missing module fails each test instead of the file. */
interface RequestTabsModule {
  REQUEST_TABS: readonly RequestTab[];
  defaultTab(request: Request_Serialize): RequestTab;
  rememberedTab(id: string): RequestTab | undefined;
  rememberTab(id: string, tab: RequestTab): void;
}

const modules = import.meta.glob<RequestTabsModule>('./request-tabs.ts');

async function requestTabs(): Promise<RequestTabsModule> {
  const load = modules['./request-tabs.ts'];
  if (!load) throw new Error('editor/request-tabs.ts does not exist');
  return load();
}

const ORDER: RequestTab[] = ['params', 'auth', 'headers', 'body', 'settings', 'docs', 'examples'];
const LABEL: Record<RequestTab, string> = {
  params: 'editor-tab-params',
  auth: 'editor-tab-auth',
  headers: 'editor-tab-headers',
  body: 'editor-tab-body',
  settings: 'editor-tab-settings',
  docs: 'editor-tab-docs',
  examples: 'editor-tab-examples',
};

// The remembered sub-tab outlives an editor, so every test uses its own request ids.
let serial = 0;
function newId(): string {
  serial += 1;
  return `01HXREQTABS000000000000${String(serial).padStart(3, '0')}`;
}

function request(id: string, patch: Partial<Request_Serialize> = {}): Request_Serialize {
  return {
    id,
    name: 'Request',
    method: 'GET',
    url: 'https://api.x/users',
    params: [],
    path_params: [],
    headers: [],
    body: { type: 'none' },
    ...patch,
  };
}

function kv(key: string, value: string, enabled = true): KeyValue_Serialize {
  return { key, value, enabled };
}

function autoHeader(name: string): AutoHeader_Serialize {
  return { name, value: 'x', disabled: false, overridden: false };
}

/** Stands in for the engine for several requests; `request_edit` applies table edits. */
function engine(requests: Request_Serialize[], auto: AutoHeader_Serialize[] = []) {
  const current = new Map(requests.map((r) => [r.id, structuredClone(r)]));
  const draft = (id: string) => ({ request: structuredClone(current.get(id)!), dirty: false, conflict: null });
  mockCommands({
    request_get: ({ id }: { id: string }) => draft(id),
    request_edit: ({ id, edit }: { id: string; edit: RequestEdit_Deserialize }) => {
      const r = current.get(id)!;
      if ('Params' in edit && edit.Params) r.params = edit.Params as KeyValue_Serialize[];
      if ('Headers' in edit && edit.Headers) r.headers = edit.Headers as KeyValue_Serialize[];
      if ('Body' in edit && edit.Body) r.body = edit.Body as Request_Serialize['body'];
      return { ...draft(id), dirty: true };
    },
    request_auto_headers: () => auto,
    request_inherited_auth: () => ({ auth: { type: 'none' }, owner: null }),
  } as never);
}

function editorRoot(): HTMLElement {
  const root = document.querySelector<HTMLElement>('[data-testid="request-editor"]');
  if (!root) throw new Error('request-editor not rendered');
  return root;
}

function tablist(): HTMLElement {
  const lists = editorRoot().querySelectorAll<HTMLElement>('[role="tablist"]');
  if (lists.length !== 1) throw new Error(`expected one tablist in the editor, found ${lists.length}`);
  return lists[0];
}

function tab(key: RequestTab): HTMLElement {
  const el = tablist().querySelector<HTMLElement>(`[role="tab"][data-testid="req-tab-${key}"]`);
  if (!el) throw new Error(`req-tab-${key} missing`);
  return el;
}

function panel(): HTMLElement {
  const panels = editorRoot().querySelectorAll<HTMLElement>('[role="tabpanel"][data-testid="req-panel"]');
  if (panels.length !== 1) throw new Error(`expected one req-panel, found ${panels.length}`);
  return panels[0];
}

function selected(): RequestTab | undefined {
  const on = [...tablist().querySelectorAll<HTMLElement>('[role="tab"]')].filter((el) => el.getAttribute('aria-selected') === 'true');
  return on.length === 1 ? (on[0].dataset.testid?.replace('req-tab-', '') as RequestTab) : undefined;
}

function badge(key: RequestTab): string | null {
  return tab(key).querySelector('[data-testid="req-tab-count"]')?.textContent?.trim() ?? null;
}

function table(label: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-testid="kv-table"][aria-label="${label}"]`);
}

/** Renders the editor for `id` and waits for its sub-tabs. */
async function mount(id: string) {
  const view = render(RequestEditor, { id });
  await waitFor(() => tab('params'));
  return view;
}

async function choose(key: RequestTab) {
  await fireEvent.click(tab(key));
  await waitFor(() => expect(panel().dataset.tab).toBe(key));
}

afterEach(() => cleanup());

describe('request-tabs module', () => {
  it('lists the sub-tabs in display order', async () => {
    const { REQUEST_TABS } = await requestTabs();
    expect([...REQUEST_TABS]).toEqual(ORDER);
  });

  it('defaults to Body when the request has a body, otherwise Params', async () => {
    const { defaultTab } = await requestTabs();
    expect(defaultTab(request(newId(), { method: 'POST', body: { type: 'raw', lang: 'json', text: '{}' } }))).toBe('body');
    expect(defaultTab(request(newId(), { body: { type: 'none' } }))).toBe('params');
  });

  it('remembers the chosen sub-tab per request id, not on other ids', async () => {
    const { rememberTab, rememberedTab } = await requestTabs();
    const a = newId();
    const b = newId();
    expect(rememberedTab(a)).toBeUndefined();
    rememberTab(a, 'headers');
    expect(rememberedTab(a)).toBe('headers');
    expect(rememberedTab(b)).toBeUndefined();
    rememberTab(a, 'settings');
    expect(rememberedTab(a)).toBe('settings');
  });
});

describe('request editor sub-tabs', () => {
  it('shows one labelled tablist with Params, Auth, Headers, Body, Settings, Docs and Examples in order', async () => {
    const id = newId();
    engine([request(id)]);
    await mount(id);
    expect(tablist().getAttribute('aria-label')).toBe(t('editor-tabs-label'));
    const all = [...tablist().querySelectorAll<HTMLElement>('[role="tab"]')];
    expect(all.map((el) => el.dataset.testid)).toEqual(ORDER.map((k) => `req-tab-${k}`));
    for (const key of ORDER) expect(tab(key).textContent?.trim().startsWith(t(LABEL[key]))).toBe(true);
  });

  it('selects one tab with roving tabindex and shows only its panel, labelled by it', async () => {
    const id = newId();
    engine([request(id)]);
    await mount(id);
    for (const key of ['params', 'settings', 'headers'] as RequestTab[]) {
      if (key !== 'params') await choose(key);
      expect(selected()).toBe(key);
      for (const other of ORDER) {
        expect(tab(other).getAttribute('aria-selected')).toBe(String(other === key));
        expect(tab(other).getAttribute('tabindex')).toBe(other === key ? '0' : '-1');
      }
      const p = panel();
      expect(p.dataset.tab).toBe(key);
      expect(tab(key).id).not.toBe('');
      expect(p.id).not.toBe('');
      expect(p.getAttribute('aria-labelledby')).toBe(tab(key).id);
      expect(tab(key).getAttribute('aria-controls')).toBe(p.id);
    }
  });

  it('moves selection and focus with arrow keys (wrapping), Home and End', async () => {
    const id = newId();
    engine([request(id)]);
    await mount(id);
    const steps: [string, RequestTab][] = [
      ['ArrowRight', 'auth'],
      ['ArrowRight', 'headers'],
      ['ArrowRight', 'body'],
      ['ArrowRight', 'settings'],
      ['ArrowRight', 'docs'],
      ['ArrowRight', 'examples'],
      ['ArrowRight', 'params'],
      ['ArrowLeft', 'examples'],
      ['ArrowLeft', 'docs'],
      ['Home', 'params'],
      ['End', 'examples'],
      ['Home', 'params'],
      ['ArrowRight', 'auth'],
      ['ArrowLeft', 'params'],
    ];
    tab('params').focus();
    for (const [key, expected] of steps) {
      await fireEvent.keyDown(document.activeElement as HTMLElement, { key });
      await waitFor(() => expect(selected()).toBe(expected));
      expect(document.activeElement).toBe(tab(expected));
      expect(panel().dataset.tab).toBe(expected);
    }
  });

  it('renders only the selected panel content', async () => {
    const id = newId();
    engine([request(id, { url: 'https://api.x/users/:id', path_params: [{ key: 'id', value: '' }] })], [autoHeader('Host')]);
    await mount(id);

    expect(table(t('editor-params'))).not.toBeNull();
    expect(panel().querySelector('[data-testid="path-param-row"]')).not.toBeNull();
    expect(table(t('editor-headers'))).toBeNull();

    await choose('headers');
    expect(table(t('editor-headers'))).not.toBeNull();
    expect(table(t('editor-params'))).toBeNull();
    expect(document.querySelector('[data-testid="path-param-row"]')).toBeNull();
    expect(panel().querySelector('[data-testid="auto-headers-toggle"]')).not.toBeNull();

    await choose('auth');
    expect(panel().querySelector('[data-testid="auth-editor"]')).not.toBeNull();
    expect(document.querySelector('[data-testid="kv-table"]')).toBeNull();
    expect(document.querySelector('[data-testid="auto-headers-toggle"]')).toBeNull();

    for (const key of ['body', 'settings'] as RequestTab[]) {
      await choose(key);
      expect(document.querySelector('[data-testid="kv-table"]')).toBeNull();
      expect(document.querySelector('[data-testid="auto-headers-toggle"]')).toBeNull();
    }
  });

  it('counts enabled query rows plus path params on Params and enabled user headers on Headers', async () => {
    const id = newId();
    engine(
      [
        request(id, {
          url: 'https://api.x/users/:id',
          params: [kv('page', '1'), kv('size', '10'), kv('debug', '1', false)],
          path_params: [{ key: 'id', value: '' }],
          headers: [kv('A', '1'), kv('B', '1'), kv('C', '1'), kv('D', '1'), kv('E', '1')],
        }),
      ],
      [autoHeader('Host'), autoHeader('User-Agent'), autoHeader('Accept'), autoHeader('Accept-Encoding')],
    );
    await mount(id);
    await waitFor(() => expect(badge('params')).toBe(t('editor-tab-count', { count: 3 })));
    expect(badge('headers')).toBe(t('editor-tab-count', { count: 5 }));
  });

  it('shows no count when nothing is enabled, never on Body or Settings, and follows edits', async () => {
    const id = newId();
    engine([request(id, { params: [kv('off', '1', false)], headers: [kv('A', '1'), kv('B', '1')] })]);
    await mount(id);
    await waitFor(() => expect(badge('headers')).toBe(t('editor-tab-count', { count: 2 })));
    expect(badge('params')).toBeNull();
    expect(badge('body')).toBeNull();
    expect(badge('settings')).toBeNull();

    await choose('headers');
    const row = panel().querySelector<HTMLElement>('[data-testid="kv-row"][data-key="A"]')!;
    await fireEvent.click(row.querySelector<HTMLElement>('[data-testid="kv-toggle"]')!);
    await waitFor(() => expect(badge('headers')).toBe(t('editor-tab-count', { count: 1 })));
  });

  it('marks Body and Docs with a hidden-from-AT dot and a spoken suffix only when they hold content', async () => {
    const dot = (key: RequestTab) => tab(key).querySelector('[data-testid="req-tab-dot"]');
    const filled = newId();
    const empty = newId();
    engine([
      request(filled, { method: 'POST', body: { type: 'raw', lang: 'json', text: '{}' }, description: 'About' }),
      request(empty, { description: '  ' }),
    ]);
    await mount(filled);
    await waitFor(() => expect(dot('body')).not.toBeNull());
    expect(dot('docs')).not.toBeNull();
    expect(dot('body')?.getAttribute('aria-hidden')).toBe('true');
    expect(tab('docs').textContent).toContain(t('editor-tab-has-content'));
    for (const key of ['params', 'headers', 'settings', 'examples'] as const) expect(dot(key)).toBeNull();
    cleanup();
    await mount(empty);
    expect(dot('body')).toBeNull();
    expect(dot('docs')).toBeNull();
    expect(tab('body').textContent).not.toContain(t('editor-tab-has-content'));
  });

  it('opens on Body for a request with a body and on Params otherwise', async () => {
    const withBody = newId();
    const without = newId();
    engine([
      request(withBody, { method: 'POST', body: { type: 'raw', lang: 'json', text: '{}' } }),
      request(without),
    ]);
    await mount(withBody);
    expect(selected()).toBe('body');
    cleanup();
    await mount(without);
    expect(selected()).toBe('params');
  });

  it('keeps each request on its own sub-tab when the editor switches requests', async () => {
    const a = newId();
    const b = newId();
    engine([request(a), request(b, { method: 'POST', body: { type: 'raw', lang: 'json', text: '{}' } })]);
    const view = await mount(a);
    await choose('headers');

    await view.rerender({ id: b });
    await waitFor(() => expect(selected()).toBe('body'));

    await view.rerender({ id: a });
    await waitFor(() => expect(selected()).toBe('headers'));
    expect(panel().dataset.tab).toBe('headers');
  });

  it('a remembered choice beats the default rule when the request is opened again', async () => {
    const id = newId();
    engine([request(id, { method: 'POST', body: { type: 'raw', lang: 'json', text: '{}' } })]);
    await mount(id);
    expect(selected()).toBe('body');
    await choose('params');
    cleanup();

    await mount(id);
    expect(selected()).toBe('params');

    await choose('body');
    cleanup();
    await mount(id);
    expect(selected()).toBe('body');
  });

  it('collapses automatic headers behind a toggle', async () => {
    const id = newId();
    const auto = [autoHeader('Host'), autoHeader('User-Agent'), autoHeader('Accept')];
    engine([request(id)], auto);
    await mount(id);
    await choose('headers');
    const toggle = await waitFor(() => {
      const el = panel().querySelector<HTMLElement>('[data-testid="auto-headers-toggle"]');
      if (!el) throw new Error('auto-headers-toggle missing');
      return el;
    });
    expect(toggle.textContent?.trim()).toBe(t('editor-auto-headers-toggle', { count: 3 }));
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(document.querySelectorAll('[data-testid="auto-header-row"]')).toHaveLength(0);

    await fireEvent.click(toggle);
    await waitFor(() => expect(toggle.getAttribute('aria-expanded')).toBe('true'));
    expect(panel().querySelectorAll('[data-testid="auto-header-row"]')).toHaveLength(3);
  });

  it('has no automatic-headers toggle when there are none', async () => {
    const id = newId();
    engine([request(id, { headers: [kv('A', '1')] })]);
    await mount(id);
    await choose('headers');
    expect(table(t('editor-headers'))).not.toBeNull();
    expect(document.querySelector('[data-testid="auto-headers-toggle"]')).toBeNull();
  });

  it('renders every header row of a long table inside the panel', async () => {
    const id = newId();
    const headers = Array.from({ length: 30 }, (_, i) => kv(`X-Header-${i}`, String(i)));
    engine([request(id, { headers })]);
    await mount(id);
    await choose('headers');
    await waitFor(() => expect(panel().querySelectorAll('[data-testid="kv-row"]')).toHaveLength(30));
  });
});
