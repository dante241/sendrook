// Helpers of the mock server acceptance files: the "Fixture GUI" mock data as mocked IPC (`mock_server_list`
// with `Users mock` running on 4010 and `Petstore mock` stopped, `mock_list`, the 4 hits of `m-users`), the
// API Design window of the M9A helpers rendered over it, backend `mock://` events, the mock store loaded
// at run time (so a file that cannot resolve it yet still lists), and lookups by `data-testid`, role and
// Fluent text only.

import { waitFor } from '@testing-library/svelte';
import { expect } from 'vitest';
import type { Readable } from 'svelte/store';
import type { ErrorInfo, MockHit, MockInfo, MockKnobs, SavedMock } from '../../../src/lib/bindings';
import { emitEvent } from '../../../src/test/ipc-mock';
import { SOURCES, parseCss, selectors, type Rule } from '../design-css';
import { LABEL, USERS, PETSTORE, all, calls, closeApiDesign, errorInfo, find, one, openApiDesign, settle, text, textNodes, tr, type ApiDesignOptions, type Json } from '../m9a/helpers';

export { LABEL, USERS, PETSTORE, all, calls, closeApiDesign, errorInfo, find, one, settle, text, textNodes, tr, type Json };

// ---------------------------------------------------------------- fixture GUI

export const USERS_URL = 'http://127.0.0.1:4010';

/** `mock_server_list` of the fixture GUI. */
export function savedMocks(): Json[] {
  return [
    { id: 'm-users', workspace_id: 'w1', root: '/w', name: 'Users mock', source: { type: 'spec', path: USERS }, port: 4010, knobs: { latency_ms: 120, error_rate: 5 }, seed: null },
    { id: 'm-pets', workspace_id: 'w1', root: '/w', name: 'Petstore mock', source: { type: 'spec', path: PETSTORE }, port: 4011, knobs: { latency_ms: 0, error_rate: 0 }, seed: null },
  ];
}

/** A `MockInfo` of the fixture GUI (`m-users` running on 4010). */
export function mockInfo(patch: Json = {}): Json {
  return {
    id: 'm-users',
    name: 'Users mock',
    source: { type: 'spec', path: USERS },
    port: 4010,
    url: USERS_URL,
    running: true,
    knobs: { latency_ms: 120, error_rate: 5 },
    operations: 5,
    examples: 6,
    error: null,
    warnings: [],
    ...patch,
  };
}

/** `mock_list` of the fixture GUI. */
export function runningMocks(): Json[] {
  return [mockInfo()];
}

/** A `MockHit` of `m-users`. */
export function hit(seq: number, patch: Json = {}): Json {
  return { mock: 'm-users', seq, at_ms: 1_700_000_000_000 + seq * 1000, method: 'GET', path: '/users', status: 200, ms: 120, source: { kind: 'generated' }, operation: 'GET /users', ...patch };
}

/** `mock_traffic({id: "m-users"})` of the fixture GUI: 4 hits, oldest first. */
export function usersTraffic(): Json[] {
  return [
    hit(1, { method: 'GET', path: '/users?page=1', status: 200, ms: 124, source: { kind: 'example', name: 'page 1' }, operation: 'GET /users' }),
    hit(2, { method: 'POST', path: '/users', status: 201, ms: 131, source: { kind: 'example', name: '201 Created' }, operation: 'POST /users' }),
    hit(3, { method: 'POST', path: '/users', status: 500, ms: 120, source: { kind: 'injected' }, operation: 'POST /users' }),
    hit(4, { method: 'GET', path: '/users/43', status: 200, ms: 122, source: { kind: 'generated' }, operation: 'GET /users/{id}' }),
  ];
}

type Handler = (args: Json) => unknown;

/** The mock commands of the fixture GUI. */
export function mockHandlers(): Record<string, Handler> {
  return {
    mock_server_list: () => savedMocks(),
    mock_list: () => runningMocks(),
    mock_traffic: ({ id }) => (id === 'm-users' ? usersTraffic() : []),
    mock_start: ({ id }) => mockInfo({ id, running: true }),
    mock_stop: () => true,
    mock_update: ({ id, knobs }) => mockInfo({ id, knobs }),
    mock_server_create: ({ path }) => ({ ...savedMocks()[1], id: 'm-new', source: { type: 'spec', path } }),
    mock_server_delete: () => null,
  };
}

/** Renders the API Design window over the fixture GUI with its mock data (`opts.handlers` win). */
export async function openMockDesign(opts: ApiDesignOptions = {}): Promise<void> {
  await openApiDesign({ ...opts, handlers: { ...mockHandlers(), ...opts.handlers } });
}

/** Opens `path` from the Specs sidebar and waits for its `spec_read`. */
export async function openSpec(path: string): Promise<void> {
  const row = await waitFor(() => {
    const r = all('spec-row').find((x) => x.dataset.path === path);
    if (!r) throw new Error(`no spec row ${path}`);
    return r;
  });
  const before = calls('spec_read').length;
  row.click();
  await waitFor(() => expect(calls('spec_read').slice(before)).toContainEqual({ path }));
}

