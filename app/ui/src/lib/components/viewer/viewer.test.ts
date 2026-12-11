import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CookieInfo_Serialize, ResponseView_Serialize, SearchQuery, TextMode } from '../../bindings';
import { setLang, t, tCode } from '../../i18n';
import type { CommandName } from '../../ipc';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { isMac } from '../../shortcuts';
import { responses } from '../../stores/responses';
import { settings } from '../../stores/settings';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import ResponseViewer from './ResponseViewer.svelte';

const dialog = vi.hoisted(() => ({ save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ save: dialog.save }));

// The native menu backend, so closing the open menu on unmount is observable.
const native = vi.hoisted(() => ({ menus: [] as { popup: () => Promise<void>; close: () => Promise<void> }[] }));
vi.mock('@tauri-apps/api/menu', () => ({
  Menu: {
    new: vi.fn(async () => {
      const menu = { popup: vi.fn(async () => {}), close: vi.fn(async () => {}) };
      native.menus.push(menu);
      return menu;
    }),
  },
  CheckMenuItem: { new: vi.fn(async () => ({ close: vi.fn(async () => {}) })) },
}));

const TAB = '01HXVIEWT00000000000000T1';
const REQ = '01HXVIEWR00000000000000R1';
const MB = 1024 * 1024;

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

/** Line source of a body in one text mode. */
interface Lines {
  total: number;
  line: (i: number) => string;
}

function linesOf(text: string): Lines {
  const all = text.split('\n');
  return { total: all.length, line: (i) => all[i] };
}

/** Raw and pretty line sources plus the bytes of a response body. */
interface Body {
  bytes: Uint8Array;
  raw: Lines;
  pretty: Lines;
}

function textBody(text: string, mime: string | null): Body {
  let pretty = text;
  if (mime?.includes('json') && text) pretty = JSON.stringify(JSON.parse(text), null, 2);
  return { bytes: new TextEncoder().encode(text), raw: linesOf(text), pretty: linesOf(pretty) };
}

function binaryBody(bytes: number[]): Body {
  const empty = { total: 0, line: () => '' };
  return { bytes: new Uint8Array(bytes), raw: empty, pretty: empty };
}

function base64(bytes: Uint8Array): string {
  let s = '';
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s);
}

function view(o: {
  status?: number;
  reason?: string;
  mime: string | null;
  isText?: boolean;
  len: number;
  totalUs?: number;
  headers?: [string, string][];
  cookies?: CookieInfo_Serialize[];
}): ResponseView_Serialize {
  const url = 'https://api.example.test/users';
  return {
    snapshot_id: '01HXVIEWS00000000000000S1',
    previous_snapshot_id: null,
    history_id: null,
    source: { type: 'live' },
    status: o.status ?? 200,
    reason: o.reason ?? 'OK',
    version: 'HTTP/1.1',
    url,
    headers: o.headers ?? (o.mime ? [['content-type', o.mime]] : []),
    cookies: o.cookies ?? [],
    size: { headers: 120, wire: o.len, body: o.len },
    timing: { dns: 0, connect: 0, tls: 0, ttfb: 0, download: 0, total: o.totalUs ?? 5000 },
    redirects: [],
    tls: null,
    sent: { method: 'GET', url, version: 'HTTP/1.1', headers: [], body_size: 0 },
    encoding: null,
    body: { len: o.len, mime: o.mime, is_text: o.isText ?? true, wire_len: null },
    warnings: [],
  };
}

