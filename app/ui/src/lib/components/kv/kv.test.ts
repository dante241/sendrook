import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { tick } from 'svelte';
import { compile } from 'svelte/compiler';
import { get, type Readable } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { KeyValue_Serialize, RequestEdit_Deserialize, Request_Serialize, VariableContext } from '../../bindings';
import { setLang, t } from '../../i18n';
import type { CommandName } from '../../ipc';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import RequestEditor from '../editor/RequestEditor.svelte';
import KvTable from './KvTable.svelte';

const ftl = import.meta.glob('../../../../../../locales/*/*.ftl', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;

/** Message ids defined in `locales/<language>/*.ftl`. */
function allIds(language: string): Set<string> {
  return new Set(
    Object.entries(ftl)
      .filter(([path]) => path.split('/').at(-2) === language)
      .flatMap(([, text]) => [...text.matchAll(/^([A-Za-z][\w-]*)\s*=/gm)].map((m) => m[1])),
  );
}

/** Ids of `language` messages (rendered in the current language) whose text appears in `text`. */
function messagesIn(language: string, text: string): string[] {
  return [...allIds(language)].filter((id) => {
    const rendered = t(id).trim();
    return rendered.length >= 3 && rendered !== id && text.includes(rendered);
  });
}

/** Text a user sees in `root`: its text, field values, titles and labels. */
function visibleText(root: Element): string {
  const values = [...root.querySelectorAll<HTMLInputElement>('input, textarea')].map((i) => i.value);
  const attrs = [...root.querySelectorAll<HTMLElement>('[title], [aria-label]')].flatMap((e) => [e.title, e.getAttribute('aria-label') ?? '']);
  return [root.textContent ?? '', ...values, ...attrs].join(' ');
}

// Every store module (not its tests), so a value kept in any Svelte store is found.
const storeModules = import.meta.glob(['../../stores/*.ts', '!../../stores/*.test.ts'], { eager: true }) as Record<
  string,
  Record<string, unknown>
>;

/** JSON of the current value of every exported Svelte store (a store that cannot be serialized counts as empty). */
function storeDump(): string {
  return Object.values(storeModules)
    .flatMap((mod) => Object.values(mod))
    .filter((v): v is Readable<unknown> => typeof (v as Readable<unknown> | null)?.subscribe === 'function')
    .map((s) => {
      try {
        return JSON.stringify(get(s)) ?? '';
      } catch {
        return '';
      }
    })
    .join('\n');
}

// Body and settings panels belong to their own regions; the key-value tables are tested through the editor.
vi.mock('../body/BodyEditor.svelte', () => ({ default: () => {} }));
vi.mock('../request-settings/RequestSettings.svelte', () => ({ default: () => {} }));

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
  Submenu: { new: vi.fn(async () => ({ close: vi.fn(async () => {}) })) },
}));

const REQ = '01HXKVTAB00000000000000R1';

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

function request(headers: KeyValue_Serialize[]): Request_Serialize {
  return { id: REQ, name: 'Create user', method: 'POST', url: 'https://api.x/users', params: [], path_params: [], headers };
}

/** Stands in for the engine: `request_edit(Headers)` replaces the header rows. */
function engine(initial: Request_Serialize, extra: Handlers = {}): Handlers {
  let current = structuredClone(initial);
  const draft = () => ({ request: structuredClone(current), dirty: true, conflict: null });
  return {
    request_get: () => draft(),
    request_edit: ({ edit }: { edit: RequestEdit_Deserialize }) => {
      if ('Headers' in edit && edit.Headers) current = { ...current, headers: edit.Headers as KeyValue_Serialize[] };
      return draft();
    },
    request_auto_headers: () => [],
    ...extra,
  };
}

