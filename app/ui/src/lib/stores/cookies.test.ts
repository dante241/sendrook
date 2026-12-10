// Cookie jar store (AC-16.b, AC-16.c): the snapshot from `cookie_list`, compare-and-swap writes
// (`cookie_set`, `cookie_delete`, `cookie_clear`) sending the revision of the snapshot shown, a reload
// on `cookies://changed`, and on `cookies.stale_revision` a translated toast plus a reload, never a retry.

import { get, type Readable } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../test/ipc-mock';
import type { CookieRow, CookieSnapshot } from '../bindings';
import type * as CookiesModule from './cookies';
import { notify } from './notify';

type Json = any;

// Loaded by glob: a missing store fails each test's assertions instead of the whole file's import.
const mod = Object.values(import.meta.glob<typeof CookiesModule>('./cookies.ts', { eager: true }))[0];

const settle = (ms = 20) => new Promise((r) => setTimeout(r, ms));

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

function jar(patch: Partial<CookieSnapshot> = {}): CookieSnapshot {
  return {
    revision: 4,
    cookies: [
      cookie('b.test', 'sid', 'bbb', { secure: true, http_only: true, persistent: true, expires: '2030-05-06T07:08:09Z' }),
      cookie('a.test', 'theme', 'dark', { path: '/app' }),
      cookie('a.test', 'lang', 'vi'),
    ],
    ...patch,
  } as CookieSnapshot;
}

/** `name` argument of a command call, whether sent camelCase or snake_case. */
function arg(call: Json, snake: string): unknown {
  const camel = snake.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());
  return camel in call ? call[camel] : call[snake];
}