function escapeRegex(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/** Engine double for the response commands, serving `body` in pages and searching it per mode. */
function backend(body: Body, limit: number, extra: Handlers = {}) {
  const linesFor = (mode: TextMode) => (mode === 'Pretty' ? body.pretty : body.raw);
  mockCommands({
    // D38: settings_get returns a SettingsSnapshot (settings + revision).
    settings_get: () => ({ revision: 0, settings: {
      language: 'en',
      theme: 'System',
      editor_font: null,
      editor_font_size: 13,
      ui_zoom_pct: 100,
      layout: {},
      defaults: {},
      ca_cert_path: null,
      display_limit_bytes: limit,
      allow_outside_workspace: false,
      recent_workspaces: [],
    } }),
    request_send: () => null,
    response_close: () => null,
    response_text: ({ mode, start, count }: { mode: TextMode; start: number; count: number }) => {
      const src = linesFor(mode);
      const end = Math.min(src.total, start + count);
      const lines: string[] = [];
      for (let i = start; i < end; i++) lines.push(src.line(i));
      return { start, lines, total_lines: src.total };
    },
    response_bytes: ({ offset, len }: { offset: number; len: number }) =>
      base64(body.bytes.slice(offset, offset + len)),
    response_search: ({ query }: { query: SearchQuery }) => {
      const src = linesFor(query.mode);
      const re = new RegExp(query.regex ? query.pattern : escapeRegex(query.pattern), query.case_sensitive ? 'g' : 'gi');
      const hits: { line: number; start: number; end: number }[] = [];
      for (let i = 0; i < src.total; i++) {
        for (const m of src.line(i).matchAll(re)) {
          if (m[0].length) hits.push({ line: i, start: m.index!, end: m.index! + m[0].length });
        }
      }
      return hits;
    },
    response_save: () => body.bytes.length,
    ...extra,
  });
}

/** Renders the viewer of a tab whose send completes with `v`, served by `body`. */
async function open(v: ResponseView_Serialize, body: Body, o: { limit?: number; lang?: string; extra?: Handlers } = {}) {
  backend(body, o.limit ?? 2 * MB, o.extra);
  await settings.load(null);
  if (o.lang) setLang(o.lang);
  const r = render(ResponseViewer, { tabId: TAB, requestId: REQ, onsaveexample: () => {} });
  await responses.send(TAB, REQ);
  await emitEvent(`response://${TAB}`, { Completed: v });
  await waitFor(() => expect(byId(r.container, 'status-badge')).not.toBeNull());
  return r;
}

function byId(root: ParentNode, id: string): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

function allById(root: ParentNode, id: string): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
}

async function find(root: ParentNode, id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = byId(root, id);
    expect(el).not.toBeNull();
    return el!;
  });
}

const CLICKABLE = 'button, [role="button"], [role="tab"], a, summary, [tabindex], [aria-controls]';
const ROWS = '[data-testid="resp-headers-row"], [data-testid="cookie-row"], [data-testid="virtual-row"]';

/**
 * Clicks untried controls (no testid, outside rows) until an element with `id` is shown; sections may
 * not be visible together and how they are switched is not fixed.
 */
async function reveal(root: HTMLElement, id: string): Promise<HTMLElement> {
  const tried = new Set<Element>();
  for (let i = 0; i < 100 && !byId(root, id); i++) {
    const next = [...root.querySelectorAll<HTMLElement>(CLICKABLE)].find(
      (el) => !tried.has(el) && (!el.dataset.testid || el.getAttribute('role') === 'tab') && !el.closest(ROWS),
    );
    if (!next) break;
    tried.add(next);
    await fireEvent.click(next);
  }
  return find(root, id);
}

/** Picks `mode` in the "View as" pop-up. */
async function viewAs(root: HTMLElement, mode: string) {
  await fireEvent.change(await find(root, 'resp-view'), { target: { value: mode } });
}

/** Tone of the status pill: `ok`, `warn` or `err`. */
function tone(badge: HTMLElement): string | undefined {
  return ['ok', 'warn', 'err'].find((c) => badge.classList.contains(c));
}

/** Element directly holding the first text node that contains `s`. */
function textHolder(root: Element, s: string): Element {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (n.textContent?.includes(s) && n.parentElement) return n.parentElement;
  }
  throw new Error(`no text ${s}`);
}

function commonAncestor(a: Element, b: Element): Element {
  let n: Element | null = a;
  while (n && !n.contains(b)) n = n.parentElement;
  return n!;
}

/** Cell-level rendering of a row with its own name/value replaced, so rows of different cookies compare. */
function cells(row: HTMLElement, name: string, value: string): string[] {
  const leaves = [...row.querySelectorAll<HTMLElement>('*')].filter((e) => e.children.length === 0);
  return leaves.map((leaf) => {
    let t = (leaf.textContent ?? '').trim().split(name).join('NAME');
    if (t === value) t = 'VALUE';
    t = t.split(`=${value}`).join('=VALUE');
    const attrs = [...leaf.attributes].map((a) => `${a.name}=${a.value.split(name).join('NAME')}`).join(' ');
    const checked = leaf instanceof HTMLInputElement ? String(leaf.checked) : '';
    return `${leaf.tagName}[${attrs}]${checked}:${t}`;
  });
}

function text(root: Element): string {
  return root.textContent ?? '';
}

function compactHex(root: Element): string {
  return text(root).toLowerCase().replace(/\s+/g, '');
}

function json1536(): string {
  const shell = '{"pad":""}';
  return `{"pad":"${'x'.repeat(1536 - shell.length)}"}`;
}

beforeEach(() => {
  responses.reset();
  dialog.save.mockReset();
});

