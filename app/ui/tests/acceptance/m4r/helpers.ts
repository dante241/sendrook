// Helpers shared by the redesign acceptance files: the shared "Shop" world on top of the
// harness IPC mock, boots through the real entry (`src/main.ts` with `?fixture=` / `?view=`),
// lazy loaders for modules (missing ones fail only the test that needs them), raw source and
// repo-file readers, and an independent token cascade + WCAG contrast over `tokens.css`.
//
// Clause → test map lives at the top of each test file.

import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { expect, vi } from 'vitest';
import {
  ID,
  arg,
  boot,
  bootWorkspace,
  byTestId,
  callCount,
  defaultRequests,
  envSnapshot,
  installBrowserStubs,
  kv,
  lastCall,
  one,
  request,
  responseView,
  userSettings,
  variable,
  type Json,
  type World,
} from '../harness';
import { cascade, parseCss, resolveToken, splitTop, type Ctx, type Rule } from '../design-css';
import { inherited, origin } from '../m3/helpers';
import { secretVar } from '../m3b/helpers';

export { ID };

// ---------------------------------------------------------------- shared world

export const ENV = {
  dev: '01HXACCEPTV0000000000000E1',
  prod: '01HXACCEPTV0000000000000E2',
} as const;

/** The collection header every Shop request inherits (`X-Tenant: acme` from `Shop`). */
export const SHOP_ORIGIN = origin('collection', 'Shop', ID.users);

export function shopEnvironments(): Json[] {
  return [
    { id: ENV.dev, name: 'Dev', variables: [variable('baseUrl', 'http://localhost:3000')], color: null },
    {
      id: ENV.prod,
      name: 'Production',
      variables: [variable('baseUrl', 'https://api.shop.example'), secretVar('token')],
      color: 'red',
    },
  ];
}

export function shopEnv(active: string | null = ENV.prod): Json {
  return envSnapshot({
    environments: shopEnvironments(),
    globals: [variable('baseUrl', 'https://api.shop.example')],
    active,
    revision: 1,
  });
}

export function shopRequests(): Record<string, Json> {
  return {
    ...defaultRequests(),
    [ID.login]: request(ID.login, 'Đăng nhập', 'POST', '{{baseUrl}}/login'),
    [ID.list]: request(ID.list, 'List users', 'GET', '{{baseUrl}}/users', {
      params: [kv('page', '1')],
      headers: [kv('Accept', 'application/json')],
    }),
    [ID.del]: request(ID.del, 'Delete user', 'DELETE', '{{baseUrl}}/users/1'),
  };
}

/** 200 JSON, 1 234 bytes, 123 ms (`timing` is in microseconds, as `responseView`'s). */
export function shopResponse(patch: Json = {}): Json {
  const body = `{"users":[${'"x",'.repeat(300)}"end"]}`.padEnd(1234, ' ');
  const view = responseView({ bodyText: body });
  return { ...view, timing: { ...view.timing, total: 123_000 }, ...patch };
}

export function shopWorld(patch: Partial<World> = {}): Partial<World> {
  const tenant = [inherited('X-Tenant', 'acme', SHOP_ORIGIN)];
  return {
    requests: shopRequests(),
    envSnapshot: shopEnv(),
    inheritedHeaders: { [ID.list]: tenant, [ID.login]: tenant, [ID.del]: tenant },
    ...patch,
    handlers: { ...(patch.handlers ?? {}) },
  };
}

/** Boots the Shop world with the workspace open; `settings` default to onboarding already seen. */
export async function bootShop(patch: Partial<World> = {}, opts: { darkScheme?: boolean; app?: Json } = {}) {
  const settings = patch.settings ?? userSettings({ onboarding_seen: true });
  return bootWorkspace(shopWorld({ ...patch, settings }), opts);
}

/** Boots with no workspace open (no recent workspace to restore). */
export async function bootEmpty(patch: Partial<World> = {}, recent: string[] = []) {
  return boot({ settings: userSettings({ recent_workspaces: recent, onboarding_seen: true }), ...patch });
}

// ---------------------------------------------------------------- waiting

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

export async function gone(testid: string, timeout = 3000): Promise<void> {
  await waitFor(() => expect(one(testid)).toBeNull(), { timeout });
}

