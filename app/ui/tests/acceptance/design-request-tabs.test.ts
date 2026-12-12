// Request pane sub-tabs (Params · Headers (n) · Body · Settings): one panel at a time that fills
// and scrolls the pane, counts on the labels, automatic headers behind a toggle, the chosen
// sub-tab kept per request tab, labels from Fluent in both languages, no fixed-height stacking.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import SettingsScreen from '../../src/lib/components/settings/SettingsScreen.svelte';
import { parseCss, sourcesMatching, type Decl, type Rule } from './design-css';
import {
  ID,
  bootWorkspace,
  calls,
  defaultRequests,
  kv,
  localeSources,
  one,
  openRequest,
  request,
  reveal,
  tabs,
  tr,
  type Json,
} from './harness';

type Base = 'params' | 'auth' | 'headers' | 'body' | 'settings';
type Key = Base | 'scripts' | 'docs' | 'examples';
const ORDER: Base[] = ['params', 'auth', 'headers', 'body', 'settings'];
// Scripts sits between Body and Settings; Docs and Examples follow Settings.
const ALL: Key[] = ['params', 'auth', 'headers', 'body', 'scripts', 'settings', 'docs', 'examples'];
const LABEL: Record<Base, string> = {
  params: 'editor-tab-params',
  auth: 'editor-tab-auth',
  headers: 'editor-tab-headers',
  body: 'editor-tab-body',
  settings: 'editor-tab-settings',
};
const KEYS = [
  'editor-tabs-label',
  'editor-tab-params',
  'editor-tab-headers',
  'editor-tab-body',
  'editor-tab-settings',
  'editor-auto-headers-toggle',
];
const JSON_BODY = { type: 'raw', lang: 'json', text: '{"a": 1}' };

function editor(): HTMLElement {
  const el = one('request-editor');
  if (!el) throw new Error('request-editor not rendered');
  return el;
}

function tablist(): HTMLElement {
  const lists = editor().querySelectorAll<HTMLElement>('[role="tablist"]');
  if (lists.length !== 1) throw new Error(`expected one tablist in request-editor, found ${lists.length}`);
  return lists[0];
}

function subTab(key: Key): HTMLElement {
  const el = tablist().querySelector<HTMLElement>(`[role="tab"][data-testid="req-tab-${key}"]`);
  if (!el) throw new Error(`req-tab-${key} missing`);
  return el;
}

function panel(): HTMLElement {
  const all = editor().querySelectorAll<HTMLElement>('[role="tabpanel"][data-testid="req-panel"]');
  if (all.length !== 1) throw new Error(`expected one req-panel, found ${all.length}`);
  return all[0];
}

function selected(): Key | undefined {
  const on = [...tablist().querySelectorAll<HTMLElement>('[role="tab"]')].filter((t) => t.getAttribute('aria-selected') === 'true');
  return on.length === 1 ? (on[0].dataset.testid?.replace('req-tab-', '') as Key) : undefined;
}

/** Clicks sub-tab `key` and waits for its panel. */
async function pick(key: Key) {
  await fireEvent.click(await waitFor(() => subTab(key), { timeout: 3000 }));
  await waitFor(() => expect(panel().dataset.tab).toBe(key));
}

function requestTab(id: string): HTMLElement {
  // D45: a tab's `data-id` is its own tab id; the request it shows is `data-request-id`.
  const t = tabs().find((el) => el.dataset.requestId === id);
  if (!t) throw new Error(`tab ${id} missing`);
  return t;
}

/** Activates the open request tab `id` and waits for its editor's sub-tabs. */
async function activate(id: string) {
  await fireEvent.click(requestTab(id));
  await waitFor(() => expect(requestTab(id).getAttribute('aria-selected')).toBe('true'));
  await waitFor(() => subTab('params'), { timeout: 3000 });
}

async function openWith(requests: Record<string, Json>, id: string = ID.list) {
  await bootWorkspace({ requests });
  await openRequest(id, true);
  await waitFor(() => subTab('params'), { timeout: 3000 });
}