afterEach(() => {
  cleanup();
  responses.reset();
  setLang('en');
});

describe('AC-06.e response warnings', () => {
  const ARGS = { name: 'nope', field: 'url' };
  const UNDEFINED = { code: 'template.undefined', args: ARGS, message: 'Variable nope is not defined' };

  function withWarnings(warnings: ResponseView_Serialize['warnings']): ResponseView_Serialize {
    return { ...view({ mime: 'text/plain', len: 2 }), warnings };
  }

  function items(block: HTMLElement): HTMLElement[] {
    return allById(block, 'response-warning');
  }

  /** Whether the warning element shows `value`: in its text or as an attribute value of it or a descendant. */
  function shows(el: HTMLElement, value: string): boolean {
    if (text(el).includes(value)) return true;
    return [el, ...el.querySelectorAll('*')].some((e) => [...e.attributes].some((a) => a.value === value));
  }

  it('AC-06.e a response sent with an undefined variable still shows, with its warning (name + field) via tCode (en)', async () => {
    const { container } = await open(withWarnings([UNDEFINED]), textBody('ok', 'text/plain'));
    expect(byId(container, 'status-badge')).not.toBeNull();
    const block = await reveal(container, 'response-warnings');
    expect(t('viewer-warnings')).not.toBe('viewer-warnings');
    expect(text(block)).toContain(t('viewer-warnings'));
    const shown = items(block);
    expect(shown).toHaveLength(1);
    expect(shown[0].dataset.code).toBe('template.undefined');
    expect(text(shown[0])).toContain(tCode('template.undefined', ARGS));
    expect(text(shown[0])).toContain('nope');
    expect(shows(shown[0], 'url'), 'field of the warning').toBe(true);
  });

  it('AC-06.e the warning (name + field) follows vi via tCode', async () => {
    const { container } = await open(withWarnings([UNDEFINED]), textBody('ok', 'text/plain'), { lang: 'vi' });
    expect(byId(container, 'status-badge')).not.toBeNull();
    const block = await reveal(container, 'response-warnings');
    await waitFor(() => expect(text(block)).toContain(t('viewer-warnings')));
    const shown = items(block);
    expect(shown).toHaveLength(1);
    expect(text(shown[0])).toContain(tCode('template.undefined', ARGS));
    expect(text(shown[0])).toContain('nope');
    expect(shows(shown[0], 'url'), 'field of the warning').toBe(true);
  });

  it('AC-06.e each warning is its own response-warning, in order, with its code', async () => {
    const second = { code: 'template.unknown_dynamic', args: { name: '$nope', field: 'header.value' }, message: 'x' };
    const { container } = await open(withWarnings([UNDEFINED, UNDEFINED, second]), textBody('ok', 'text/plain'));
    const shown = items(await reveal(container, 'response-warnings'));
    expect(shown.map((el) => el.dataset.code)).toEqual(['template.undefined', 'template.undefined', 'template.unknown_dynamic']);
    expect(text(shown[2])).toContain(tCode('template.unknown_dynamic', second.args));
    expect(shows(shown[2], 'header.value'), 'field of the warning').toBe(true);
  });

  it('AC-06.e the field of a warning is a translated label, not the raw engine label (en and vi)', async () => {
    const w = { code: 'template.undefined', args: { name: 'nope', field: 'header.value', index: '0' }, message: 'x' };
    for (const lang of ['en', 'vi'] as const) {
      const { container, unmount } = await open(withWarnings([w]), textBody('ok', 'text/plain'), { lang });
      const shown = items(await reveal(container, 'response-warnings'))[0];
      const label = t('viewer-warning-field-header-value');
      expect(label).not.toBe('viewer-warning-field-header-value');
      expect(text(shown)).toContain(label);
      expect(text(shown)).not.toContain('header.value');
      unmount();
      responses.reset();
    }
  });

  it('AC-06.e no response-warnings block when there are no warnings; the response still renders', async () => {
    const { container } = await open(withWarnings([]), textBody('ok', 'text/plain'));
    expect(byId(container, 'status-badge')).not.toBeNull();
    await new Promise((r) => setTimeout(r, 50));
    expect(byId(container, 'response-warnings')).toBeNull();
    expect(byId(container, 'response-warning')).toBeNull();
  });

  it('AC-06.e a non-ASCII variable name in a warning is shown verbatim (en and vi)', async () => {
    const args = { name: 'mã_é😀', field: 'header.value', index: '0' };
    const w = { code: 'template.undefined', args, message: 'x' };
    for (const lang of ['en', 'vi'] as const) {
      const { container, unmount } = await open(withWarnings([w]), textBody('ok', 'text/plain'), { lang });
      const shown = items(await reveal(container, 'response-warnings'));
      expect(shown).toHaveLength(1);
      expect(tCode('template.undefined', args)).not.toBe('template.undefined');
      expect(text(shown[0])).toContain(tCode('template.undefined', args));
      expect(text(shown[0])).toContain('mã_é😀');
      expect(shows(shown[0], 'header.value')).toBe(true);
      unmount();
      responses.reset();
    }
  });
});