export async function settle(ms = 30): Promise<void> {
  await new Promise((r) => setTimeout(r, ms));
}

/** Waits until command `cmd` has been invoked exactly `n` times (and stays so for a moment). */
export async function calledTimes(cmd: string, n: number): Promise<void> {
  await waitFor(() => expect(callCount(cmd)).toBe(n));
  await settle();
  expect(callCount(cmd), `${cmd} called again`).toBe(n);
}

/** Argument `name` of the last `cmd` call. */
export function lastArg(cmd: string, name: string): Json {
  return arg(lastCall(cmd), name);
}

export async function click(testid: string, root: ParentNode = document): Promise<HTMLElement> {
  const el = await find(testid, root);
  await fireEvent.click(el);
  return el;
}

/**
 * Selects `value` on a native `<select>` (the element itself or the one inside a `.pop`), or on an in-app
 * select-only combobox (the method picker): opens it and clicks the option `<testid>-option-<value>`.
 */
export async function choose(el: HTMLElement, value: string): Promise<void> {
  if (el.getAttribute('role') === 'combobox') {
    if (el.getAttribute('aria-expanded') !== 'true') await fireEvent.click(el);
    await fireEvent.click(await find(`${el.dataset.testid}-option-${value}`));
    return;
  }
  const select = (el instanceof HTMLSelectElement ? el : el.querySelector('select')) as HTMLSelectElement;
  expect(select, 'a native <select>').not.toBeNull();
  select.value = value;
  await fireEvent.change(select, { target: { value } });
}

/** The options of an in-app combobox, read by opening it (and closing it again with Escape). */
export async function comboOptions(el: HTMLElement): Promise<HTMLElement[]> {
  await fireEvent.click(el);
  const list = await find(`${el.dataset.testid}-menu`);
  const options = Array.from(list.querySelectorAll<HTMLElement>('[role="option"]'));
  await fireEvent.keyDown(el, { key: 'Escape' });
  return options;
}

export function selectOf(el: HTMLElement): HTMLSelectElement {
  const select = (el instanceof HTMLSelectElement ? el : el.querySelector('select')) as HTMLSelectElement | null;
  if (!select) throw new Error(`${el.dataset.testid} has no <select>`);
  return select;
}

export function optionValues(el: HTMLElement): string[] {
  return Array.from(selectOf(el).options).map((o) => o.value);
}

export function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
}

/** Open dialogs / alert dialogs on the page. */
export function dialogs(role: 'dialog' | 'alertdialog' = 'alertdialog'): HTMLElement[] {
  return Array.from(document.querySelectorAll<HTMLElement>(`[role="${role}"]`));
}

// ---------------------------------------------------------------- notifications

export async function statusMessage(): Promise<HTMLElement> {
  return find('status-message');
}

export async function errorCard(code: string): Promise<HTMLElement> {
  return waitFor(() => {
    const card = byTestId('error-card').find((c) => text(one('error-card-code', c)) === code);
    if (!card) throw new Error(`error-card ${code} not shown`);
    return card;
  });
}

// ---------------------------------------------------------------- modules

const LAZY = import.meta.glob(['../../../src/**/*.ts', '../../../src/**/*.svelte', '!../../../src/**/*.test.ts']);

/** Imports `app/ui/src/<rel>`; a module that does not exist yet fails only the calling test. */
export async function load<T = Json>(rel: string): Promise<T> {
  const loader = LAZY[`../../../src/${rel}`];
  if (!loader) throw new Error(`app/ui/src/${rel} is missing`);
  return (await loader()) as T;
}

/** Whether `app/ui/src/<rel>` exists. */
export function exists(rel: string): boolean {
  return `../../../src/${rel}` in LAZY || repoFile(`app/ui/src/${rel}`) !== null;
}

// ---------------------------------------------------------------- sources on disk

type Fs = {
  readFileSync(path: URL, encoding: 'utf8'): string;
  readdirSync(path: URL, opts: { recursive: true }): string[];
  existsSync(path: URL): boolean;
  statSync(path: URL): { isDirectory(): boolean };
};
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule('node:fs') as Fs;

