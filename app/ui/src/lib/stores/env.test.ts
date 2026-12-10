// Environment store (AC-04.b, AC-04.d, AC-04.e): the snapshot from `env_list`, selection through
// `env_select`, compare-and-swap writes sending the current revision, `workspace://changed` from another
// window updating the active environment without IPC, and a reload on `vars.stale_revision`.

import { get, type Readable } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../test/ipc-mock';
import type { Environment, EnvironmentSnapshot, Variable } from '../bindings';
import type * as EnvModule from './env';

type Json = any;

// Loaded by glob: a missing store fails each test's assertions instead of the whole file's import.
const mod = Object.values(import.meta.glob<typeof EnvModule>('./env.ts', { eager: true }))[0];

const ENV = {
  dev: '01HXENVSTORE000000000000E1',
  prod: '01HXENVSTORE000000000000E2',
} as const;

const UNDO = 7;

const settle = (ms = 20) => new Promise((r) => setTimeout(r, ms));

function variable(key: string, value: string, prompt = false): Variable {
  return { key, value, enabled: true, prompt };
}

function snapshot(patch: Partial<EnvironmentSnapshot> = {}): EnvironmentSnapshot {
  return {
    environments: [
      { id: ENV.prod, name: 'Prod', variables: [variable('base', 'https://prod')] },
      { id: ENV.dev, name: 'dev', variables: [variable('token', '', true), variable('base', 'https://dev')] },
    ],
    globals: [variable('host', 'api.x')],
    active: null,
    revision: 3,
    ...patch,
  } as EnvironmentSnapshot;
}

/** `name` argument of a command call, whether sent camelCase or snake_case. */
function arg(call: Json, snake: string): unknown {
  const camel = snake.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());
  return camel in call ? call[camel] : call[snake];
}

/**
 * An engine holding `world`: every CAS command answers the next snapshot (revision + 1). `ipc` counts
 * every command the store sends, mocked or not.
 */
function engine(world: { snap: EnvironmentSnapshot }, handlers: Record<string, (a: Json) => unknown> = {}) {
  const counter = { ipc: 0 };
  const bump = (patch: Partial<EnvironmentSnapshot>) => {
    world.snap = { ...world.snap, ...patch, revision: world.snap.revision + 1 } as EnvironmentSnapshot;
    return world.snap;
  };
  const base: Record<string, (a: Json) => unknown> = {
    env_list: () => world.snap,
    env_select: (a) => bump({ active: arg(a, 'id') as string | null }),
    env_create: (a) =>
      bump({ environments: [...world.snap.environments, { id: 'new', name: String(a.name), variables: [] }] as Json }),
    env_save: (a) =>
      bump({
        environments: world.snap.environments.map((e) => (e.id === a.environment.id ? a.environment : e)) as Json,
      }),
    env_delete: (a) => ({
      snapshot: bump({ environments: world.snap.environments.filter((e) => e.id !== arg(a, 'id')) as Json }),
      undo: UNDO,
      warnings: [],
    }),
    env_restore: () => bump({ environments: snapshot().environments }),
    globals_set: (a) => bump({ globals: a.variables }),
    ...handlers,
  };
  const routed = new Proxy(
    {},
    {
      get: (_, cmd: string) => (a: Json) => {
        counter.ipc++;
        const h = base[cmd];
        if (!h) throw { code: 'engine.internal', message: `unmocked command ${cmd}`, detail: { message: cmd } };
        return h(a);
      },
    },
  );
  mockCommands(routed as Json);
  return counter;
}

const env = () => mod!.env;
const snap = (): EnvironmentSnapshot | null => get(env().snapshot as Readable<EnvironmentSnapshot | null>);

let stops: (() => void)[] = [];
let world: { snap: EnvironmentSnapshot };

beforeEach(() => {
  expect(mod?.env, 'stores/env.ts exports env').toBeTruthy();
  world = { snap: snapshot() };
});

afterEach(() => {
  for (const stop of stops.splice(0)) stop();
});

/** Subscribes to the snapshot, then loads it. */
async function loaded() {
  stops.push(env().snapshot.subscribe(() => {}));
  await env().load();
  await settle();
}