// ---------------------------------------------------------------- events

/** `mock://traffic` from the engine to this window. */
export function trafficEvent(h: Json): Promise<void> {
  return emitEvent('mock://traffic', h, LABEL);
}

/** `mock://changed` from the engine to this window. */
export function changedEvent(info: Json): Promise<void> {
  return emitEvent('mock://changed', info, LABEL);
}

// ---------------------------------------------------------------- store

export type MockRow = { saved: SavedMock; info: MockInfo | null };

/** The contract of `lib/stores/mock.ts`. */
export interface MockStore {
  mocks: Readable<MockRow[]>;
  mockFor(path: string | null): Readable<MockRow | null>;
  traffic: Readable<Map<string, MockHit[]>>;
  barErrors: Readable<Map<string, ErrorInfo>>;
  loadMocks(): Promise<void>;
  toggleMock(path: string): Promise<void>;
  startMock(id: string): Promise<void>;
  stopMock(id: string): Promise<void>;
  deleteMock(id: string): Promise<void>;
  setKnobs(id: string, knobs: MockKnobs): void;
  followMocks(): Promise<() => void>;
  resetMocks(): void;
}

const STORE = '../../../src/lib/stores/mock';

/** The mock store module, resolved when a test runs. */
export async function mockStore(): Promise<MockStore> {
  return (await import(/* @vite-ignore */ STORE)) as MockStore;
}

/** The current value of a readable. */
export function value<T>(store: Readable<T>): T {
  let out!: T;
  store.subscribe((v) => (out = v))();
  return out;
}

/** Seqs of the traffic list of mock `id`, or `undefined` when it has no key. */
export function seqs(store: MockStore, id: string): number[] | undefined {
  return value(store.traffic)
    .get(id)
    ?.map((h) => Number(h.seq));
}

// ---------------------------------------------------------------- DOM

/** The `mock-server-row` of mock `id`. */
export function serverRow(id: string): HTMLElement {
  const r = all('mock-server-row').find((x) => x.dataset.id === id);
  if (!r) throw new Error(`no mock-server-row ${id}`);
  return r;
}

/** Whether a kit `Switch` (checkbox with `role="switch"`) is on. */
export function isOn(el: HTMLElement): boolean {
  return el.getAttribute('aria-checked') === 'true' || (el as HTMLInputElement).checked === true;
}

/** Whether `el` is (or holds) a kit `MethodBadge`. */
export function isMethodBadge(el: HTMLElement): boolean {
  return el.classList.contains('meth') || el.querySelector('.meth') !== null;
}

/** The `<input>` of a kit `TextField` testid (the testid sits on the input). */
export function input(testid: string): HTMLInputElement {
  const el = one(testid);
  const inp = el instanceof HTMLInputElement ? el : el?.querySelector('input');
  if (!inp) throw new Error(`no input ${testid}`);
  return inp;
}

/** The help text of a kit `TextField` input (`aria-describedby`). */
export function helpOf(inp: HTMLInputElement): string {
  const id = inp.getAttribute('aria-describedby');
  return id ? text(document.getElementById(id)) : '';
}

/** Accessible name of a form control: `aria-label`, `aria-labelledby` or its `<label>`. */
export function nameOf(el: HTMLElement): string {
  const aria = el.getAttribute('aria-label');
  if (aria) return aria;
  const by = el.getAttribute('aria-labelledby');
  if (by) return by.split(/\s+/).map((id) => text(document.getElementById(id))).join(' ');
  const labels = (el as HTMLInputElement).labels;
  return labels && labels.length ? text(labels[0]) : '';
}

export async function waitGone(testid: string): Promise<void> {
  await waitFor(() => expect(one(testid)).toBeNull());
}

// ---------------------------------------------------------------- styles

/** Style rules of the API Design window and its components (Vitest renders no CSS, so they are read from source). */
export function apiDesignRules(): Rule[] {
  const out: Rule[] = [];
  for (const [path, src] of Object.entries(SOURCES)) {
    if (path !== 'ApiDesignWindow.svelte' && !path.startsWith('lib/components/apidesign/')) continue;
    for (const m of src.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) out.push(...parseCss(m[1]));
  }
  return out;
}

/** Own (non-hash) classes of `el`. */
export function classesOf(el: Element): string[] {
  return Array.from(el.classList).filter((c) => !c.startsWith('svelte-'));
}

/** Values of `prop` in the rules whose selector names a class of `el` (and every `extra` fragment). */
export function declsFor(el: Element, prop: string, extra: string[] = []): string[] {
  const cls = classesOf(el).map((c) => `.${c}`);
  const out: string[] = [];
  for (const r of apiDesignRules()) {
    const hit = selectors(r).some((s) => cls.some((c) => new RegExp(`${c.replace('.', '\\.')}(?![\\w-])`).test(s)) && extra.every((x) => s.includes(x)));
    if (!hit) continue;
    for (const d of r.decls) if (d.prop === prop) out.push(d.value.trim());
  }
  return out;
}