function withList(patch: Json): Record<string, Json> {
  return { ...defaultRequests(), [ID.list]: request(ID.list, 'List users', 'GET', 'https://api.x/users', patch) };
}

const PANEL_CONTENT = ['kv-table', 'body-editor', 'request-settings'];

// ---------------------------------------------------------------- raw styles of editor/*.svelte

function styleRules(file: string, text: string): (Rule & { file: string })[] {
  const out: (Rule & { file: string })[] = [];
  for (const m of text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) {
    const line = text.slice(0, m.index! + m[0].indexOf('>') + 1).split('\n').length;
    for (const r of parseCss(m[1], line)) out.push({ ...r, file });
  }
  return out;
}

function editorRules(): (Rule & { file: string })[] {
  return sourcesMatching(/^lib\/components\/editor\/[^/]+\.svelte$/).flatMap(([file, text]) => styleRules(file, text));
}

function matches(el: Element, selector: string): boolean {
  const plain = selector.replace(/:global\(([^)]*)\)/g, '$1').trim();
  try {
    return el.matches(plain);
  } catch {
    return false;
  }
}

function declsFor(el: Element, rules: Rule[]): Decl[] {
  return rules.filter((r) => r.at.length === 0 && r.selector.split(',').some((s) => matches(el, s))).flatMap((r) => r.decls);
}

const FIXED_HEIGHT = ['block-size', 'max-block-size', 'height', 'max-height', 'flex-basis'];

function fixedHeight(d: Decl): boolean {
  if (FIXED_HEIGHT.includes(d.prop)) return !['auto', 'none'].includes(d.value.trim());
  if (d.prop === 'flex') {
    const parts = d.value.trim().split(/\s+/);
    return parts.length === 3 && !['0', '0%', 'auto'].includes(parts[2]);
  }
  return false;
}

const CONTROL_HEIGHT = /^var\(--h-(field|lg)\)$/;

/**
 * The only editor rules that may fix a height, none of them a section: the URL field and Send button (control
 * size tokens only), a tab's content dot and a visually hidden label (any value).
 */
const CONTROL_SIZE: Record<string, RegExp> = {
  '.field': CONTROL_HEIGHT,
  '.send': CONTROL_HEIGHT,
  // M3B AC-16.a: the Cookies button beside Send is the same kind of control.
  '.cookies': CONTROL_HEIGHT,
  '.dot': /^/,
  '.visually-hidden': /^/,
};

/** A rule fixes a section height unless every selector of its group is a control allowed that height. */
function fixesSectionHeight(r: Rule, d: Decl): boolean {
  return fixedHeight(d) && !r.selector.split(',').every((s) => CONTROL_SIZE[s.trim()]?.test(d.value.trim()));
}

function templateOf(text: string): string {
  return text.replace(/<script[\s\S]*?<\/script>/g, '').replace(/<style[\s\S]*?<\/style>/g, '');
}