describe('status line', () => {
  it('shows status with its class, time and size in en and vi', async () => {
    const body = json1536();
    const v = view({ mime: 'application/json', len: 1536, totalUs: 120_000 });

    const en = await open(v, textBody(body, 'application/json'));
    const badge = byId(en.container, 'status-badge')!;
    expect(tone(badge)).toBe('ok');
    expect(text(badge).trim()).toBe('200 OK');
    expect(text(byId(en.container, 'resp-time')!)).toContain('120 ms');
    expect(text(byId(en.container, 'resp-size')!)).toContain('1.5 KB');
    cleanup();
    responses.reset();

    const vi_ = await open(v, textBody(body, 'application/json'), { lang: 'vi' });
    await waitFor(() => expect(text(byId(vi_.container, 'resp-size')!)).toContain('1,5 KB'));
  });

  it('tones 404 as a warning and 302 as done', async () => {
    const notFound = await open(
      view({ status: 404, reason: 'Not Found', mime: 'text/plain', len: 9 }),
      textBody('not found', 'text/plain'),
    );
    expect(tone(byId(notFound.container, 'status-badge')!)).toBe('warn');
    cleanup();
    responses.reset();

    const found = await open(view({ status: 302, reason: 'Found', mime: null, len: 0 }), textBody('', null));
    expect(tone(byId(found.container, 'status-badge')!)).toBe('ok');
  });

  it('shows the empty state for an empty body', async () => {
    const { container } = await open(view({ status: 204, reason: 'No Content', mime: null, len: 0 }), textBody('', null));
    expect(tone(byId(container, 'status-badge')!)).toBe('ok');
    await find(container, 'resp-body-empty');
  });

  it('shows the cancelled state when the send is cancelled', async () => {
    backend(textBody('', null), 2 * MB);
    await settings.load(null);
    const { container } = render(ResponseViewer, { tabId: TAB, requestId: REQ, onsaveexample: () => {} });
    await responses.send(TAB, REQ);
    await emitEvent(`response://${TAB}`, 'Cancelled');
    await find(container, 'resp-cancelled');
    expect(byId(container, 'status-badge')).toBeNull();
  });
});