async function mount(handlers: Handlers) {
  cleanup();
  mockCommands(handlers);
  render(RequestEditor, { id: REQ });
  await waitFor(() => expect(calls('request_get').length).toBeGreaterThan(0));
  // The header table lives on the Headers sub-tab.
  await fireEvent.click(await reveal('[data-testid="req-tab-headers"]'));
  await reveal(rowSel('X-A'));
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

const rowSel = (key: string) => `[data-testid="kv-row"][data-key="${key}"]`;

function row(key: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(rowSel(key));
}

function within(el: HTMLElement, id: string): HTMLElement {
  const found = el.querySelector<HTMLElement>(`[data-testid="${id}"]`);
  expect(found).not.toBeNull();
  return found as HTMLElement;
}

/** The nearest control `id` belonging to the same table as `el`. */
function nearest(el: HTMLElement, id: string): HTMLElement {
  for (let node = el.parentElement; node; node = node.parentElement) {
    const found = node.querySelector<HTMLElement>(`[data-testid="${id}"]`);
    if (found) return found;
  }
  throw new Error(`no ${id} near the row`);
}

/** The text field of `r` currently holding `text` (the key or the value cell). */
function cell(r: HTMLElement, text: string): HTMLInputElement {
  const input = [...r.querySelectorAll<HTMLInputElement>('input, textarea')].find((i) => i.value === text);
  expect(input).toBeDefined();
  return input as HTMLInputElement;
}

/** The text field `el` is, or holds. */
function field(el: HTMLElement): HTMLInputElement | HTMLTextAreaElement {
  const input = el.matches('input, textarea') ? el : el.querySelector<HTMLElement>('input, textarea');
  expect(input).not.toBeNull();
  return input as HTMLInputElement | HTMLTextAreaElement;
}

async function type(input: HTMLInputElement | HTMLTextAreaElement, text: string) {
  input.focus();
  await fireEvent.input(input, { target: { value: text } });
  await fireEvent.change(input, { target: { value: text } });
}

/** Types `text` and leaves the field, so an edit applied on input, change or blur has happened. */
async function commit(input: HTMLInputElement | HTMLTextAreaElement, text: string) {
  await type(input, text);
  input.blur();
  await fireEvent.blur(input);
  await fireEvent.focusOut(input);
}

function headerEdits(): KeyValue_Serialize[][] {
  return calls('request_edit')
    .map((a) => (a as { edit: RequestEdit_Deserialize }).edit)
    .filter((e) => 'Headers' in e)
    .map((e) => (e as { Headers: KeyValue_Serialize[] }).Headers);
}

function shape(rows: KeyValue_Serialize[] | undefined) {
  return (rows ?? []).map((r) => ({ key: r.key, value: r.value, enabled: r.enabled ?? true, description: r.description || null }));
}

/** The shown suggestions, by label (without the usual-value hint some header names carry). */
function suggestions(): string[] {
  return [...document.querySelectorAll<HTMLElement>('[data-testid="header-suggest-item"]')].map((el) => {
    const hint = el.querySelector('.kbd')?.textContent ?? '';
    return el.textContent?.replace(hint, '').trim() || (el as HTMLOptionElement).value || '';
  });
}

/**
 * Drags the row `from` by its handle onto the top edge of row `to`, the way both pointer-driven and
 * HTML5 drag-and-drop see it: rows get a vertical layout, then pointer/mouse down-move-up and the
 * drag events (with a working DataTransfer) are fired.
 */
async function dragRow(from: string, to: string, keys: string[]) {
  const ROW = 40;
  const rows = keys.map((k) => row(k) as HTMLElement);
  rows.forEach((r, i) => {
    const rect = () => new DOMRect(0, i * ROW, 600, ROW);
    r.getBoundingClientRect = rect;
    r.querySelectorAll<HTMLElement>('*').forEach((child) => (child.getBoundingClientRect = rect));
  });
  const original = document.elementFromPoint;
  document.elementFromPoint = (_x: number, y: number) => rows[Math.floor(y / ROW)] ?? null;

  const handle = within(row(from) as HTMLElement, 'kv-drag-handle');
  const target = row(to) as HTMLElement;
  const start = { clientX: 8, clientY: keys.indexOf(from) * ROW + ROW / 2, pointerId: 1, button: 0, buttons: 1, isPrimary: true };
  const end = { ...start, clientY: keys.indexOf(to) * ROW + 4 };
  const data: Record<string, string> = {};
  const dataTransfer = {
    effectAllowed: 'all',
    dropEffect: 'move',
    get types() {
      return Object.keys(data);
    },
    setData(type: string, value: string) {
      data[type] = value;
    },
    getData(type: string) {
      return data[type] ?? '';
    },
    clearData() {},
    setDragImage() {},
  };

  try {
    await fireEvent.pointerDown(handle, start);
    await fireEvent.mouseDown(handle, start);
    for (const el of [handle, target, document]) {
      await fireEvent.pointerMove(el, end);
      await fireEvent.mouseMove(el, end);
    }
    await fireEvent.dragStart(handle, { ...start, dataTransfer });
    await fireEvent.dragEnter(target, { ...end, dataTransfer });
    await fireEvent.dragOver(target, { ...end, dataTransfer });
    await fireEvent.drop(target, { ...end, dataTransfer });
    await fireEvent.dragEnd(handle, { ...end, dataTransfer });
    await fireEvent.pointerUp(target, { ...end, buttons: 0 });
    await fireEvent.mouseUp(target, { ...end, buttons: 0 });
    await fireEvent.pointerUp(document, { ...end, buttons: 0 });
    await fireEvent.mouseUp(document, { ...end, buttons: 0 });
  } finally {
    document.elementFromPoint = original;
  }
}

const HEADERS: KeyValue_Serialize[] = [
  { key: 'X-A', value: '1' },
  { key: 'X-B', value: '2' },
  { key: 'X-C', value: '3' },
];

afterEach(() => cleanup());

describe('key-value table', () => {
  it('AC-06.a: toggling, describing and dragging rows send the full header list in order', async () => {
    await mount(engine(request(HEADERS)));

    await fireEvent.click(within(row('X-B') as HTMLElement, 'kv-toggle'));
    await waitFor(() =>
      expect(shape(headerEdits().at(-1))).toEqual([
        { key: 'X-A', value: '1', enabled: true, description: null },
        { key: 'X-B', value: '2', enabled: false, description: null },
        { key: 'X-C', value: '3', enabled: true, description: null },
      ]),
    );

    // Headers show no description column until a row has one or "Add description" is picked from its menu.
    expect(row('X-A')!.querySelector('[data-testid="kv-description"]')).toBeNull();
    const opened: MenuEntry[][] = [];
    setMenuBackend(async (items) => void opened.push(items));
    try {
      (row('X-A') as HTMLElement).dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      await waitFor(() => expect(opened).toHaveLength(1));
      const describe = opened[0].find((e): e is MenuItem => 'id' in e && e.id === 'kv-describe');
      expect(describe?.label).toBe(t('editor-kv-menu-describe'));
      await describe!.action();
    } finally {
      setMenuBackend(null);
    }
    await commit(field(await waitFor(() => within(row('X-A') as HTMLElement, 'kv-description'))), 'first');
    await waitFor(() =>
      expect(shape(headerEdits().at(-1))).toEqual([
        { key: 'X-A', value: '1', enabled: true, description: 'first' },
        { key: 'X-B', value: '2', enabled: false, description: null },
        { key: 'X-C', value: '3', enabled: true, description: null },
      ]),
    );

    await dragRow('X-C', 'X-A', ['X-A', 'X-B', 'X-C']);
    await waitFor(() =>
      expect(headerEdits().map(shape)).toContainEqual([
        { key: 'X-C', value: '3', enabled: true, description: null },
        { key: 'X-A', value: '1', enabled: true, description: 'first' },
        { key: 'X-B', value: '2', enabled: false, description: null },
      ]),
    );
  });

  it('AC-06.b: bulk text goes to request_bulk_from_text and its rows are sent and shown', async () => {
    const parsed: KeyValue_Serialize[] = [
      { key: 'A', value: '1' },
      { key: 'B', value: '2', enabled: false },
    ];
    await mount(
      engine(request(HEADERS), {
        request_bulk_to_text: () => 'X-A: 1\nX-B: 2\nX-C: 3',
        request_bulk_from_text: () => parsed,
      }),
    );

    const toggle = nearest(row('X-A') as HTMLElement, 'bulk-toggle');
    await fireEvent.click(toggle);
    const text = field(await waitFor(() => (toggle.isConnected ? nearest(toggle, 'bulk-text') : within(document.body, 'bulk-text'))));
    await commit(text, 'A: 1\n// B: 2');
    // Back to the table: the bulk text may be applied at any point up to leaving bulk mode.
    await fireEvent.click(nearest(toggle.isConnected ? toggle : text, 'table-toggle'));

    await waitFor(() => expect(calls('request_bulk_from_text').some((a) => (a as { text: string }).text === 'A: 1\n// B: 2')).toBe(true));
    await waitFor(() =>
      expect(shape(headerEdits().at(-1))).toEqual([
        { key: 'A', value: '1', enabled: true, description: null },
        { key: 'B', value: '2', enabled: false, description: null },
      ]),
    );
    await waitFor(() => expect(row('A')).not.toBeNull());
    expect(row('B')).not.toBeNull();
    expect(row('X-A')).toBeNull();
  });

  it('AC-06.c: header names and MIME values are suggested', async () => {
    await mount(engine(request([...HEADERS, { key: 'Content-Type', value: 'text/plain' }])));

    await type(cell(row('X-A') as HTMLElement, 'X-A'), 'Con');
    await waitFor(() => expect(suggestions()).toContain('Content-Type'));

    await type(cell(row('Content-Type') as HTMLElement, 'text/plain'), 'app');
    await waitFor(() => expect(suggestions()).toContain('application/json'));
  });

  it('a cell tooltip follows the text while it is being typed', async () => {
    await mount(engine(request(HEADERS)));
    const input = cell(row('X-A') as HTMLElement, 'X-A');
    expect(input.title).toBe('X-A');

    await fireEvent.input(input, { target: { value: 'X-A-longer' } });
    expect(input.title).toBe('X-A-longer');
  });

  it('a cell restored to its saved text and left does not lend that tooltip to the row shifted into its place', async () => {
    await mount(engine(request(HEADERS)));
    const input = cell(row('X-A') as HTMLElement, 'X-A');
    input.focus();
    await fireEvent.input(input, { target: { value: 'X-Z' } });
    await fireEvent.input(input, { target: { value: 'X-A' } });
    input.blur();
    await fireEvent.blur(input);

    await fireEvent.click((row('X-A') as HTMLElement).querySelector<HTMLElement>('button.remove')!);
    await waitFor(() => expect(row('X-A')).toBeNull());
    const shifted = cell(row('X-B') as HTMLElement, 'X-B');
    expect(shifted.title).toBe('X-B');
  });
});

type MenuItem = Extract<MenuEntry, { action: unknown }>;

/** The Headers table's row menu, whose last two entries are the header snippets. */
const KV_MENU_IDS = [
  'kv-copy-key',
  'kv-copy-value',
  'kv-toggle',
  'kv-move-up',
  'kv-move-down',
  'kv-describe',
  'kv-delete',
  'kv-save-snippet',
  'kv-insert-snippet',
];

describe('key-value row context menu', () => {
  /** Menus handed to the native backend, newest last. */
  let menus: MenuEntry[][];
  let writeText: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    menus = [];
    setMenuBackend(async (items) => {
      menus.push(items);
    });
    writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
  });

  afterEach(() => {
    setMenuBackend(null);
  });

  /** Right-clicks the row `key` like the webview does and returns the event plus the items of the menu it opened. */
  async function rightClick(key: string): Promise<{ event: MouseEvent; items: MenuItem[] }> {
    const before = menus.length;
    const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 30 });
    (row(key) as HTMLElement).dispatchEvent(event);
    await waitFor(() => expect(menus.length).toBe(before + 1));
    return { event, items: menus[before].filter((e): e is MenuItem => !('separator' in e)) };
  }

  function menuItem(items: MenuItem[], id: string): MenuItem {
    const found = items.find((i) => i.id === id);
    expect(found, id).toBeDefined();
    return found!;
  }

  it('right-click on a row suppresses the webview menu and opens the native one', async () => {
    await mount(engine(request(HEADERS)));

    const { event, items } = await rightClick('X-B');

    expect(event.defaultPrevented).toBe(true);
    expect(items.map((i) => i.id)).toEqual(KV_MENU_IDS);
    expect(menuItem(items, 'kv-copy-key').label).toBe(t('editor-kv-menu-copy-key'));
    expect(menuItem(items, 'kv-copy-value').label).toBe(t('editor-kv-menu-copy-value'));
    expect(menuItem(items, 'kv-toggle').label).toBe(t('editor-kv-menu-disable'));
    expect(menuItem(items, 'kv-move-up').label).toBe(t('editor-kv-menu-move-up'));
    expect(menuItem(items, 'kv-move-down').label).toBe(t('editor-kv-menu-move-down'));
    expect(menuItem(items, 'kv-describe').label).toBe(t('editor-kv-menu-describe'));
    expect(menuItem(items, 'kv-delete').label).toBe(t('editor-kv-menu-delete'));
  });

  it('no menu is drawn in the page after a right-click on a row', async () => {
    await mount(engine(request(HEADERS)));

    await rightClick('X-A');
    await tick();

    expect(document.querySelector('[role="menu"]')).toBeNull();
    for (const id of KV_MENU_IDS.filter((id) => id !== 'kv-toggle')) {
      expect(document.querySelector(`[data-testid="${id}"]`), id).toBeNull();
    }
  });

  it('unmounting the table closes the native menu it opened', async () => {
    await mount(engine(request(HEADERS)));
    setMenuBackend(null);
    native.menus.length = 0;
    const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 30 });
    (row('X-B') as HTMLElement).dispatchEvent(event);
    await waitFor(() => expect(native.menus[0]?.popup).toHaveBeenCalled());
    const [menu] = native.menus;
    expect(menu.close).not.toHaveBeenCalled();

    cleanup();
    await waitFor(() => expect(menu.close).toHaveBeenCalled());
  });

  it('copy key and copy value write the row to the clipboard', async () => {
    await mount(engine(request(HEADERS)));

    await menuItem((await rightClick('X-B')).items, 'kv-copy-key').action();
    await waitFor(() => expect(writeText).toHaveBeenCalledWith('X-B'));

    await menuItem((await rightClick('X-B')).items, 'kv-copy-value').action();
    await waitFor(() => expect(writeText).toHaveBeenCalledWith('2'));
  });

  it('toggle flips the row and sends the full header list', async () => {
    await mount(engine(request(HEADERS)));

    await menuItem((await rightClick('X-B')).items, 'kv-toggle').action();
    await waitFor(() =>
      expect(shape(headerEdits().at(-1))).toEqual([
        { key: 'X-A', value: '1', enabled: true, description: null },
        { key: 'X-B', value: '2', enabled: false, description: null },
        { key: 'X-C', value: '3', enabled: true, description: null },
      ]),
    );
  });

  it('a turned-off row offers to turn it on, and the item turns it on', async () => {
    await mount(engine(request([HEADERS[0], { ...HEADERS[1], enabled: false }, HEADERS[2]])));

    const { items } = await rightClick('X-B');
    expect(menuItem(items, 'kv-toggle').label).toBe(t('editor-kv-menu-enable'));

    await menuItem(items, 'kv-toggle').action();
    await waitFor(() =>
      expect(shape(headerEdits().at(-1))).toEqual([
        { key: 'X-A', value: '1', enabled: true, description: null },
        { key: 'X-B', value: '2', enabled: true, description: null },
        { key: 'X-C', value: '3', enabled: true, description: null },
      ]),
    );
  });

  it('delete drops the row from the sent header list', async () => {
    await mount(engine(request(HEADERS)));

    await menuItem((await rightClick('X-B')).items, 'kv-delete').action();
    await waitFor(() =>
      expect(shape(headerEdits().at(-1))).toEqual([
        { key: 'X-A', value: '1', enabled: true, description: null },
        { key: 'X-C', value: '3', enabled: true, description: null },
      ]),
    );
  });

  it('move up is off on the first row, move down is off on the last row', async () => {
    await mount(engine(request(HEADERS)));

    const first = (await rightClick('X-A')).items;
    expect(menuItem(first, 'kv-move-up').enabled).toBe(false);
    expect(menuItem(first, 'kv-move-down').enabled).not.toBe(false);

    const middle = (await rightClick('X-B')).items;
    expect(menuItem(middle, 'kv-move-up').enabled).not.toBe(false);
    expect(menuItem(middle, 'kv-move-down').enabled).not.toBe(false);

    const last = (await rightClick('X-C')).items;
    expect(menuItem(last, 'kv-move-up').enabled).not.toBe(false);
    expect(menuItem(last, 'kv-move-down').enabled).toBe(false);
  });

  it('move up and move down reorder the sent header list', async () => {
    await mount(engine(request(HEADERS)));

    await menuItem((await rightClick('X-B')).items, 'kv-move-up').action();
    await waitFor(() => expect(headerEdits().at(-1)?.map((r) => r.key)).toEqual(['X-B', 'X-A', 'X-C']));

    await waitFor(() => expect(row('X-B')).not.toBeNull());
    await menuItem((await rightClick('X-B')).items, 'kv-move-down').action();
    await waitFor(() => expect(headerEdits().at(-1)?.map((r) => r.key)).toEqual(['X-A', 'X-B', 'X-C']));
  });
});

