// Cookies dialog (AC-16.b list/edit/delete/clear, AC-16.c reloads, AC-16.d strings): `CookiesDialog`
// over the `cookies` store, driven through the DOM (`data-testid`, ARIA) and the mocked IPC.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang, tCode } from '../../i18n';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import type { CookieRow, CookieSnapshot } from '../../bindings';
import { notify } from '../../stores/notify';
import ErrorCard from '../../ui/ErrorCard.svelte';
import type * as CookiesModule from '../../stores/cookies';
import type * as DialogModule from './CookiesDialog.svelte';
import { confirmTopDialog, openDialogCount, setValue } from '../../../../tests/acceptance/m3/helpers';

type Json = any;

// Loaded by glob: a missing module fails each test's assertions instead of the whole file's import.
const first = <T>(mods: Record<string, T>): T | undefined => Object.values(mods)[0];
const store = first(import.meta.glob<typeof CookiesModule>('../../stores/cookies.ts', { eager: true }));
const Dialog = first(import.meta.glob<typeof DialogModule>('./CookiesDialog.svelte', { eager: true }));

const locales = import.meta.glob('../../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

/** `[id, value]` of every message of `language` (only `file` when given). */
function entries(language: string, file: string | null = null): Array<[string, string]> {
  return Object.entries(locales)
    .filter(([path]) => path.split('/').at(-2) === language && (!file || path.endsWith(`/${file}`)))
    .flatMap(([, text]) =>
      [...text.matchAll(/^([A-Za-z][\w-]*)\s*=[ \t]*(.*)$/gm)].map((m): [string, string] => [m[1], m[2].trim()]),
    );
}

/** Ids of plain (argument-free) messages of `language` whose text appears in `text`. */
function messagesIn(language: string, text: string, file: string | null = null): string[] {
  return entries(language, file)
    .filter(([, v]) => v.length >= 3 && !v.includes('{') && text.includes(v))
    .map(([id]) => id);
}

const settle = (ms = 20) => new Promise((r) => setTimeout(r, ms));
const byTestId = (id: string, root: ParentNode = document) =>
  Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const one = (id: string, root: ParentNode = document) => byTestId(id, root)[0] ?? null;

async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id, root);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

/** `name` argument of a command call, whether sent camelCase or snake_case. */
function arg(call: Json, snake: string): unknown {
  const camel = snake.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());
  return camel in call ? call[camel] : call[snake];
}

const last = (cmd: string): Json => calls(cmd as Json).at(-1);
const count = (cmd: string) => calls(cmd as Json).length;

/** Text a user sees or hears in `root`: content, input values, titles and ARIA labels. */
function visibleText(root: Element): string {
  const values = Array.from(root.querySelectorAll<HTMLInputElement>('input, textarea')).map((i) => i.value);
  const attrs = Array.from(root.querySelectorAll<HTMLElement>('[title], [aria-label]')).flatMap((e) => [
    e.title,
    e.getAttribute('aria-label') ?? '',
  ]);
  return [root.textContent ?? '', root.getAttribute('aria-label') ?? '', ...values, ...attrs].join(' ');
}

function cookie(domain: string, name: string, value: string, patch: Partial<CookieRow> = {}): CookieRow {
  return {
    domain,
    path: '/',
    name,
    value,
    expires: null,
    secure: false,
    http_only: false,
    same_site: null,
    host_only: true,
    persistent: false,
    ...patch,
  } as CookieRow;
}

/** b.test first in the engine's answer so the dialog must sort; the Vietnamese value is user data. */
function jar(patch: Partial<CookieSnapshot> = {}): CookieSnapshot {
  return {
    revision: 4,
    cookies: [
      cookie('b.test', 'sid', 'bbb', { secure: true, http_only: true, persistent: true, expires: '2030-05-06T07:08:09Z' }),
      // Same expiry as `sid` but no Secure/HttpOnly: what differs between the two rows is the flags.
      cookie('b.test', 'keep', 'kkk', { persistent: true, expires: '2030-05-06T07:08:09Z' }),
      cookie('a.test', 'theme', 'dark', { path: '/app' }),
      cookie('a.test', 'lang', 'xin chào'),
    ],
    ...patch,
  } as CookieSnapshot;
}

let world: { snap: CookieSnapshot };

/** An engine holding `world`: each CAS write answers the next snapshot (revision + 1). */
function engine(handlers: Record<string, (a: Json) => unknown> = {}) {
  const bump = (cookies: CookieRow[]) => {
    world.snap = { revision: world.snap.revision + 1, cookies } as CookieSnapshot;
    return world.snap;
  };
  const same = (c: CookieRow, d: string, p: string, n: string) => c.domain === d && c.path === p && c.name === n;
  const base: Record<string, (a: Json) => unknown> = {
    cookie_list: () => world.snap,
    cookie_set: (a) =>
      bump([...world.snap.cookies.filter((c) => !same(c, a.row.domain, a.row.path, a.row.name)), a.row]),
    cookie_delete: (a) =>
      bump(world.snap.cookies.filter((c) => !same(c, String(a.domain), String(a.path), String(a.name)))),
    cookie_clear: (a) => bump(a.domain == null ? [] : world.snap.cookies.filter((c) => c.domain !== a.domain)),
    ...handlers,
  };
  const routed = new Proxy(
    {},
    {
      get: (_, cmd: string) => (a: Json) => {
        const h = base[cmd];
        if (!h) throw { code: 'engine.internal', message: `unmocked command ${cmd}`, detail: { message: cmd } };
        return h(a);
      },
    },
  );
  mockCommands(routed as Json);
}

