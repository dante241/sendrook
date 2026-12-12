// Response pane on the macOS design: section tabs ending in status, time and size; the narrow-pane
// rule hiding the size; the Body sub-bar (View as, filter field, actions, share menu); the find bar;
// the empty state before a send and the cancelled state.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ResponseView_Serialize } from '../../bindings';
import { registerCommands } from '../../commands';
import { setLang } from '../../i18n';
import { isMac } from '../../shortcuts';
import { responses } from '../../stores/responses';
import { settings } from '../../stores/settings';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import ResponseViewer from './ResponseViewer.svelte';

const dialog = vi.hoisted(() => ({ save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ save: dialog.save }));

const TAB = '01HXM4RRT00000000000000T1';
const REQ = '01HXM4RRR00000000000000R1';
// Node built-ins through `getBuiltinModule` (the UI has no Node types); vitest blanks CSS imports.
const builtin = (id: string) =>
  (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(id);
const { readFileSync } = builtin('node:fs') as { readFileSync(path: string, encoding: 'utf8'): string };
const { fileURLToPath } = builtin('node:url') as { fileURLToPath(url: string): string };
const { dirname, join } = builtin('node:path') as { dirname(p: string): string; join(...parts: string[]): string };
const CSS = readFileSync(join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'styles', 'components.css'), 'utf8');

function view(body: string, patch: Partial<ResponseView_Serialize> = {}): ResponseView_Serialize {
  const url = 'https://api.example.test/users';
  return {
    snapshot_id: '01HXM4RRS00000000000000S1',
    previous_snapshot_id: null,
    history_id: null,
    source: { type: 'live' },
    status: 200,
    reason: 'OK',
    version: 'HTTP/1.1',
    url,
    headers: [['content-type', 'application/json']],
    cookies: [],
    size: { headers: 120, wire: body.length, body: body.length },
    timing: { dns: 0, connect: 0, tls: 0, ttfb: 0, download: 0, total: 123_000 },
    redirects: [],
    tls: null,
    sent: { method: 'GET', url, version: 'HTTP/1.1', headers: [], body_size: 0 },
    encoding: null,
    body: { len: body.length, mime: 'application/json', is_text: true, wire_len: null },
    warnings: [],
    ...patch,
  };
}

function backend(body: string) {
  const bytes = new TextEncoder().encode(body);
  const lines = body.split('\n');
  mockCommands({
    settings_get: () => ({ revision: 0, settings: { language: 'en', display_limit_bytes: 2 * 1024 * 1024, shortcuts: {} } }),
    request_send: () => null,
    response_close: () => null,
    example_list: () => [],
    response_text: ({ start, count }: { start: number; count: number }) => ({
      start,
      lines: lines.slice(start, start + count),
      total_lines: lines.length,
    }),
    response_bytes: ({ offset, len }: { offset: number; len: number }) =>
      btoa(String.fromCharCode(...bytes.slice(offset, offset + len))),
    response_search: () => [],
    response_save: () => 7,
  });
}

function one(root: ParentNode, id: string): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