const kvSource = Object.values(
  import.meta.glob('./KvTable.svelte', { query: '?raw', import: 'default', eager: true }) as Record<string, string>,
)[0];

/**
 * The table's own stylesheet, compiled by Svelte with the scope class of the mounted instance, so
 * jsdom's cascade applies it as the browser would (Vitest drops component CSS otherwise).
 */
function injectKvCss(scope: string): HTMLStyleElement {
  const { css } = compile(kvSource, { filename: 'KvTable.svelte', css: 'external', cssHash: () => scope });
  const style = document.createElement('style');
  style.textContent = css?.code ?? '';
  document.head.append(style);
  return style;
}

describe('drag handle cursor', () => {
  it('the row drag handle keeps the grab cursor', async () => {
    await mount(engine(request(HEADERS)));

    const handle = within(row('X-A') as HTMLElement, 'kv-drag-handle');
    const scope = [...handle.classList].find((c) => c.startsWith('svelte-'));
    expect(scope).toBeDefined();
    const style = injectKvCss(scope!);
    try {
      expect(getComputedStyle(handle).cursor).toBe('grab');
    } finally {
      style.remove();
    }
  });
});

const VARS: VariableContext = {
  request_id: REQ,
  revision: 1,
  variables: [{ name: 'token', layer: 'environment', value: 'T', prompt: false, secret: false }],
  requests: [],
  issues: [],
};