/** Loads the jar through the store, mounts the dialog and waits for every row. */
async function mount(onclose: () => void = () => {}): Promise<HTMLElement> {
  expect(store?.cookies, 'stores/cookies.ts exports cookies').toBeTruthy();
  expect(Dialog, 'CookiesDialog.svelte').toBeTruthy();
  await store!.cookies.load();
  render(Dialog!.default, { props: { onclose } });
  const dlg = await find('cookies-dialog');
  await waitFor(() => expect(byTestId('cookie-row', dlg).length).toBe(world.snap.cookies.length));
  return dlg;
}

function rowOf(dlg: HTMLElement, name: string): HTMLElement {
  const r = byTestId('cookie-row', dlg).find((el) => visibleText(el).includes(name));
  if (!r) throw new Error(`no cookie-row ${name}`);
  return r;
}

function domainOf(dlg: HTMLElement, domain: string): HTMLElement {
  const d = byTestId('cookie-domain', dlg).find((el) => (el.textContent ?? '').includes(domain));
  if (!d) throw new Error(`no cookie-domain ${domain}`);
  return d;
}

/** `testid` inside `scope`, else the first one in the dialog after `scope`. */
function control(dlg: HTMLElement, scope: HTMLElement, testid: string): HTMLElement {
  const inside = one(testid, scope);
  if (inside) return inside;
  const after = byTestId(testid, dlg).find((el) => scope.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING);
  if (!after) throw new Error(`no ${testid} for scope`);
  return after;
}

const follows = (a: Element, b: Element) => Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);

/** Edits the value of cookie `name` and saves it (a save button when there is one). */
async function editValue(dlg: HTMLElement, name: string, value: string) {
  const r = rowOf(dlg, name);
  await setValue(control(dlg, r, 'cookie-value') as HTMLInputElement, value);
  const save = one('cookie-save', r) ?? one('cookie-save', dlg);
  if (save) await fireEvent.click(save);
}

beforeEach(() => {
  setLang('en');
  notify.clear();
  world = { snap: jar() };
  engine();
});

afterEach(() => {
  cleanup();
  notify.clear();
  vi.restoreAllMocks();
});