async function find(root: ParentNode, id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(root, id);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

async function mounted() {
  await settings.load(null);
  return render(ResponseViewer, { tabId: TAB, requestId: REQ, onsaveexample: () => {} });
}

/** Renders the viewer of a tab whose send completes with `v`, whose body is `body`. */
async function open(body: string, patch: Partial<ResponseView_Serialize> = {}) {
  backend(body);
  const r = await mounted();
  await responses.send(TAB, REQ);
  await emitEvent(`response://${TAB}`, { Completed: view(body, patch) });
  await find(r.container, 'status-badge');
  return r.container;
}

beforeEach(() => {
  responses.reset();
  setLang('en');
});

afterEach(() => {
  cleanup();
  responses.reset();
  setLang('en');
});

describe('response tabs and status', () => {
  it('lists Body, Headers, Cookies, Sent, Timeline, Tests, then 200 OK, 123 ms and 1.2 KB at the end of the row', async () => {
    const c = await open('x'.repeat(1234));
    const row = await find(c, 'response-tabs');
    const tabs = [...row.querySelectorAll<HTMLElement>('[role="tab"]')];
    expect(tabs.map((b) => b.dataset.testid)).toEqual(
      ['body', 'headers', 'cookies', 'sent', 'timeline', 'tests'].map((k) => `resp-tab-${k}`),
    );
    expect(tabs.map(text)).toEqual(['Body', 'Headers1', 'Cookies', 'Sent', 'Timeline', 'Tests']);

    const badge = one(row, 'status-badge')!;
    expect(text(badge)).toBe('200 OK');
    expect(badge.matches('.st.ok')).toBe(true);
    expect(text(one(row, 'resp-time'))).toBe('123 ms');
    expect(text(one(row, 'resp-size'))).toBe('1.2 KB');
    for (const id of ['status-badge', 'resp-time', 'resp-size']) {
      expect(tabs.at(-1)!.compareDocumentPosition(one(row, id)!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    }
  });

  it.for([
    [302, 'Found', 'ok'],
    [404, 'Not Found', 'warn'],
    [503, 'Service Unavailable', 'err'],
  ] as const)('status %i reads as %s %s', async ([status, reason, tone], { expect }) => {
    const c = await open('{}', { status, reason });
    const badge = one(c, 'status-badge')!;
    expect(text(badge)).toBe(`${status} ${reason}`);
    expect(badge.classList.contains(tone)).toBe(true);
  });

  it('a tab switches the section below the row', async () => {
    const c = await open('{}');
    await fireEvent.click(one(c, 'resp-tab-headers')!);
    await find(c, 'resp-headers-row');
    expect(one(c, 'resp-tab-headers')!.getAttribute('aria-selected')).toBe('true');
    expect(one(c, 'response-body')).toBeNull();
  });
});

describe('narrow pane', () => {
  it('components.css hides the size below 640px and makes the pane a size container', async () => {
    const narrow = /@container \(max-width: 640px\) \{\s*\.rstat \.sz \{\s*display: none;\s*\}/;
    expect(CSS).toMatch(narrow);
    expect(CSS).toMatch(/\n\.pane \{\s*container-type: inline-size;\s*\}/);

    const c = await open('{}');
    const size = one(c, 'resp-size')!;
    expect(size.classList.contains('sz')).toBe(true);
    expect(size.closest('.rstat')).not.toBeNull();
    expect(one(c, 'response-viewer')!.classList.contains('pane')).toBe(true);
  });
});

describe('body sub-bar', () => {
  it('"View as" offers Pretty, Raw, Preview, Hex; views this body cannot use are disabled', async () => {
    const c = await open('{"a":1}');
    const pop = (await find(c, 'resp-view')) as HTMLSelectElement;
    expect([...pop.options].map((o) => [o.value, o.textContent, o.disabled])).toEqual([
      ['pretty', 'Pretty', false],
      ['raw', 'Raw', false],
      ['preview', 'Preview', true],
      ['hex', 'Hex', false],
    ]);
    expect(pop.closest('.pop.plain.sm')).not.toBeNull();
    await fireEvent.change(pop, { target: { value: 'raw' } });
    await waitFor(() => expect(text(one(c, 'response-body'))).toContain('{"a":1}'));
  });

  it('the filter field is a mono search field in the sub-bar', async () => {
    const c = await open('{"a":1}');
    const input = await find(c, 'resp-filter-input');
    expect(input.closest('.search.mono')).not.toBeNull();
    expect(input.closest('.bar.sub')).not.toBeNull();
  });

  it.for([
    ['resp-copy', 'copy'],
    ['resp-save', 'arrow-down-to-line'],
    ['resp-save-example', 'bookmark'],
    ['resp-compare', 'arrow-left-right'],
    ['resp-share', 'share'],
  ] as const)('%s is an icon action with %s', async ([id, icon], { expect }) => {
    const c = await open('{"a":1}');
    const button = await find(c, id);
    expect(button.closest('.bar.sub .acts')).not.toBeNull();
    expect(button.querySelector(`svg.lucide-${icon}`)).not.toBeNull();
    expect(button.getAttribute('aria-label')).not.toBe('');
  });

  it('the compare action shows the compare choice', async () => {
    const c = await open('{"a":1}');
    expect(one(c, 'resp-compare-with')).toBeNull();
    await fireEvent.click(one(c, 'resp-compare')!);
    await find(c, 'resp-compare-with');
    expect(one(c, 'resp-compare')!.getAttribute('aria-pressed')).toBe('true');
  });
});

describe('share menu', () => {
  const options = (c: HTMLElement) => [...one(c, 'resp-share-menu')!.querySelectorAll<HTMLElement>('[role="option"]')];

  async function pick(c: HTMLElement, id: string) {
    await fireEvent.click(one(c, 'resp-share')!);
    await fireEvent.click(one(await find(c, 'resp-share-menu'), id)!);
    await waitFor(() => expect(one(c, 'resp-share-menu')).toBeNull());
  }

  it('lists Copy as cURL, Copy response, Save response…, Code snippet… and each runs its action', async () => {
    const curl = vi.fn();
    const snippet = vi.fn();
    const stop = registerCommands({ 'copy-curl': { run: curl }, 'request-code': { run: snippet } });
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    dialog.save.mockResolvedValue('/tmp/users.json');
    try {
      const c = await open('{"a":1}');
      const share = await find(c, 'resp-share');
      expect(share.getAttribute('aria-expanded')).toBe('false');
      await fireEvent.click(share);
      await find(c, 'resp-share-menu');
      expect(share.getAttribute('aria-expanded')).toBe('true');
      expect(options(c).map(text)).toEqual(['Copy as cURL', 'Copy response', 'Save response…', 'Code snippet…']);
      expect(options(c).some((o) => o.getAttribute('aria-disabled') === 'true')).toBe(false);
      await fireEvent.click(share);
      await waitFor(() => expect(one(c, 'resp-share-menu')).toBeNull());

      await pick(c, 'resp-share-copy-curl');
      await waitFor(() => expect(curl).toHaveBeenCalledTimes(1));
      await pick(c, 'resp-share-copy');
      await waitFor(() => expect(writeText).toHaveBeenCalledWith('{"a":1}'));
      await pick(c, 'resp-share-save');
      await waitFor(() => expect(calls('response_save')).toContainEqual({ tabId: TAB, path: '/tmp/users.json' }));
      await pick(c, 'resp-share-request-code');
      await waitFor(() => expect(snippet).toHaveBeenCalledTimes(1));
      expect(curl).toHaveBeenCalledTimes(1);
    } finally {
      stop();
    }
  });

  it('a request command that cannot run now is listed disabled and picking it does nothing', async () => {
    const curl = vi.fn();
    const stop = registerCommands({ 'copy-curl': { run: curl, available: () => ({ enabled: false }) } });
    try {
      const c = await open('{"a":1}');
      await fireEvent.click(await find(c, 'resp-share'));
      const item = one(await find(c, 'resp-share-menu'), 'resp-share-copy-curl')!;
      expect(item.getAttribute('aria-disabled')).toBe('true');
      await fireEvent.click(item);
      expect(curl).not.toHaveBeenCalled();
    } finally {
      stop();
    }
  });

  it('arrow keys move through the items, Enter picks one, Escape and a click outside close it', async () => {
    const curl = vi.fn();
    const snippet = vi.fn();
    const stop = registerCommands({ 'copy-curl': { run: curl }, 'request-code': { run: snippet } });
    try {
      const c = await open('{"a":1}');
      const share = await find(c, 'resp-share');
      await fireEvent.click(share);
      await find(c, 'resp-share-menu');
      await fireEvent.keyDown(share, { key: 'ArrowUp' });
      expect(options(c).findIndex((o) => o.classList.contains('on'))).toBe(3);
      await fireEvent.keyDown(share, { key: 'Enter' });
      await waitFor(() => expect(snippet).toHaveBeenCalledTimes(1));
      expect(one(c, 'resp-share-menu')).toBeNull();

      await fireEvent.click(share);
      await find(c, 'resp-share-menu');
      await fireEvent.keyDown(share, { key: 'Escape' });
      await waitFor(() => expect(one(c, 'resp-share-menu')).toBeNull());

      await fireEvent.click(share);
      await find(c, 'resp-share-menu');
      await fireEvent.pointerDown(one(c, 'response-body')!);
      await waitFor(() => expect(one(c, 'resp-share-menu')).toBeNull());
      expect(curl).not.toHaveBeenCalled();
    } finally {
      stop();
    }
  });
});

describe('find bar', () => {
  it('Mod+F opens it with regex, "n of m", previous / next and Done', async () => {
    const c = await open('{"a":"x","b":"x"}');
    await waitFor(() => expect(text(one(c, 'response-body'))).toContain('"b"'));
    await fireEvent.keyDown(one(c, 'response-viewer')!, { key: 'f', code: 'KeyF', metaKey: isMac(), ctrlKey: !isMac() });
    const input = (await find(c, 'resp-search')) as HTMLInputElement;
    expect(one(c, 'resp-search-regex')).not.toBeNull();

    await fireEvent.input(input, { target: { value: 'x' } });
    const count = () => text(one(c, 'resp-search-count'));
    await waitFor(() => expect(count()).toBe('1 of 2'));
    await fireEvent.click(one(c, 'resp-search-next')!);
    await waitFor(() => expect(count()).toBe('2 of 2'));
    await fireEvent.click(one(c, 'resp-search-next')!);
    await waitFor(() => expect(count()).toBe('1 of 2'));
    await fireEvent.click(one(c, 'resp-search-prev')!);
    await waitFor(() => expect(count()).toBe('2 of 2'));

    await fireEvent.input(input, { target: { value: 'nothing' } });
    await waitFor(() => expect(count()).toBe('0 of 0'));

    expect(text(one(c, 'resp-search-done'))).toBe('Done');
    await fireEvent.click(one(c, 'resp-search-done')!);
    await waitFor(() => expect(one(c, 'resp-search')).toBeNull());
  });
});

describe('empty and cancelled', () => {
  it('before a send the pane shows the empty state with the send shortcut', async () => {
    backend('');
    const { container } = await mounted();
    const empty = await find(container, 'resp-empty');
    expect(empty.classList.contains('empty')).toBe(true);
    expect(text(empty)).toContain('No response yet');
    await waitFor(() => expect(text(empty)).toContain(isMac() ? '⌘↵' : 'Ctrl+↵'));
    expect(one(container, 'response-tabs')).toBeNull();
  });

  it('a cancelled send shows the cancelled state and no status', async () => {
    backend('');
    const { container } = await mounted();
    await responses.send(TAB, REQ);
    await emitEvent(`response://${TAB}`, 'Cancelled');
    await find(container, 'resp-cancelled');
    expect(one(container, 'status-badge')).toBeNull();
    expect(one(container, 'response-tabs')).toBeNull();
  });
});