/** Where the overlay of the native cell `input` lives: its nearest ancestor holding a template overlay. */
function overlayOf(input: HTMLElement): HTMLElement {
  for (let el = input.parentElement; el; el = el.parentElement) {
    if (el.querySelector('[data-testid="template-overlay"]')) return el;
  }
  throw new Error(`no template overlay beside ${input.outerHTML}`);
}

/** The innermost `data-template-state` span of `scope` covering the name of the token named `name`. */
function tokenSpan(scope: ParentNode, name: string): HTMLElement {
  const found = [...scope.querySelectorAll<HTMLElement>('[data-template-state]')]
    .filter((s) => (s.textContent ?? '').includes(name))
    .sort((a, b) => (a.textContent ?? '').length - (b.textContent ?? '').length)[0];
  expect(found, `span for ${name}`).toBeDefined();
  return found as HTMLElement;
}

function table(rows: KeyValue_Serialize[], props: Record<string, unknown> = {}) {
  cleanup();
  const onchange = vi.fn();
  // `context` is also a Svelte mount option, so props go under `props`.
  render(KvTable, { props: { rows, label: 'Headers', onchange, ...props } });
  return onchange;
}

describe('AC-09.f template overlay on value cells', () => {
  const ROWS: KeyValue_Serialize[] = [
    { key: 'Authorization', value: 'Bearer {{token}}' },
    { key: 'X-Nope', value: '{{nope}}' },
  ];

  it('each value cell stays a native input with an overlay marking its tokens', () => {
    table(ROWS, { context: VARS });
    const auth = cell(row('Authorization') as HTMLElement, 'Bearer {{token}}');
    const nope = cell(row('X-Nope') as HTMLElement, '{{nope}}');
    expect(auth.tagName).toBe('INPUT');
    expect(nope.tagName).toBe('INPUT');
    expect(tokenSpan(overlayOf(auth), 'token').dataset.templateState).toBe('defined');
    expect(tokenSpan(overlayOf(nope), 'nope').dataset.templateState).toBe('undefined');
  });

  it('the overlay follows the horizontal scroll of its input', async () => {
    table(ROWS, { context: VARS });
    const auth = cell(row('Authorization') as HTMLElement, 'Bearer {{token}}');
    auth.scrollLeft = 40;
    await fireEvent.scroll(auth);
    const overlay = tokenSpan(overlayOf(auth), 'token').closest<HTMLElement>('[data-testid="template-overlay"]') as HTMLElement;
    await waitFor(() => {
      const shifted = [overlay, ...overlay.querySelectorAll<HTMLElement>('*')].some((el) => el.style.translate.startsWith('-40px'));
      expect(shifted).toBe(true);
    });
  });
});