describe('request pane sub-tabs', () => {
  it('shows one labelled tablist with Params, Headers, Body and Settings in order', async () => {
    await openWith(defaultRequests());
    expect(tablist().getAttribute('aria-label')).toBe(tr('en', 'editor-tabs-label'));
    const all = [...tablist().querySelectorAll<HTMLElement>('[role="tab"]')];
    expect(all.map((t) => t.dataset.testid)).toEqual(ALL.map((k) => `req-tab-${k}`));
    for (const key of ORDER) expect(subTab(key).textContent?.trim().startsWith(tr('en', LABEL[key])), key).toBe(true);
  });

  it('selects one tab at a time and the panel follows it, linked both ways', async () => {
    await openWith(defaultRequests());
    for (const key of [...ORDER].reverse()) {
      await pick(key);
      expect(selected()).toBe(key);
      for (const other of ORDER) expect(subTab(other).getAttribute('tabindex'), other).toBe(other === key ? '0' : '-1');
      expect(subTab(key).id).not.toBe('');
      expect(panel().getAttribute('aria-labelledby')).toBe(subTab(key).id);
      expect(subTab(key).getAttribute('aria-controls')).toBe(panel().id);
    }
  });

  it('arrow keys wrap around, Home and End jump, and focus follows the selection', async () => {
    await openWith(defaultRequests());
    subTab('params').focus();
    // T20 contract: Examples is the last of the 6 sub-tabs, so Left wraps and End land on it.
    const steps: [string, Key][] = [
      ['ArrowLeft', 'examples'],
      ['ArrowRight', 'params'],
      ['ArrowRight', 'auth'],
      ['ArrowRight', 'headers'],
      ['End', 'examples'],
      ['Home', 'params'],
    ];
    for (const [key, expected] of steps) {
      await fireEvent.keyDown(document.activeElement as HTMLElement, { key });
      await waitFor(() => expect(selected()).toBe(expected));
      expect(document.activeElement).toBe(subTab(expected));
    }
  });

  it('only the selected panel is in the DOM', async () => {
    await openWith(withList({ url: 'https://api.x/users/:id', path_params: [kv('id', '')] }));
    const has = (testid: string) => editor().querySelector(`[data-testid="${testid}"]`) !== null;

    expect(panel().dataset.tab).toBe('params');
    expect(panel().querySelector('[data-testid="kv-table"]')).not.toBeNull();
    expect(panel().querySelector('[data-testid="path-param-row"]')).not.toBeNull();
    expect(has('body-editor')).toBe(false);
    expect(has('request-settings')).toBe(false);

    await pick('headers');
    expect(panel().querySelector('[data-testid="kv-table"]')?.getAttribute('aria-label')).toBe(tr('en', 'editor-headers'));
    expect(panel().querySelector('[data-testid="auto-headers-toggle"]')).not.toBeNull();
    expect(has('path-param-row')).toBe(false);
    expect(has('body-editor')).toBe(false);

    await pick('body');
    await waitFor(() => expect(panel().querySelector('[data-testid="body-editor"]')).not.toBeNull());
    expect(has('kv-table')).toBe(false);
    expect(has('request-settings')).toBe(false);

    await pick('settings');
    await waitFor(() => expect(panel().querySelector('[data-testid="request-settings"]')).not.toBeNull());
    expect(has('body-editor')).toBe(false);
    expect(has('kv-table')).toBe(false);
  });

  it('labels carry counts of enabled rows; automatic headers are not counted', async () => {
    await openWith(
      withList({
        url: 'https://api.x/users/:id',
        params: [kv('page', '1'), kv('size', '10'), kv('debug', '1', false)],
        path_params: [kv('id', '')],
        headers: [kv('A', '1'), kv('B', '1'), kv('C', '1'), kv('D', '1'), kv('E', '1')],
      }),
    );
    const count = (key: Key) => subTab(key).querySelector('[data-testid="req-tab-count"]')?.textContent?.trim() ?? null;
    await waitFor(() => expect(count('params')).toBe('3'));
    expect(count('headers')).toBe('5');
    expect(count('body')).toBeNull();
    expect(count('settings')).toBeNull();

    await pick('headers');
    const row = panel().querySelector<HTMLElement>('[data-testid="kv-row"][data-key="C"]')!;
    await fireEvent.click(row.querySelector<HTMLElement>('[data-testid="kv-toggle"]')!);
    await waitFor(() => expect(count('headers')).toBe('4'));
  });

  it('a tab with no enabled rows has no count', async () => {
    await openWith(withList({ params: [kv('off', '1', false)] }));
    expect(subTab('params').querySelector('[data-testid="req-tab-count"]')).toBeNull();
    expect(subTab('headers').querySelector('[data-testid="req-tab-count"]')).toBeNull();
  });

  it('first open picks Body for a request with a body and Params otherwise', async () => {
    const requests = { ...defaultRequests(), [ID.login]: request(ID.login, 'Đăng nhập', 'POST', 'https://api.x/login', { body: JSON_BODY }) };
    await bootWorkspace({ requests });
    await openRequest(ID.login, true);
    await waitFor(() => expect(selected()).toBe('body'), { timeout: 3000 });
    await openRequest(ID.list, true);
    await waitFor(() => expect(selected()).toBe('params'), { timeout: 3000 });
  });

  it('each request tab keeps its own sub-tab across switching', async () => {
    const requests = { ...defaultRequests(), [ID.login]: request(ID.login, 'Đăng nhập', 'POST', 'https://api.x/login', { body: JSON_BODY }) };
    await bootWorkspace({ requests });
    await openRequest(ID.list, true);
    await pick('headers');
    await openRequest(ID.login, true);
    await waitFor(() => expect(selected()).toBe('body'), { timeout: 3000 });
    await pick('settings');

    await activate(ID.list);
    await waitFor(() => expect(selected()).toBe('headers'));
    expect(panel().dataset.tab).toBe('headers');
    await activate(ID.login);
    await waitFor(() => expect(selected()).toBe('settings'));
  });

  it('a remembered choice wins over the default, and clearing the body does not move the selection', async () => {
    const requests = { ...defaultRequests(), [ID.login]: request(ID.login, 'Đăng nhập', 'POST', 'https://api.x/login', { body: JSON_BODY }) };
    await bootWorkspace({ requests });
    await openRequest(ID.login, true);
    await waitFor(() => expect(selected()).toBe('body'), { timeout: 3000 });
    await pick('params');
    await openRequest(ID.list, true);
    await activate(ID.login);
    await waitFor(() => expect(selected()).toBe('params'));

    await pick('body');
    const mode = (await waitFor(() => {
      const el = panel().querySelector<HTMLSelectElement>('[data-testid="body-mode"]');
      if (!el) throw new Error('body-mode missing');
      return el;
    })) as HTMLSelectElement;
    await fireEvent.change(mode, { target: { value: 'none' } });
    await waitFor(() =>
      expect((calls('request_edit' as never) as Json[]).some((a) => a.edit?.Body?.type === 'none')).toBe(true),
    );
    await waitFor(() => undefined);
    expect(selected()).toBe('body');
    expect(panel().dataset.tab).toBe('body');
  });

  it('automatic headers are collapsed behind a counted toggle', async () => {
    const { world } = await bootWorkspace();
    await openRequest(ID.list, true);
    await pick('headers');
    const n = world.autoHeaders.length;
    const toggle = await waitFor(() => {
      const el = panel().querySelector<HTMLElement>('[data-testid="auto-headers-toggle"]');
      if (!el) throw new Error('auto-headers-toggle missing');
      return el;
    });
    expect(toggle.textContent?.trim()).toBe(tr('en', 'editor-auto-headers-toggle', { count: n }));
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(editor().querySelectorAll('[data-testid="auto-header-row"]')).toHaveLength(0);

    await fireEvent.click(toggle);
    await waitFor(() => expect(toggle.getAttribute('aria-expanded')).toBe('true'));
    expect(panel().querySelectorAll('[data-testid="auto-header-row"]')).toHaveLength(n);
  });

  it('no toggle when there are no automatic headers', async () => {
    await bootWorkspace({ autoHeaders: [] });
    await openRequest(ID.list, true);
    await pick('headers');
    expect(panel().querySelector('[data-testid="kv-table"]')).not.toBeNull();
    expect(editor().querySelector('[data-testid="auto-headers-toggle"]')).toBeNull();
  });
});