// The acceptance config runs from `app/ui`; `import.meta.url` of a helper module is not a file URL
// under jsdom, so the repo root comes from the working directory.
const cwd = (globalThis as unknown as { process: { cwd(): string } }).process.cwd();
const REPO = new URL(`file://${cwd.replace(/\/app\/ui\/?$/, '')}/`);

/** Text of `<repo>/<path>`, or null when absent. Read from disk (Vitest blanks CSS imports). */
export function repoFile(path: string): string | null {
  const url = new URL(path, REPO);
  return fs.existsSync(url) && !fs.statSync(url).isDirectory() ? fs.readFileSync(url, 'utf8') : null;
}

export function mustRead(path: string): string {
  const t = repoFile(path);
  if (t === null) throw new Error(`${path} is missing`);
  return t;
}

/** Files under `<repo>/<dir>` (relative to it, `/`-separated), recursively; [] when absent. */
export function repoFiles(dir: string): string[] {
  const url = new URL(dir.endsWith('/') ? dir : `${dir}/`, REPO);
  if (!fs.existsSync(url)) return [];
  return fs
    .readdirSync(url, { recursive: true })
    .map((p) => String(p).replaceAll('\\', '/'))
    .filter((p) => !fs.statSync(new URL(p, url)).isDirectory());
}

/** `[path, text]` for files under `app/ui/<dir>` matching `re` (path relative to `app/ui/`). */
export function uiSources(dir: string, re: RegExp): [string, string][] {
  return repoFiles(`app/ui/${dir}`)
    .map((p) => `${dir}/${p}`)
    .filter((p) => re.test(p) && !p.includes('node_modules'))
    .map((p) => [p, mustRead(`app/ui/${p}`)]);
}

export function lineOf(src: string, index: number): number {
  return src.slice(0, index).split('\n').length;
}

// ---------------------------------------------------------------- entry boot

const html = () => document.documentElement;

/** Clears what a previous entry boot left on `<html>` and in `<body>`. */
export function resetPage(): void {
  cleanup();
  for (const attr of [...html().getAttributeNames()]) {
    if (attr.startsWith('data-') || attr === 'class' || attr === 'style' || attr === 'lang') html().removeAttribute(attr);
  }
  document.body.innerHTML = '<div id="app"></div>';
}

/**
 * Boots the real entry `src/main.ts` on `/<search>` (e.g. `?fixture=main&theme=dark`,
 * `?view=settings`) on a fresh module graph. `before` runs after the module reset, e.g. to
 * install an IPC mock for a `?view=` window.
 */
export async function bootEntry(search: string, before?: () => void | Promise<void>): Promise<void> {
  resetPage();
  installBrowserStubs({ darkScheme: /theme=dark/.test(search) });
  window.history.replaceState(null, '', `/${search}`);
  vi.resetModules();
  await before?.();
  await load('main.ts');
}

export async function fixtureReady(timeout = 8000): Promise<void> {
  await waitFor(() => expect(html().hasAttribute('data-fixture-ready')).toBe(true), { timeout });
}

// ---------------------------------------------------------------- tokens + contrast

export function tokenSheet(): Rule[] {
  return parseCss(mustRead('app/ui/src/lib/styles/tokens.css'));
}

export function componentsSheet(): Rule[] {
  return parseCss(mustRead('app/ui/src/lib/styles/components.css'));
}

export interface Rgba {
  r: number;
  g: number;
  b: number;
  a: number;
}

const BLACK: Rgba = { r: 0, g: 0, b: 0, a: 1 };
const WHITE: Rgba = { r: 1, g: 1, b: 1, a: 1 };

function num(s: string, scale: number): number {
  const t = s.trim();
  return t.endsWith('%') ? parseFloat(t) / 100 : parseFloat(t) / scale;
}

function mix(a: Rgba, b: Rgba, pa: number): Rgba {
  // `color-mix(in srgb, …)`: premultiplied interpolation.
  const alpha = a.a * pa + b.a * (1 - pa);
  if (alpha === 0) return { r: 0, g: 0, b: 0, a: 0 };
  const ch = (x: number, y: number) => (x * a.a * pa + y * b.a * (1 - pa)) / alpha;
  return { r: ch(a.r, b.r), g: ch(a.g, b.g), b: ch(a.b, b.b), a: alpha };
}