describe('prompt column', () => {
  const ROWS: KeyValue_Serialize[] = [
    { key: 'pw', value: '', prompt: true },
    { key: 'host', value: 'api.x' },
  ];

  it('without promptColumn there is no prompt checkbox', () => {
    table(ROWS);
    expect(document.querySelector('[data-testid="kv-prompt"]')).toBeNull();
  });

  it('shows each row prompt flag and toggling it hands the rows back with `prompt`', async () => {
    const onchange = table(ROWS, { promptColumn: true });
    const pw = within(row('pw') as HTMLElement, 'kv-prompt') as HTMLInputElement;
    const host = within(row('host') as HTMLElement, 'kv-prompt') as HTMLInputElement;
    expect(pw.checked).toBe(true);
    expect(host.checked).toBe(false);

    await fireEvent.click(host);
    await waitFor(() => expect(onchange).toHaveBeenCalled());
    const rows = onchange.mock.calls.at(-1)![0] as KeyValue_Serialize[];
    expect(rows.map((r) => [r.key, r.prompt ?? false])).toEqual([
      ['pw', true],
      ['host', true],
    ]);
  });

  it('bulk text keeps each row prompt flag (by key) when the prompt column is shown', async () => {
    mockCommands({
      request_bulk_to_text: () => 'pw: \nhost: api.x',
      request_bulk_from_text: () => [
        { key: 'host', value: 'api.y' },
        { key: 'pw', value: '' },
        { key: 'new', value: '1' },
      ],
    });
    const onchange = table(ROWS, { promptColumn: true });
    await fireEvent.click(document.querySelector<HTMLElement>('[data-testid="bulk-toggle"]')!);
    const text = field(await waitFor(() => within(document.body, 'bulk-text')));
    await commit(text, 'host: api.y\npw: \nnew: 1');
    await waitFor(() => expect(onchange).toHaveBeenCalled());
    const rows = onchange.mock.calls.at(-1)![0] as KeyValue_Serialize[];
    expect(rows.map((r) => [r.key, r.prompt ?? false])).toEqual([
      ['host', false],
      ['pw', true],
      ['new', false],
    ]);
  });
});