describe('body views', () => {
  // `tags` holds an object, so it gets a row per item (short arrays of plain values stay on one line).
  const RAW = '{"name":"alphaval","tags":[{"x":"xval"},"yval"]}';
  const jsonView = () => view({ mime: 'application/json', len: RAW.length, totalUs: 120_000 });

  it('pretty is a collapsible JSON tree with line numbers', async () => {
    const { container } = await open(jsonView(), textBody(RAW, 'application/json'));
    await viewAs(container, 'pretty');
    await waitFor(() => {
      expect(text(container)).toContain('alphaval');
      expect(text(container)).toContain('xval');
    });

    // The body holds no digits: line numbers show as cells reading 1, 2, 3 or as a gutter reading 1 2 3….
    const exact = (n: string) => [...container.querySelectorAll('*')].some((el) => el.textContent?.trim() === n);
    const gutter = [...container.querySelectorAll('*')].some((el) =>
      (el.textContent ?? '').replace(/\s+/g, '').startsWith('123'),
    );
    expect(gutter || ['1', '2', '3'].every(exact)).toBe(true);

    // Fold controls are found by effect, only inside the tree: the smallest element holding both the
    // `tags` key and its child `xval`. Folding hides the child but keeps the key; a second click restores it.
    const tree = commonAncestor(textHolder(container, 'tags'), textHolder(container, 'xval'));
    let folded = false;
    for (const candidate of [...tree.querySelectorAll<HTMLElement>('*')]) {
      if (!candidate.isConnected) continue;
      const before = text(tree);
      await fireEvent.click(candidate);
      if (!text(container).includes('xval') && text(container).includes('tags')) {
        await fireEvent.click(candidate);
        await waitFor(() => expect(text(container)).toContain('xval'));
        folded = true;
        break;
      }
      // Undo any other change (e.g. folding the whole object) before trying the next element.
      if (text(tree) !== before && candidate.isConnected) await fireEvent.click(candidate);
    }
    expect(folded).toBe(true);
  });

  it('raw shows the body text as received', async () => {
    const { container } = await open(jsonView(), textBody(RAW, 'application/json'));
    await viewAs(container, 'raw');
    await waitFor(() => expect(text(container)).toContain(RAW));
  });

  it('previews html in a sandboxed iframe without scripts', async () => {
    const html = '<html><body><script>document.title = "x"</script><p>hello</p></body></html>';
    const { container } = await open(view({ mime: 'text/html', len: html.length }), textBody(html, 'text/html'));
    await viewAs(container, 'preview');
    const frame = await find(container, 'preview-frame');
    expect(frame.tagName).toBe('IFRAME');
    const sandbox = frame.getAttribute('sandbox');
    expect(sandbox).not.toBeNull();
    expect(sandbox!).not.toContain('allow-scripts');
  });

  it('previews png through a blob: url', async () => {
    const createObjectURL = vi.fn(() => 'blob:mock-image');
    Object.defineProperty(URL, 'createObjectURL', { value: createObjectURL, configurable: true, writable: true });
    Object.defineProperty(URL, 'revokeObjectURL', { value: vi.fn(), configurable: true, writable: true });
    const png = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00];
    const { container } = await open(view({ mime: 'image/png', isText: false, len: png.length }), binaryBody(png));
    await viewAs(container, 'preview');
    const img = await find(container, 'preview-img');
    expect(img.tagName).toBe('IMG');
    expect(img.getAttribute('src')!.startsWith('blob:')).toBe(true);
  });

  it('shows octet-stream as hex', async () => {
    const bytes = [0xde, 0xad, 0xbe, 0xef, 0x00, 0x7f];
    const { container } = await open(
      view({ mime: 'application/octet-stream', isText: false, len: bytes.length }),
      binaryBody(bytes),
    );
    expect(((await find(container, 'resp-view')) as HTMLSelectElement).value).toBe('hex');
    await waitFor(() => expect(compactHex(container)).toContain('deadbeef007f'));
    expect(byId(container, 'preview-frame')).toBeNull();
    expect(byId(container, 'preview-img')).toBeNull();
  });
});

describe('headers and cookies', () => {
  const cookie = (name: string, value: string, httpOnly: boolean): CookieInfo_Serialize => ({
    name,
    value,
    domain: null,
    path: '/',
    expires: null,
    max_age: null,
    secure: false,
    http_only: httpOnly,
    same_site: null,
  });
  const v = () =>
    view({
      mime: 'application/json',
      len: 2,
      headers: [
        ['content-type', 'application/json'],
        ['set-cookie', 'sid=1; Path=/; HttpOnly'],
        ['set-cookie', 'theme=dark; Path=/'],
      ],
      cookies: [cookie('sid', '1', true), cookie('theme', 'dark', false)],
    });

  it('lists both Set-Cookie header lines', async () => {
    const { container } = await open(v(), textBody('{}', 'application/json'));
    await reveal(container, 'resp-headers-row');
    const rows = allById(container, 'resp-headers-row');
    const setCookie = rows.filter((r) => text(r).toLowerCase().includes('set-cookie'));
    expect(setCookie).toHaveLength(2);
    expect(setCookie.some((r) => text(r).includes('sid=1'))).toBe(true);
    expect(setCookie.some((r) => text(r).includes('theme=dark'))).toBe(true);
  });

  it('shows each parsed cookie with name, value, path and http-only flag', async () => {
    const { container } = await open(v(), textBody('{}', 'application/json'));
    await reveal(container, 'cookie-row');
    const rows = allById(container, 'cookie-row');
    const sid = rows.find((r) => text(r).includes('sid'));
    const theme = rows.find((r) => text(r).includes('theme'));
    expect(sid).toBeDefined();
    expect(theme).toBeDefined();
    expect(text(sid!)).toContain('1');
    expect(text(sid!)).toContain('/');

    // How http_only is shown is free; the http-only and the plain cookie must render it differently.
    expect(cells(sid!, 'sid', '1')).not.toEqual(cells(theme!, 'theme', 'dark'));
  });
});