/** Independent colour reader: hex, `rgb()`/`rgba()`, `color-mix(in srgb, …)`, named basics. */
export function color(input: string): Rgba {
  const v = input.trim().toLowerCase();
  if (v === 'transparent') return { r: 0, g: 0, b: 0, a: 0 };
  if (v === 'white' || v === '#fff') return WHITE;
  if (v === 'black') return BLACK;
  const hex = v.match(/^#([0-9a-f]{3,8})$/);
  if (hex) {
    const h = hex[1].length <= 4 ? [...hex[1]].map((c) => c + c).join('') : hex[1];
    const n = (i: number) => parseInt(h.slice(i, i + 2), 16) / 255;
    return { r: n(0), g: n(2), b: n(4), a: h.length === 8 ? n(6) : 1 };
  }
  const fn = v.match(/^([a-z-]+)\((.*)\)$/s);
  if (!fn) throw new Error(`unsupported colour "${input}"`);
  const [, name, body] = fn;
  if (name === 'rgb' || name === 'rgba') {
    const parts = body.replace('/', ' ').split(/[\s,]+/).filter(Boolean);
    return { r: num(parts[0], 255), g: num(parts[1], 255), b: num(parts[2], 255), a: parts[3] === undefined ? 1 : num(parts[3], 1) };
  }
  if (name === 'color-mix') {
    const [space, a, b] = splitTop(body, ',').map((s) => s.trim());
    if (!/^in\s+srgb$/.test(space)) throw new Error(`unsupported colour space in "${input}"`);
    const part = (s: string) => {
      const m = s.match(/^(.*?)(?:\s+(\d+(?:\.\d+)?)%)?$/s)!;
      return { c: color(m[1]), p: m[2] === undefined ? null : parseFloat(m[2]) / 100 };
    };
    const pa = part(a);
    const pb = part(b);
    const wa = pa.p ?? (pb.p === null ? 0.5 : 1 - pb.p);
    return mix(pa.c, pb.c, wa);
  }
  throw new Error(`unsupported colour function "${input}"`);
}

export function over(fg: Rgba, bg: Rgba): Rgba {
  const a = fg.a + bg.a * (1 - fg.a);
  if (a === 0) return { r: 0, g: 0, b: 0, a: 0 };
  const m = (f: number, b: number) => (f * fg.a + b * bg.a * (1 - fg.a)) / a;
  return { r: m(fg.r, bg.r), g: m(fg.g, bg.g), b: m(fg.b, bg.b), a };
}

function lin(c: number): number {
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

export function luminance(c: Rgba): number {
  return 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
}

/** WCAG 2.x ratio of `fg` composited on opaque `bg`. */
export function ratio(fg: Rgba, bg: Rgba): number {
  const f = luminance(over(fg, bg));
  const b = luminance(bg);
  return (Math.max(f, b) + 0.05) / (Math.min(f, b) + 0.05);
}

/** Token values on `<html>` for a theme/media context, fully resolved. */
export class Tokens {
  readonly map: Map<string, string>;
  constructor(
    readonly ctx: Ctx,
    rules: Rule[] = tokenSheet(),
  ) {
    this.map = cascade(rules, ctx);
  }
  has(name: string): boolean {
    return this.map.has(name);
  }
  raw(name: string): string {
    const v = this.map.get(name);
    if (v === undefined) throw new Error(`token ${name} is not defined`);
    return v.trim();
  }
  value(name: string): string {
    return resolveToken(this.map, name).trim();
  }
  color(name: string): Rgba {
    return color(this.value(name));
  }
  /** `name` made opaque over `under` (or the theme canvas). */
  solid(name: string, under?: string): Rgba {
    let c = this.color(name);
    if (c.a < 1 && under) c = over(c, this.solid(under));
    if (c.a < 1) c = over(c, this.ctx.theme === 'dark' ? BLACK : WHITE);
    return c;
  }
}

/** Hex of an opaque colour, upper case (`#1E1E20`). */
export function hex(c: Rgba): string {
  const h = (x: number) => Math.round(x * 255).toString(16).padStart(2, '0');
  return `#${h(c.r)}${h(c.g)}${h(c.b)}`.toUpperCase();
}