describe('AC-05 secret column', () => {
  type SecretRow = KeyValue_Serialize & { secret?: boolean };
  const SECRET = 's3cr3t-Ωvalue';
  const SCOPE = { type: 'environment', id: '01HXKVSEC000000000000000E1' };
  const ROWS: SecretRow[] = [
    { key: 'token', value: '', secret: true },
    { key: 'host', value: 'api.x' },
  ];
  const secretTable = (rows: SecretRow[] = ROWS) => table(rows, { secretColumn: true, secretScope: SCOPE });

  function secretValue(r: HTMLElement): HTMLElement {
    return within(r, 'kv-secret-value');
  }

  afterEach(() => setLang('en'));

  it('ac05_a_without_secret_column_there_is_no_secret_checkbox', () => {
    table(ROWS);
    expect(document.querySelector('[data-testid="kv-secret"]')).toBeNull();
  });

  it('ac05_a_each_row_has_a_secret_checkbox_showing_its_flag', () => {
    secretTable();
    expect((within(row('token') as HTMLElement, 'kv-secret') as HTMLInputElement).checked).toBe(true);
    expect((within(row('host') as HTMLElement, 'kv-secret') as HTMLInputElement).checked).toBe(false);
  });

  it('ac05_a_toggling_secret_hands_the_rows_back_with_secret', async () => {
    const onchange = secretTable();
    await fireEvent.click(within(row('host') as HTMLElement, 'kv-secret'));
    await waitFor(() => expect(onchange).toHaveBeenCalled());
    const rows = onchange.mock.calls.at(-1)![0] as SecretRow[];
    expect(rows.map((r) => [r.key, r.secret ?? false])).toEqual([
      ['token', true],
      ['host', true],
    ]);
  });

  it('ac05_b_secret_value_cell_is_masked_without_a_plain_text_input', () => {
    secretTable();
    const r = row('token') as HTMLElement;
    const masked = secretValue(r);
    expect(masked.textContent).toContain('•••');
    const plain = [...masked.querySelectorAll<HTMLInputElement>('input, textarea')].filter(
      (i) => i.tagName === 'TEXTAREA' || ['', 'text', 'search'].includes((i.getAttribute('type') ?? '').toLowerCase()),
    );
    expect(plain).toEqual([]);
    expect([...r.querySelectorAll<HTMLInputElement>('input[data-field="value"]')].filter((i) => i.type !== 'password')).toEqual([]);
    expect(row('host')!.querySelector('[data-testid="kv-secret-value"]')).toBeNull();
  });

  it('ac05_b_set_opens_a_password_input_and_saves_through_secret_set_once', async () => {
    mockCommands({ secret_set: () => null });
    const onchange = secretTable();
    await fireEvent.click(within(row('token') as HTMLElement, 'kv-secret-set'));
    const input = (await waitFor(() => within(document.body, 'kv-secret-input'))) as HTMLInputElement;
    expect(input.tagName).toBe('INPUT');
    expect(input.type).toBe('password');
    await type(input, SECRET);
    await fireEvent.click(within(document.body, 'kv-secret-save'));
    await waitFor(() => expect(calls('secret_set')).toHaveLength(1));
    await new Promise((r) => setTimeout(r, 50));
    expect(calls('secret_set')).toHaveLength(1);
    expect(calls('secret_set')[0]).toMatchObject({ scope: SCOPE, key: 'token', value: SECRET });
    expect(JSON.stringify(onchange.mock.calls)).not.toContain(SECRET);
  });

  it('ac05_b_the_set_value_is_not_kept_after_saving', async () => {
    mockCommands({ secret_set: () => null });
    secretTable();
    await fireEvent.click(within(row('token') as HTMLElement, 'kv-secret-set'));
    await type((await waitFor(() => within(document.body, 'kv-secret-input'))) as HTMLInputElement, SECRET);
    await fireEvent.click(within(document.body, 'kv-secret-save'));
    await waitFor(() => expect(calls('secret_set')).toHaveLength(1));
    await waitFor(() => expect(document.querySelector('[data-testid="kv-secret-input"]')).toBeNull());
    expect(document.body.innerHTML).not.toContain(SECRET);
    expect(storeDump()).not.toContain(SECRET);
  });

  it('ac05_c_reveal_calls_secret_reveal_once_and_shows_the_value_until_unmounted', async () => {
    mockCommands({ secret_reveal: () => SECRET });
    secretTable();
    await fireEvent.click(within(row('token') as HTMLElement, 'kv-secret-reveal'));
    await waitFor(() => expect(calls('secret_reveal')).toHaveLength(1));
    expect(calls('secret_reveal')[0]).toMatchObject({ scope: SCOPE, key: 'token' });
    await waitFor(() => expect(visibleText(row('token') as HTMLElement)).toContain(SECRET));
    await new Promise((r) => setTimeout(r, 50));
    expect(calls('secret_reveal')).toHaveLength(1);

    secretTable();
    expect(document.body.innerHTML).not.toContain(SECRET);
    expect(secretValue(row('token') as HTMLElement).textContent).toContain('•••');
    expect(calls('secret_reveal')).toHaveLength(1);
  });

  it.each(['en', 'vi'] as const)('ac05_c_reveal_of_an_unset_secret_shows_a_translated_label (%s)', async (lang) => {
    setLang(lang);
    mockCommands({ secret_reveal: () => null });
    secretTable();
    const r = row('token') as HTMLElement;
    const before = new Set(messagesIn(lang, visibleText(r)));
    await fireEvent.click(within(r, 'kv-secret-reveal'));
    await waitFor(() => expect(calls('secret_reveal')).toHaveLength(1));
    const added = await waitFor(() => {
      const now = messagesIn(lang, visibleText(row('token') as HTMLElement)).filter((id) => !before.has(id));
      if (now.length === 0) throw new Error(`no translated "not set" label in ${lang}`);
      return now;
    });
    const other = allIds(lang === 'en' ? 'vi' : 'en');
    expect(added.filter((id) => !other.has(id))).toEqual([]);
  });

  it('ac05_d_bulk_text_shows_secret_rows_with_an_empty_value_and_keeps_the_flag_by_key', async () => {
    mockCommands({
      request_bulk_to_text: ({ rows }: { rows: SecretRow[] }) => rows.map((r) => `${r.key}: ${r.value}`).join('\n'),
      request_bulk_from_text: () => [
        { key: 'host', value: 'api.y' },
        { key: 'token', value: '' },
        { key: 'new', value: '1' },
      ],
    });
    const onchange = secretTable();
    await fireEvent.click(document.querySelector<HTMLElement>('[data-testid="bulk-toggle"]')!);
    const text = field(await waitFor(() => within(document.body, 'bulk-text')));
    await waitFor(() => expect(calls('request_bulk_to_text')).toHaveLength(1));
    const sentRows = (calls('request_bulk_to_text')[0] as { rows: SecretRow[] }).rows;
    expect(sentRows.find((r) => r.key === 'token')?.value).toBe('');
    await waitFor(() => expect(text.value.split('\n').find((l) => /^token\b/.test(l))?.replace(/^token\s*:?\s*/, '')).toBe(''));

    await commit(text, 'host: api.y\ntoken: \nnew: 1');
    await waitFor(() => expect(onchange).toHaveBeenCalled());
    const rows = onchange.mock.calls.at(-1)![0] as SecretRow[];
    expect(rows.map((r) => [r.key, r.secret ?? false])).toEqual([
      ['host', false],
      ['token', true],
      ['new', false],
    ]);
    expect(rows.find((r) => r.key === 'token')?.value).toBe('');
  });

  it('ac05_f_a_secret_variable_name_is_shown_verbatim', () => {
    const name = 'Đăng nhập';
    secretTable([{ key: name, value: '', secret: true }]);
    const r = row(name) as HTMLElement;
    expect(r.dataset.key).toBe(name);
    expect(visibleText(r)).toContain(name);
  });
});