describe('env store', () => {
  it('load() takes the snapshot from env_list', async () => {
    engine(world);
    await loaded();
    expect(calls('env_list')).toHaveLength(1);
    expect(snap()).toEqual(snapshot());
  });

  it('AC-04.b select(dev) sends exactly one env_select with the id of dev and shows the answer', async () => {
    engine(world);
    await loaded();
    await env().select(ENV.dev);
    await settle();
    expect(calls('env_select')).toHaveLength(1);
    expect(arg(calls('env_select')[0], 'id')).toBe(ENV.dev);
    expect(snap()?.active).toBe(ENV.dev);
  });

  it('AC-04.b select(null) clears the active environment', async () => {
    world.snap = snapshot({ active: ENV.dev });
    engine(world);
    await loaded();
    await env().select(null);
    expect(calls('env_select')).toHaveLength(1);
    expect(arg(calls('env_select')[0], 'id')).toBeNull();
    expect(snap()?.active ?? null).toBeNull();
  });

  it('AC-04.b workspace://changed with another active_env updates the snapshot without any IPC', async () => {
    const counter = engine(world);
    await loaded();
    const before = counter.ipc;
    await emitEvent('workspace://changed', {
      tree: null,
      changed: [],
      removed: [],
      conflicts: [],
      active_env: ENV.prod,
      vars_revision: 3,
    });
    await settle(50);
    expect(snap()?.active).toBe(ENV.prod);
    expect(counter.ipc).toBe(before);
  });

  it('AC-04.d create(name) calls env_create with the name and the current expected_revision', async () => {
    engine(world);
    await loaded();
    await env().create('Staging');
    expect(calls('env_create')).toHaveLength(1);
    const call = calls('env_create')[0] as Json;
    expect(call.name).toBe('Staging');
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(snap()?.environments.map((e) => e.name)).toContain('Staging');
  });

  it('AC-04.d save(e) calls env_save with the environment (prompt flags kept) and expected_revision', async () => {
    engine(world);
    await loaded();
    const dev: Environment = {
      id: ENV.dev,
      name: 'Development',
      variables: [variable('token', '', true), variable('base', 'https://dev2')],
    };
    await env().save(dev);
    expect(calls('env_save')).toHaveLength(1);
    const call = calls('env_save')[0] as Json;
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(call.environment).toEqual(dev);
    expect(call.environment.variables[0].prompt).toBe(true);
    expect(snap()?.environments.find((e) => e.id === ENV.dev)?.name).toBe('Development');
  });

  it('AC-04.d remove(id) calls env_delete with the id and expected_revision', async () => {
    engine(world);
    await loaded();
    await env().remove(ENV.prod);
    expect(calls('env_delete')).toHaveLength(1);
    const call = calls('env_delete')[0] as Json;
    expect(arg(call, 'id')).toBe(ENV.prod);
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(snap()?.environments.map((e) => e.id)).toEqual([ENV.dev]);
  });

  it('remove(id) answers the env_delete receipt and shows its snapshot; restore(undo) calls env_restore', async () => {
    engine(world);
    await loaded();
    const receipt = await env().remove(ENV.prod);
    expect(receipt?.undo).toBe(UNDO);
    expect(snap()?.environments.map((e) => e.id)).toEqual([ENV.dev]);
    await env().restore(UNDO);
    expect(calls('env_restore')).toHaveLength(1);
    expect(arg(calls('env_restore')[0], 'undo')).toBe(UNDO);
    expect(snap()?.environments.map((e) => e.id)).toEqual([ENV.prod, ENV.dev]);
  });

  it('AC-04.d setGlobals(v) calls globals_set with the variables and expected_revision', async () => {
    engine(world);
    await loaded();
    const globals = [variable('host', 'api.y'), variable('secret', '', true)];
    await env().setGlobals(globals);
    expect(calls('globals_set')).toHaveLength(1);
    const call = calls('globals_set')[0] as Json;
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(call.variables).toEqual(globals);
    expect(snap()?.globals).toEqual(globals);
  });

  it('AC-04.d each write sends the revision of the latest snapshot', async () => {
    engine(world);
    await loaded();
    await env().create('Staging');
    await env().setGlobals([variable('host', 'api.z')]);
    expect(arg(calls('globals_set')[0], 'expected_revision')).toBe(4);
  });

  const writes: Array<[string, () => Promise<unknown>]> = [
    ['env_create', () => env().create('Staging')],
    ['env_save', () => env().save({ id: ENV.dev, name: 'dev', variables: [variable('base', 'https://mine')] })],
    ['env_delete', () => env().remove(ENV.prod)],
    ['globals_set', () => env().setGlobals([variable('host', 'mine')])],
  ];

  for (const [cmd, write] of writes) {
    it(`AC-04.e ${cmd} failing with vars.stale_revision reloads env_list and shows the fresh data without retrying`, async () => {
      const fresh = snapshot({
        revision: 9,
        globals: [variable('host', 'api.fresh')],
        environments: [{ id: ENV.dev, name: 'dev', variables: [variable('base', 'https://fresh')] }] as Json,
      });
      engine(world, {
        [cmd]: () => {
          world.snap = fresh;
          throw { code: 'vars.stale_revision', message: 'stale', detail: {} };
        },
      });
      await loaded();
      const lists = calls('env_list').length;
      await write().catch(() => {});
      await settle(50);
      expect(calls('env_list').length).toBeGreaterThan(lists);
      expect(snap()).toEqual(fresh);
      expect(calls(cmd as Json)).toHaveLength(1);
      for (const other of ['env_create', 'env_save', 'env_delete', 'globals_set'].filter((c) => c !== cmd)) {
        expect(calls(other as Json), other).toHaveLength(0);
      }
    });
  }

  it('duplicate(id) calls env_duplicate once, reloads the list and answers the copy', async () => {
    const copy = { id: 'copy', name: 'dev copy', variables: [variable('base', 'https://dev')] };
    engine(world, {
      env_duplicate: () => {
        world.snap = { ...world.snap, environments: [...world.snap.environments, copy] as Json, revision: 4 };
        return copy;
      },
    });
    await loaded();
    const lists = calls('env_list').length;
    expect(await env().duplicate(ENV.dev)).toEqual(copy);
    expect(calls('env_duplicate')).toHaveLength(1);
    expect(arg(calls('env_duplicate')[0], 'id')).toBe(ENV.dev);
    expect(calls('env_list').length).toBe(lists + 1);
    expect(snap()?.environments.map((e) => e.name)).toContain('dev copy');
  });

  it('setLocal(envId, name, value) calls env_set_local and shows the answered local values', async () => {
    engine(world, {
      env_set_local: (a) => ({ ...world.snap, local: a.value === null ? {} : { [a.envId]: { [a.name]: a.value } } }),
    });
    await loaded();
    await env().setLocal(ENV.dev, 'base', 'http://localhost');
    const call = calls('env_set_local')[0] as Json;
    expect([arg(call, 'env_id'), call.name, call.value]).toEqual([ENV.dev, 'base', 'http://localhost']);
    expect(snap()?.local).toEqual({ [ENV.dev]: { base: 'http://localhost' } });
    await env().setLocal(ENV.dev, 'base', null);
    expect((calls('env_set_local')[1] as Json).value).toBeNull();
    expect(snap()?.local).toEqual({});
  });

  it('usage, sources and yaml answer their command; a failure answers null', async () => {
    const sources = { dotenv: { API_KEY: 'abc' }, os: { HOME: '/Users/me' } };
    engine(world, {
      env_usage: (a) => (arg(a, 'id') === ENV.dev ? 9 : 0),
      env_sources: () => sources,
      env_yaml: (a) => {
        if (arg(a, 'id') !== ENV.dev) throw { code: 'env.not_found', message: 'nope', detail: {} };
        return 'id: x\nname: dev\n';
      },
    });
    await loaded();
    expect(await env().usage(ENV.dev)).toBe(9);
    expect(await env().sources()).toEqual(sources);
    expect(await env().yaml(ENV.dev)).toBe('id: x\nname: dev\n');
    expect(await env().yaml('missing')).toBeNull();
  });
});
