// Helpers shared by the desktop-pro acceptance files: palette driving, big trees,
// locale key checks and small waiting utilities. Everything goes through the DOM
// (`data-testid`, ARIA) and the mocked IPC of `../harness`.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { expect } from 'vitest';
import { ID, byTestId, ipcLog, localeSources, one, press, request, tr, treeNode, type Json } from '../harness';

/** What `tCode(code, args)` renders in `lang`. */
export function trCode(lang: string, code: string, args: Record<string, string | number> = {}): string {
  return tr(lang, code.replaceAll('.', '-'), args);
}

/** A ULID-shaped id, distinct per `n`. */
export function ulid(prefix: string, n: number): string {
  const tail = String(n).padStart(6, '0');
  return `01HXACCEPT${prefix}${'0'.repeat(26 - 10 - prefix.length - tail.length)}${tail}`;
}

/** Waits for `testid` to render and returns it. */
export async function find(testid: string, root: ParentNode = document, timeout = 3000): Promise<HTMLElement> {
  return waitFor(
    () => {
      const el = one(testid, root);
      if (!el) throw new Error(`${testid} not rendered`);
      return el;
    },
    { timeout },
  );
}

export async function gone(testid: string): Promise<void> {
  await waitFor(() => expect(one(testid)).toBeNull());
}

/** Lets pending promises and Svelte updates settle. */
export async function settle(ms = 20): Promise<void> {
  await new Promise((r) => setTimeout(r, ms));
}

/** Waits for a `testid` element under `root` matching `pred`. */
export async function findWhere(testid: string, pred: (el: HTMLElement) => boolean, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = byTestId(testid, root).find(pred);
    if (!el) throw new Error(`no matching ${testid}`);
    return el;
  });
}

/** Number of app commands invoked so far. */
export function ipcCount(): number {
  return ipcLog.length;
}

/** Whether `key` is defined in `locales/<lang>/*.ftl`. */
export function hasKey(lang: 'en' | 'vi', key: string): boolean {
  return Object.entries(localeSources()).some(
    ([path, text]) => path.includes(`/locales/${lang}/`) && text.split('\n').some((l) => l.split('=')[0].trim() === key && l.includes('=')),
  );
}

/** Gives `el` a fixed box (jsdom has no layout). */
export function fakeRect(el: HTMLElement, size = 1000) {
  el.getBoundingClientRect = () =>
    ({ x: 0, y: 0, left: 0, top: 0, right: size, bottom: size, width: size, height: size, toJSON() {} }) as DOMRect;
}

/** Pointer + mouse drag of `handle` from 500,500 through `points`, released at the last one. */
export async function drag(handle: HTMLElement, points: number[]) {
  await fireEvent.pointerDown(handle, { clientX: 500, clientY: 500, pointerId: 1, buttons: 1 });
  await fireEvent.mouseDown(handle, { clientX: 500, clientY: 500, buttons: 1 });
  let at = { clientX: 500, clientY: 500, pointerId: 1, bubbles: true, buttons: 1 };
  for (const p of points) {
    at = { ...at, clientX: p, clientY: p };
    for (const target of [handle, window as never, document as never]) {
      await fireEvent.pointerMove(target, at);
      await fireEvent.mouseMove(target, at);
    }
  }
  for (const target of [handle, window as never, document as never]) {
    await fireEvent.pointerUp(target, at);
    await fireEvent.mouseUp(target, at);
  }
}

// ---------------------------------------------------------------- big trees

/** `n` requests `Item <i>` in one collection; returns world patch pieces. */
export function bigWorkspace(n: number, name = (i: number) => `Item ${i}`, url = (i: number) => `https://api.x/item/${i}`) {
  const requests: Record<string, Json> = {};
  const ids: string[] = [];
  for (let i = 0; i < n; i++) {
    const id = ulid('B', i);
    ids.push(id);
    requests[id] = request(id, name(i), 'GET', url(i));
  }
  const tree = {
    root: '/w',
    name: 'Big WS',
    read_only: false,
    nodes: [treeNode(ID.users, 'Collection', 'Users', ids.map((id) => treeNode(id, 'Request', requests[id].name, [], 'GET', requests[id].url)))],
  };
  const handlers = {
    workspace_open: () => ({ tree, warnings: [] }),
    workspace_tree: () => tree,
  };
  return { requests, ids, tree, handlers };
}

// ---------------------------------------------------------------- palette

export function paletteInput(): HTMLInputElement {
  const el = one('palette-input');
  if (!el) throw new Error('palette-input not rendered');
  return el as HTMLInputElement;
}

export function options(): HTMLElement[] {
  return byTestId('palette-option');
}

export function option(id: string): HTMLElement | undefined {
  return options().find((o) => o.dataset.id === id);
}

export async function openPalette(): Promise<HTMLInputElement> {
  press('k', { mod: true, code: 'KeyK' });
  await find('palette');
  await waitFor(() => expect(document.activeElement).toBe(paletteInput()));
  return paletteInput();
}

export async function query(text: string): Promise<void> {
  const input = paletteInput();
  await fireEvent.input(input, { target: { value: text } });
  await settle();
}

export async function waitOption(id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const o = option(id);
    if (!o) throw new Error(`no palette option ${id}`);
    return o;
  });
}

/** Moves the active option with ArrowDown until it is `el`. */
export async function activate(el: HTMLElement): Promise<void> {
  const input = paletteInput();
  for (let i = 0; i < 200 && input.getAttribute('aria-activedescendant') !== el.id; i++) {
    await fireEvent.keyDown(input, { key: 'ArrowDown' });
  }
  expect(input.getAttribute('aria-activedescendant')).toBe(el.id);
}

/** Runs command `id` from the palette (type, highlight, Enter). */
export async function runFromPalette(id: string, text = '>'): Promise<void> {
  await openPalette();
  await query(text);
  const el = await waitFor(() => {
    const o = option(id);
    if (!o) throw new Error(`no palette option ${id}`);
    return o;
  });
  await activate(el);
  await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
  await settle();
}