describe('CookiesDialog listing and editing', () => {
  it('ac16_b_rows_grouped_by_domain_sorted', async () => {
    const dlg = await mount();
    const domains = byTestId('cookie-domain', dlg).map((d) => (d.textContent ?? '').trim());
    expect(domains.length).toBe(2);
    expect(domains[0]).toContain('a.test');
    expect(domains[1]).toContain('b.test');
    const a = domainOf(dlg, 'a.test');
    const b = domainOf(dlg, 'b.test');
    for (const name of ['theme', 'lang']) {
      const r = rowOf(dlg, name);
      expect(follows(a, r) || a.contains(r)).toBe(true);
      expect(follows(r, b)).toBe(true);
    }
    const sid = rowOf(dlg, 'sid');
    expect(follows(b, sid) || b.contains(sid)).toBe(true);
  });

  it('ac16_b_each_row_shows_name_value_path_expires_and_flags', async () => {
    const dlg = await mount();
    const theme = visibleText(rowOf(dlg, 'theme'));
    for (const part of ['theme', 'dark', '/app']) expect(theme).toContain(part);
    const sid = visibleText(rowOf(dlg, 'sid'));
    for (const part of ['sid', 'bbb', '2030']) expect(sid).toContain(part);
    // Secure / HttpOnly set on `sid` and not on `keep` (same expiry): the two rows must render differently,
    // as text present vs absent or as checked vs unchecked controls.
    const look = (r: HTMLElement, own: string[]) => {
      const words = visibleText(r)
        .split(/[^\p{L}\p{N}]+/u)
        .filter((w) => w && !own.includes(w))
        .sort();
      const states = Array.from(r.querySelectorAll<HTMLElement>('input[type="checkbox"], [aria-checked], [aria-pressed]')).map(
        (c) => (c instanceof HTMLInputElement ? String(c.checked) : `${c.getAttribute('aria-checked')}${c.getAttribute('aria-pressed')}`),
      );
      return `${words.join(' ')}|${states.sort().join(' ')}`;
    };
    expect(look(rowOf(dlg, 'sid'), ['sid', 'bbb'])).not.toBe(look(rowOf(dlg, 'keep'), ['keep', 'kkk']));
  });

  it('ac16_b_edit_value_calls_cookie_set_once_with_current_revision', async () => {
    const dlg = await mount();
    await editValue(dlg, 'theme', 'light');
    await waitFor(() => expect(count('cookie_set')).toBe(1));
    await settle(50);
    expect(count('cookie_set')).toBe(1);
    const call = last('cookie_set');
    expect(arg(call, 'expected_revision')).toBe(4);
    expect(call.row).toMatchObject({ domain: 'a.test', path: '/app', name: 'theme', value: 'light' });
  });

  it('ac16_b_delete_calls_cookie_delete', async () => {
    const dlg = await mount();
    await fireEvent.click(control(dlg, rowOf(dlg, 'lang'), 'cookie-delete'));
    await waitFor(() => expect(count('cookie_delete')).toBe(1));
    expect(last('cookie_delete')).toMatchObject({ domain: 'a.test', path: '/', name: 'lang' });
    expect(arg(last('cookie_delete'), 'expected_revision')).toBe(4);
    await waitFor(() => expect(byTestId('cookie-row', dlg).length).toBe(3));
  });

  it('ac16_b_clear_domain_asks_then_calls_cookie_clear', async () => {
    const dlg = await mount();
    const before = openDialogCount();
    await fireEvent.click(control(dlg, domainOf(dlg, 'b.test'), 'cookie-clear-domain'));
    await settle(50);
    expect(count('cookie_clear')).toBe(0);
    await confirmTopDialog(before);
    await waitFor(() => expect(count('cookie_clear')).toBe(1));
    expect(last('cookie_clear').domain).toBe('b.test');
    expect(arg(last('cookie_clear'), 'expected_revision')).toBe(4);
  });

  it('ac16_b_clear_all_asks_then_calls_cookie_clear_null', async () => {
    const dlg = await mount();
    const before = openDialogCount();
    await fireEvent.click(await find('cookie-clear-all', dlg));
    await settle(50);
    expect(count('cookie_clear')).toBe(0);
    await confirmTopDialog(before);
    await waitFor(() => expect(count('cookie_clear')).toBe(1));
    expect(last('cookie_clear').domain ?? null).toBeNull();
    expect(arg(last('cookie_clear'), 'expected_revision')).toBe(4);
  });

  it('ac16_b_add_control_present', async () => {
    const dlg = await mount();
    const add = await find('cookie-add', dlg);
    expect((add as HTMLButtonElement).disabled ?? false).toBe(false);
  });

  it('ac16_b_close_control_calls_onclose', async () => {
    const onclose = vi.fn();
    const dlg = await mount(onclose);
    const name = (b: HTMLElement) => `${b.getAttribute('aria-label') ?? ''} ${b.title} ${b.textContent ?? ''}`;
    const close = Array.from(dlg.querySelectorAll<HTMLButtonElement>('button')).find((b) => /close|đóng/i.test(name(b)));
    expect(close, 'a close button in the dialog').toBeTruthy();
    await fireEvent.click(close!);
    await waitFor(() => expect(onclose).toHaveBeenCalled());
  });
});

describe('CookiesDialog reloads', () => {
  it('ac16_c_changed_event_reloads_the_list', async () => {
    const dlg = await mount();
    const lists = count('cookie_list');
    world.snap = jar({ revision: 5, cookies: [cookie('c.test', 'fresh', 'yes')] });
    await emitEvent('cookies://changed', { revision: 5 });
    await waitFor(() => expect(count('cookie_list')).toBeGreaterThan(lists));
    await waitFor(() => expect(byTestId('cookie-row', dlg).length).toBe(1));
    expect(visibleText(dlg)).toContain('c.test');
  });

  it('ac16_c_stale_revision_toast_and_reload', async () => {
    const fresh = jar({ revision: 9, cookies: [cookie('a.test', 'theme', 'fresh', { path: '/app' })] });
    engine({
      cookie_set: () => {
        world.snap = fresh;
        throw { code: 'cookies.stale_revision', message: 'stale', detail: {} };
      },
    });
    render(ErrorCard);
    const dlg = await mount();
    const lists = count('cookie_list');
    await editValue(dlg, 'theme', 'mine');
    const toast = await waitFor(() => {
      const el = byTestId('error-card').find((t) => t.dataset.code === 'cookies.stale_revision');
      if (!el) throw new Error('no stale toast');
      return el;
    });
    expect(toast.textContent).toContain(tCode('cookies.stale_revision'));
    await waitFor(() => expect(count('cookie_list')).toBeGreaterThan(lists));
    await waitFor(() => expect(byTestId('cookie-row', dlg).length).toBe(1));
    expect(visibleText(dlg)).toContain('fresh');
    await settle(50);
    expect(count('cookie_set')).toBe(1);
  });
});

describe('CookiesDialog strings', () => {
  const keys = (language: string) =>
    entries(language, 'cookies.ftl')
      .map(([k]) => k)
      .sort();

  it('ac16_d_cookies_ftl_same_keys_in_en_and_vi', () => {
    expect(keys('en').length).toBeGreaterThan(0);
    expect(keys('vi')).toEqual(keys('en'));
  });

  it('ac16_d_vi_dialog_chrome_from_vi_ftl_user_data_verbatim', async () => {
    setLang('vi');
    const dlg = await mount();
    const text = visibleText(dlg);
    expect(messagesIn('vi', text, 'cookies.ftl').length).toBeGreaterThan(0);
    expect(text).toContain('xin chào');
  });
});