/** An engine holding `world`: each CAS write answers the next snapshot (revision + 1). */
function engine(world: { snap: CookieSnapshot }, handlers: Record<string, (a: Json) => unknown> = {}) {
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

const cookies = () => mod!.cookies;
const snap = (): CookieSnapshot | null => get(cookies().snapshot as Readable<CookieSnapshot | null>);
const count = (cmd: string) => calls(cmd as Json).length;

/** Asserts the store holds `want`: same revision, same cookies in any order. */
function expectJar(want: CookieSnapshot) {
  const s = snap();
  expect(s?.revision).toBe(want.revision);
  expect(s?.cookies).toHaveLength(want.cookies.length);
  expect(s?.cookies).toEqual(expect.arrayContaining(want.cookies.map((c) => expect.objectContaining(c))));
}
const last = (cmd: string): Json => calls(cmd as Json).at(-1);

let stops: (() => void)[] = [];
let world: { snap: CookieSnapshot };

beforeEach(() => {
  expect(mod?.cookies, 'stores/cookies.ts exports cookies').toBeTruthy();
  notify.clear();
  world = { snap: jar() };
  engine(world);
});

afterEach(() => {
  for (const stop of stops.splice(0)) stop();
  notify.clear();
});

/** Subscribes to the snapshot, then loads it. */
async function loaded() {
  stops.push(cookies().snapshot.subscribe(() => {}));
  await cookies().load();
  await settle();
}

describe('cookies store', () => {
  it('ac16_b_load_takes_the_snapshot_from_cookie_list', async () => {
    await loaded();
    expect(count('cookie_list')).toBeGreaterThan(0);
    expectJar(jar());
  });

  it('ac16_b_set_sends_cookie_set_once_with_the_row_and_current_revision', async () => {
    await loaded();
    const row = cookie('a.test', 'theme', 'light', { path: '/app' });
    await cookies().set(row);
    expect(count('cookie_set')).toBe(1);
    expect(last('cookie_set').row).toMatchObject({ domain: 'a.test', path: '/app', name: 'theme', value: 'light' });
    expect(arg(last('cookie_set'), 'expected_revision')).toBe(4);
    expect(snap()?.revision).toBe(5);
    expect(snap()?.cookies.find((c) => c.name === 'theme')?.value).toBe('light');
  });

  it('ac16_b_remove_sends_cookie_delete_with_domain_path_name_and_revision', async () => {
    await loaded();
    await cookies().remove('a.test', '/', 'lang');
    expect(count('cookie_delete')).toBe(1);
    expect(last('cookie_delete')).toMatchObject({ domain: 'a.test', path: '/', name: 'lang' });
    expect(arg(last('cookie_delete'), 'expected_revision')).toBe(4);
    expect(snap()?.cookies.some((c) => c.name === 'lang')).toBe(false);
  });

  it('ac16_b_clear_domain_sends_cookie_clear_with_the_domain', async () => {
    await loaded();
    await cookies().clear('b.test');
    expect(count('cookie_clear')).toBe(1);
    expect(last('cookie_clear').domain).toBe('b.test');
    expect(arg(last('cookie_clear'), 'expected_revision')).toBe(4);
    expect(snap()?.cookies.some((c) => c.domain === 'b.test')).toBe(false);
  });

  it('ac16_b_clear_all_sends_cookie_clear_with_null_domain', async () => {
    await loaded();
    await cookies().clear(null);
    expect(count('cookie_clear')).toBe(1);
    expect(last('cookie_clear').domain ?? null).toBeNull();
    expect(arg(last('cookie_clear'), 'expected_revision')).toBe(4);
    expect(snap()?.cookies).toEqual([]);
  });

  it('ac16_b_each_write_sends_the_revision_of_the_latest_snapshot', async () => {
    await loaded();
    await cookies().set(cookie('a.test', 'theme', 'light', { path: '/app' }));
    await cookies().remove('a.test', '/', 'lang');
    expect(arg(last('cookie_delete'), 'expected_revision')).toBe(5);
  });

  it('ac16_c_cookies_changed_reloads_cookie_list', async () => {
    await loaded();
    const lists = count('cookie_list');
    const fresh = jar({ revision: 7, cookies: [cookie('c.test', 'k', 'v')] });
    world.snap = fresh;
    await emitEvent('cookies://changed', { revision: 7 });
    await settle(50);
    expect(count('cookie_list')).toBeGreaterThan(lists);
    expectJar(fresh);
  });

  const writes: Array<[string, () => Promise<void>]> = [
    ['cookie_set', () => cookies().set(cookie('a.test', 'theme', 'mine', { path: '/app' }))],
    ['cookie_delete', () => cookies().remove('a.test', '/', 'lang')],
    ['cookie_clear', () => cookies().clear('b.test')],
  ];

  for (const [cmd, write] of writes) {
    it(`ac16_c_${cmd}_stale_revision_toasts_and_reloads_without_retrying`, async () => {
      const fresh = jar({ revision: 9, cookies: [cookie('a.test', 'theme', 'fresh', { path: '/app' })] });
      engine(world, {
        [cmd]: () => {
          world.snap = fresh;
          throw { code: 'cookies.stale_revision', message: 'stale', detail: {} };
        },
      });
      await loaded();
      const lists = count('cookie_list');
      await write().catch(() => {});
      await settle(50);
      expect(count('cookie_list')).toBeGreaterThan(lists);
      expectJar(fresh);
      expect(count(cmd)).toBe(1);
      expect(get(notify.errors).some((e) => e.error.code === 'cookies.stale_revision')).toBe(true);
    });
  }

  it('import_file_sends_cookies_import_and_shows_the_jar_it_left', async () => {
    const added = cookie('d.test', 'k', 'v');
    engine(world, {
      cookies_import: () => {
        world.snap = { revision: world.snap.revision + 1, cookies: [...world.snap.cookies, added] } as CookieSnapshot;
        return 1;
      },
    });
    await loaded();
    expect(await cookies().importFile('/tmp/in.json')).toBe(1);
    expect(last('cookies_import')).toEqual({ path: '/tmp/in.json' });
    expect(snap()?.revision).toBe(5);
    expect(snap()?.cookies.some((c) => c.domain === 'd.test')).toBe(true);
  });

  it('import_file_invalid_file_toasts_and_keeps_the_jar', async () => {
    engine(world, {
      cookies_import: () => {
        throw { code: 'cookies.invalid_file', message: 'bad', detail: { reason: 'bad' } };
      },
    });
    await loaded();
    expect(await cookies().importFile('/tmp/bad.json')).toBeNull();
    expect(get(notify.errors).map((e) => e.error.code)).toEqual(['cookies.invalid_file']);
    expectJar(jar());
  });

  it('export_file_sends_cookies_export_with_the_path', async () => {
    engine(world, { cookies_export: () => null });
    await loaded();
    expect(await cookies().exportFile('/tmp/out.json')).toBe(true);
    expect(calls('cookies_export' as Json)).toEqual([{ path: '/tmp/out.json' }]);
    engine(world, {
      cookies_export: () => {
        throw { code: 'workspace.io', message: 'denied', detail: {} };
      },
    });
    expect(await cookies().exportFile('/root/out.json')).toBe(false);
    expect(get(notify.errors).map((e) => e.error.code)).toEqual(['workspace.io']);
  });
});