describe('request pane sub-tab language', () => {
  it('every sub-tab key exists in English and Vietnamese', () => {
    const files = localeSources();
    for (const lang of ['en', 'vi']) {
      const path = Object.keys(files).find((p) => p.endsWith(`/${lang}/editor.ftl`));
      expect(path, `${lang}/editor.ftl`).toBeDefined();
      const defined = new Set([...files[path!].matchAll(/^([a-z][a-z0-9-]*)\s*=/gm)].map((m) => m[1]));
      for (const key of KEYS) expect(defined.has(key), `${lang}: ${key}`).toBe(true);
    }
  });

  it('labels switch to Vietnamese without reopening the request', async () => {
    await openWith(defaultRequests());
    for (const key of ORDER) expect(subTab(key).textContent?.trim().startsWith(tr('en', LABEL[key]))).toBe(true);
    const select = (await reveal('settings-language', SettingsScreen)) as HTMLSelectElement;
    await fireEvent.change(select, { target: { value: 'vi' } });
    await waitFor(() => expect(tablist().getAttribute('aria-label')).toBe(tr('vi', 'editor-tabs-label')));
    for (const key of ORDER) expect(subTab(key).textContent?.trim().startsWith(tr('vi', LABEL[key])), key).toBe(true);
  });

  it('editor components write no visible sub-tab label text themselves', () => {
    const files = sourcesMatching(/^lib\/components\/editor\/[^/]+\.svelte$/);
    // The tablist is the kit's SectionTabs (labels from the locale), rendered by an editor component.
    expect(files.some(([, text]) => /role=["']tablist["']|<SectionTabs\b/.test(text)), 'an editor component renders the tablist').toBe(true);
    for (const [file, text] of files) {
      const markup = templateOf(text);
      for (const word of ['Params', 'Headers', 'Body', 'Settings', 'automatic']) {
        expect(markup, `${file}: ${word}`).not.toMatch(new RegExp(`>[^<{]*\\b${word}\\b`));
      }
    }
  });
});

describe('request pane layout', () => {
  it('after the URL bar there is only the tablist and one panel holding every section', async () => {
    await openWith(withList({ url: 'https://api.x/users/:id', path_params: [kv('id', '')] }));
    const bar = one('url-bar')!;
    for (const key of ORDER) {
      await pick(key);
      const p = panel();
      expect(bar.compareDocumentPosition(tablist()) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
      expect(tablist().compareDocumentPosition(p) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
      for (const testid of PANEL_CONTENT) {
        for (const el of editor().querySelectorAll(`[data-testid="${testid}"]`)) expect(p.contains(el), `${key}: ${testid}`).toBe(true);
      }
      for (const child of [...editor().children]) {
        if (child === bar || child.contains(p) || child.contains(tablist())) continue;
        for (const testid of PANEL_CONTENT) expect(child.querySelector(`[data-testid="${testid}"]`), `${key}: sibling ${testid}`).toBeNull();
      }
    }
  });

  it('no editor style fixes a section height; the panel fills and scrolls', async () => {
    const offending = editorRules().flatMap((r) =>
      r.decls.filter((d) => fixesSectionHeight(r, d)).map((d) => `${r.file}:${d.line} ${r.selector} { ${d.prop}: ${d.value} }`),
    );
    expect(offending).toEqual([]);

    await openWith(defaultRequests());
    const decls = declsFor(panel(), editorRules());
    const value = (prop: string) => decls.filter((d) => d.prop === prop).at(-1)?.value.trim();
    expect(['1', '1 1 0', '1 1 0%']).toContain(value('flex'));
    expect(value('min-block-size')).toBe('0');
    const overflow = value('overflow-y') ?? value('overflow')?.split(/\s+/).at(-1);
    expect(overflow).toBe('auto');
  });

  it('a long header table is never clipped: all rows render and only the panel scrolls', async () => {
    const headers = Array.from({ length: 30 }, (_, i) => kv(`X-Header-${i}`, String(i)));
    await openWith(withList({ headers }));
    await pick('headers');
    const p = panel();
    await waitFor(() => expect(p.querySelectorAll('[data-testid="kv-row"]')).toHaveLength(30));
    const rules = editorRules();
    const table = p.querySelector<HTMLElement>('[data-testid="kv-table"]')!;
    for (let el = table.parentElement; el && el !== p; el = el.parentElement) {
      const own = declsFor(el, rules);
      const label = `${el.tagName.toLowerCase()}.${[...el.classList].join('.')}`;
      expect(own.filter((d) => /^overflow(-y)?$/.test(d.prop) && /hidden|clip/.test(d.value)), label).toEqual([]);
      expect(own.filter(fixedHeight), label).toEqual([]);
      expect(el.style.overflow + el.style.overflowY, label).not.toMatch(/hidden|clip/);
      expect(el.style.height + el.style.blockSize + el.style.maxHeight + el.style.maxBlockSize, label).toBe('');
    }
  });
});