describe('tools', () => {
  const SEARCHABLE = '[{"id": 1,"n":"a"},{"id":22,"n":"b"},{"id":  333,"n":"c"}]';
  const v = () => view({ mime: 'application/json', len: SEARCHABLE.length });

  it('Mod+F regex search highlights every match', async () => {
    const { container } = await open(v(), textBody(SEARCHABLE, 'application/json'));
    await waitFor(() => expect(text(container)).toContain('333'));
    const mac = isMac();
    const target = byId(container, 'status-badge')!;
    await fireEvent.keyDown(target, { key: 'f', code: 'KeyF', ctrlKey: !mac, metaKey: mac });

    const input = (await find(container, 'resp-search')) as HTMLInputElement;
    const regex = await find(container, 'resp-search-regex');
    await fireEvent.input(input, { target: { value: '"id":\\s*\\d+' } });
    // Regex mode may be on by default; otherwise the regex toggle turns it on.
    const hits = () => allById(container, 'search-hit').length;
    await new Promise((r) => setTimeout(r, 300));
    if (hits() !== 3) await fireEvent.click(regex);

    await waitFor(() => expect(allById(container, 'search-hit')).toHaveLength(3));
  });

  it('Aa matches case when on, in the tree and in the raw text, and shows its state', async () => {
    const MIXED = '[{"n":"Abc"},{"n":"abc"},{"n":"ABC"}]';
    const { container } = await open(view({ mime: 'application/json', len: MIXED.length }), textBody(MIXED, 'application/json'));
    await waitFor(() => expect(text(container)).toContain('ABC'));
    const mac = isMac();
    await fireEvent.keyDown(byId(container, 'status-badge')!, { key: 'f', code: 'KeyF', ctrlKey: !mac, metaKey: mac });
    const input = (await find(container, 'resp-search')) as HTMLInputElement;
    const matchCase = await find(container, 'resp-search-case');
    expect(matchCase.getAttribute('aria-checked')).toBe('false');
    expect(matchCase.getAttribute('title')).toBe(t('viewer-search-case'));

    await fireEvent.input(input, { target: { value: 'abc' } });
    await waitFor(() => expect(allById(container, 'search-hit')).toHaveLength(3));
    await fireEvent.click(matchCase);
    expect(byId(container, 'resp-search-case')!.getAttribute('aria-checked')).toBe('true');
    await waitFor(() => expect(allById(container, 'search-hit')).toHaveLength(1));

    const lastQuery = () => (calls('response_search').at(-1) as { query: SearchQuery } | undefined)?.query;
    await viewAs(container, 'raw');
    await waitFor(() => expect(lastQuery()).toMatchObject({ pattern: 'abc', case_sensitive: true }));
    await waitFor(() => expect(allById(container, 'search-hit')).toHaveLength(1));
    await fireEvent.click(byId(container, 'resp-search-case')!);
    await waitFor(() => expect(lastQuery()).toMatchObject({ case_sensitive: false }));
    await waitFor(() => expect(allById(container, 'search-hit')).toHaveLength(3));
  });

  it('the bar has no wrap button; copy writes the body to the clipboard, save calls response_save with the dialog path', async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    dialog.save.mockResolvedValue('/tmp/users.json');
    const { container } = await open(v(), textBody(SEARCHABLE, 'application/json'));

    await find(container, 'resp-copy');
    expect(byId(container, 'resp-wrap')).toBeNull();

    await fireEvent.click(await find(container, 'resp-copy'));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith(SEARCHABLE));

    await fireEvent.click(await find(container, 'resp-save'));
    await waitFor(() => expect(calls('response_save')).toContainEqual({ tabId: TAB, path: '/tmp/users.json' }));
  });
});

describe('large bodies', () => {
  it('a body over the display limit is shown paged; one under it is not', async () => {
    const small = await open(view({ mime: 'text/plain', len: 1024 }), textBody('a\n'.repeat(512), 'text/plain'), {
      limit: MB,
    });
    await waitFor(() => expect(text(small.container)).toContain('a'));
    expect(byId(small.container, 'resp-paged')).toBeNull();
    cleanup();
    responses.reset();

    const lines = 49_152;
    const big: Body = {
      bytes: new Uint8Array(0),
      raw: { total: lines, line: (i) => `line ${i} ${'y'.repeat(20)}` },
      pretty: { total: lines, line: (i) => `line ${i} ${'y'.repeat(20)}` },
    };
    const { container } = await open(view({ mime: 'text/plain', len: 1.5 * MB }), big, { limit: MB });
    await find(container, 'resp-paged');
    await waitFor(() => expect(allById(container, 'virtual-row').length).toBeGreaterThan(0));
  });

  it('a million-line body keeps fewer than 200 rows in the DOM', async () => {
    const line = (i: number) => `{"row": ${i}}`;
    const big: Body = {
      bytes: new Uint8Array(0),
      raw: { total: 1_000_000, line },
      pretty: { total: 1_000_000, line },
    };
    const { container } = await open(view({ mime: 'application/json', len: 15 * MB }), big, { limit: 2 * MB });
    await waitFor(() => expect(allById(container, 'virtual-row').length).toBeGreaterThan(0));
    expect(allById(container, 'virtual-row').length).toBeLessThan(200);
  });
});

