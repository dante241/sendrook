import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CookieInfo_Serialize, ResponseView_Serialize, SearchQuery, TextMode } from '../../bindings';
import { setLang } from '../../i18n';
import type { CommandName } from '../../ipc';
import { isMac } from '../../shortcuts';
import { responses } from '../../stores/responses';
import { settings } from '../../stores/settings';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import ResponseViewer from './ResponseViewer.svelte';

const dialog = vi.hoisted(() => ({ save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ save: dialog.save }));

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
    settings_get: () => ({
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
    }),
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
  const r = render(ResponseViewer, { tabId: TAB });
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
      (el) => !tried.has(el) && !el.dataset.testid && !el.closest(ROWS),
    );
    if (!next) break;
    tried.add(next);
    await fireEvent.click(next);
  }
  return find(root, id);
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

/** Everything that can show a control's state: its markup plus live form state. */
function snapshot(el: HTMLElement): string {
  const inputs = [el, ...el.querySelectorAll('*')].filter((e) => e instanceof HTMLInputElement) as HTMLInputElement[];
  return `${el.outerHTML}|${inputs.map((i) => `${i.checked}:${i.value}`).join(',')}`;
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

describe('status line', () => {
  it('shows status with its class, time and size in en and vi', async () => {
    const body = json1536();
    const v = view({ mime: 'application/json', len: 1536, totalUs: 120_000 });

    const en = await open(v, textBody(body, 'application/json'));
    const badge = byId(en.container, 'status-badge')!;
    expect(badge.dataset.class).toBe('2xx');
    expect(text(badge)).toContain('200');
    expect(text(badge)).toContain('OK');
    expect(text(byId(en.container, 'resp-time')!)).toContain('120 ms');
    expect(text(byId(en.container, 'resp-size')!)).toContain('1.5 KB');
    cleanup();
    responses.reset();

    const vi_ = await open(v, textBody(body, 'application/json'), { lang: 'vi' });
    await waitFor(() => expect(text(byId(vi_.container, 'resp-size')!)).toContain('1,5 KB'));
  });

  it('classes 404 as 4xx and 302 as 3xx', async () => {
    const notFound = await open(
      view({ status: 404, reason: 'Not Found', mime: 'text/plain', len: 9 }),
      textBody('not found', 'text/plain'),
    );
    expect(byId(notFound.container, 'status-badge')!.dataset.class).toBe('4xx');
    cleanup();
    responses.reset();

    const found = await open(view({ status: 302, reason: 'Found', mime: null, len: 0 }), textBody('', null));
    expect(byId(found.container, 'status-badge')!.dataset.class).toBe('3xx');
  });

  it('shows the empty state for an empty body', async () => {
    const { container } = await open(view({ status: 204, reason: 'No Content', mime: null, len: 0 }), textBody('', null));
    expect(byId(container, 'status-badge')!.dataset.class).toBe('2xx');
    await find(container, 'resp-empty');
  });

  it('shows the cancelled state when the send is cancelled', async () => {
    backend(textBody('', null), 2 * MB);
    await settings.load(null);
    const { container } = render(ResponseViewer, { tabId: TAB });
    await responses.send(TAB, REQ);
    await emitEvent(`response://${TAB}`, 'Cancelled');
    await find(container, 'resp-cancelled');
    expect(byId(container, 'status-badge')).toBeNull();
  });
});

describe('body views', () => {
  const RAW = '{"name":"alphaval","tags":["xval","yval"]}';
  const jsonView = () => view({ mime: 'application/json', len: RAW.length, totalUs: 120_000 });

  it('pretty is a collapsible JSON tree with line numbers', async () => {
    const { container } = await open(jsonView(), textBody(RAW, 'application/json'));
    await fireEvent.click(await find(container, 'view-pretty'));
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
    await fireEvent.click(await find(container, 'view-raw'));
    await waitFor(() => expect(text(container)).toContain(RAW));
  });

  it('previews html in a sandboxed iframe without scripts', async () => {
    const html = '<html><body><script>document.title = "x"</script><p>hello</p></body></html>';
    const { container } = await open(view({ mime: 'text/html', len: html.length }), textBody(html, 'text/html'));
    await fireEvent.click(await find(container, 'view-preview'));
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
    await fireEvent.click(await find(container, 'view-preview'));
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
    await find(container, 'view-hex');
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

  it('wrap toggles, copy writes the body to the clipboard, save calls response_save with the dialog path', async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    dialog.save.mockResolvedValue('/tmp/users.json');
    const { container } = await open(v(), textBody(SEARCHABLE, 'application/json'));

    const wrap = await find(container, 'resp-wrap');
    const before = snapshot(wrap);
    await fireEvent.click(wrap);
    await waitFor(() => expect(snapshot(byId(container, 'resp-wrap')!)).not.toBe(before));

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
