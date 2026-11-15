import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { KeyValue_Serialize, RequestEdit_Deserialize, Request_Serialize } from '../../bindings';
import type { CommandName } from '../../ipc';
import RequestEditor from '../editor/RequestEditor.svelte';

// Body and settings panels belong to their own regions; the key-value tables are tested through the editor.
vi.mock('../body/BodyEditor.svelte', () => ({ default: () => {} }));
vi.mock('../request-settings/RequestSettings.svelte', () => ({ default: () => {} }));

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

function suggestions(): string[] {
  return [...document.querySelectorAll<HTMLElement>('[data-testid="header-suggest-item"]')].map(
    (el) => el.textContent?.trim() || (el as HTMLOptionElement).value || '',
  );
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

    await commit(field(within(row('X-A') as HTMLElement, 'kv-description')), 'first');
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
    await fireEvent.click(toggle.isConnected ? toggle : nearest(text, 'bulk-toggle'));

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
});