type MenuItem = Extract<MenuEntry, { action: unknown }>;

/** Menus handed to the native backend, in order. */
const menus: MenuEntry[][] = [];

/** Right-clicks `el` like the webview does and returns the event plus the items of the menu it opened. */
async function rightClick(el: HTMLElement): Promise<{ event: MouseEvent; items: MenuItem[] }> {
  const before = menus.length;
  const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 30 });
  el.dispatchEvent(event);
  await waitFor(() => expect(menus.length).toBe(before + 1));
  return { event, items: menus[before].filter((e): e is MenuItem => !('separator' in e)) };
}

function menuItem(items: MenuItem[], id: string): MenuItem {
  const found = items.find((i) => i.id === id);
  expect(found, id).toBeDefined();
  return found!;
}

describe('body context menu', () => {
  const SEARCHABLE = '[{"id": 1,"n":"a"},{"id":22,"n":"b"},{"id":  333,"n":"c"}]';
  const v = () => view({ mime: 'application/json', len: SEARCHABLE.length });

  beforeEach(() => {
    menus.length = 0;
    setMenuBackend(async (items) => {
      menus.push(items);
    });
  });

  afterEach(() => {
    setMenuBackend(null);
  });

  it('right-click on the body opens a native menu with copy, save, find and wrap', async () => {
    const { container } = await open(v(), textBody(SEARCHABLE, 'application/json'));
    await waitFor(() => expect(text(container)).toContain('333'));
    const { event, items } = await rightClick(await find(container, 'response-body'));

    expect(event.defaultPrevented).toBe(true);
    expect(items.map((i) => i.id)).toEqual(['viewer-copy', 'viewer-save', 'viewer-find', 'viewer-wrap']);
    expect(menuItem(items, 'viewer-copy').label).toBe(t('viewer-copy'));
    expect(menuItem(items, 'viewer-save').label).toBe(t('viewer-save'));
    expect(menuItem(items, 'viewer-find').label).toBe(t('viewer-menu-find'));
    expect(menuItem(items, 'viewer-wrap').label).toBe(t('viewer-wrap'));
    expect(menuItem(items, 'viewer-copy').enabled).not.toBe(false);
    expect(document.querySelector('[role="menu"]')).toBeNull();
    expect(document.querySelector('[data-testid^="ctx-"]')).toBeNull();
  });

  it('find from the menu opens the search box', async () => {
    const { container } = await open(v(), textBody(SEARCHABLE, 'application/json'));
    expect(byId(container, 'resp-search')).toBeNull();
    const { items } = await rightClick(await find(container, 'response-body'));
    await menuItem(items, 'viewer-find').action();
    await find(container, 'resp-search');
  });

  it('unmounting the body view closes the native menu it opened', async () => {
    const { container } = await open(v(), textBody(SEARCHABLE, 'application/json'));
    const body = await find(container, 'response-body');
    setMenuBackend(null);
    native.menus.length = 0;
    body.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 30 }));
    await waitFor(() => expect(native.menus[0]?.popup).toHaveBeenCalled());
    const [menu] = native.menus;
    expect(menu.close).not.toHaveBeenCalled();

    cleanup();
    await waitFor(() => expect(menu.close).toHaveBeenCalled());
  });

  it('wrap from the menu flips wrapping of the body, the item checked while it is on', async () => {
    const { container } = await open(v(), textBody(SEARCHABLE, 'application/json'));
    const body = await find(container, 'response-body');
    expect(body.hasAttribute('data-wrap')).toBe(false);

    const first = await rightClick(body);
    expect(menuItem(first.items, 'viewer-wrap').checked).toBe(false);
    await menuItem(first.items, 'viewer-wrap').action();
    await waitFor(() => expect(byId(container, 'response-body')!.hasAttribute('data-wrap')).toBe(true));

    const second = await rightClick(byId(container, 'response-body')!);
    expect(menuItem(second.items, 'viewer-wrap').checked).toBe(true);
    await menuItem(second.items, 'viewer-wrap').action();
    await waitFor(() => expect(byId(container, 'response-body')!.hasAttribute('data-wrap')).toBe(false));
  });

  it('copy is disabled in hex mode and for a binary body', async () => {
    const textual = await open(v(), textBody(SEARCHABLE, 'application/json'));
    await viewAs(textual.container, 'hex');
    const hexMenu = await rightClick(await find(textual.container, 'response-body'));
    expect(menuItem(hexMenu.items, 'viewer-copy').enabled).toBe(false);
    cleanup();
    responses.reset();

    const bytes = [0xde, 0xad, 0xbe, 0xef];
    const bin = await open(view({ mime: 'application/octet-stream', isText: false, len: bytes.length }), binaryBody(bytes));
    const binMenu = await rightClick(await find(bin.container, 'response-body'));
    expect(menuItem(binMenu.items, 'viewer-copy').enabled).toBe(false);
  });
});

describe('selectable data', () => {
  const inSelectable = (el: HTMLElement) => el.closest('[data-selectable]') !== null;

  it('the body, every header row and every cookie row sit inside a selectable region', async () => {
    const v = view({
      mime: 'application/json',
      len: 2,
      headers: [
        ['content-type', 'application/json'],
        ['set-cookie', 'sid=1; Path=/'],
      ],
      cookies: [
        {
          name: 'sid',
          value: '1',
          domain: null,
          path: '/',
          expires: null,
          max_age: null,
          secure: false,
          http_only: false,
          same_site: null,
        },
      ],
    });
    const { container } = await open(v, textBody('{}', 'application/json'));
    await find(container, 'response-viewer');
    const body = await find(container, 'response-body');
    expect(inSelectable(body)).toBe(true);

    await reveal(container, 'resp-headers-row');
    const headers = allById(container, 'resp-headers-row');
    expect(headers.length).toBeGreaterThan(0);
    for (const row of headers) expect(inSelectable(row)).toBe(true);

    await reveal(container, 'cookie-row');
    const cookies = allById(container, 'cookie-row');
    expect(cookies.length).toBeGreaterThan(0);
    for (const row of cookies) expect(inSelectable(row)).toBe(true);
  });
});

describe('syntax colouring', () => {
  const KINDS = ['key', 'string', 'number', 'boolean', 'null'];
  /** Code token (`--c-*`) of each syntax kind. */
  const CODE_TOKEN: Record<string, string> = { key: 'key', string: 'str', number: 'num', boolean: 'bool', null: 'null' };

  it('the pretty JSON tree marks keys, strings, numbers, booleans and null', async () => {
    const json = '{"a":"x","n":1,"b":true,"z":null}';
    const { container } = await open(view({ mime: 'application/json', len: json.length }), textBody(json, 'application/json'));
    await viewAs(container, 'pretty');
    await waitFor(() => expect(container.querySelector('[data-syntax]')).not.toBeNull());

    const marked = [...container.querySelectorAll<HTMLElement>('[data-syntax]')];
    expect(new Set(marked.map((el) => el.dataset.syntax))).toEqual(new Set(KINDS));
    // Kind and value only: whether quotes or the colon sit inside the marked span is free.
    const shows = (kind: string, value: string) =>
      marked.some((el) => el.dataset.syntax === kind && (el.textContent ?? '').includes(value));
    expect(shows('key', 'a')).toBe(true);
    expect(shows('string', 'x')).toBe(true);
    expect(shows('number', '1')).toBe(true);
    expect(shows('boolean', 'true')).toBe(true);
    expect(shows('null', 'null')).toBe(true);
  });

  it('a plain text body has no syntax marks', async () => {
    const plain = 'just words, true and 1';
    const { container } = await open(view({ mime: 'text/plain', len: plain.length }), textBody(plain, 'text/plain'));
    await waitFor(() => expect(text(container)).toContain(plain));
    expect(container.querySelector('[data-syntax]')).toBeNull();
  });

  it('each syntax kind is coloured by its own syntax colour', () => {
    const sources = import.meta.glob('./BodyView.svelte', { query: '?raw', import: 'default', eager: true }) as Record<
      string,
      string
    >;
    const css = [...Object.values(sources)[0].matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1]).join('\n');
    // Quote style and spacing of the attribute selector are free.
    const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({ selector: m[1].replace(/["'\s]/g, ''), body: m[2] }));
    for (const kind of KINDS) {
      const own = rules.filter((r) => r.selector.includes(`[data-syntax=${kind}]`));
      expect(own.length, kind).toBeGreaterThan(0);
      expect(
        own.some((r) => new RegExp(`(^|[;\\s])color\\s*:\\s*var\\(\\s*--c-${CODE_TOKEN[kind]}\\s*\\)`).test(r.body)),
        kind,
      ).toBe(true);
    }
  });
});
