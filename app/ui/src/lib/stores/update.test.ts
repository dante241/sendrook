// The update store over the IPC double: the pending update read once at start, `update://available`,
// Check Now whatever the switch says, Install with progress, Skip / Later and their phases.
//
// | Clause  | Tests |
// | AC-06.a | the available event makes the phase `available` |
// | AC-06.c | skipVersion writes updates.skipped_version once (other settings kept), phase back to idle |
// | AC-06.d | remindLater: phase idle, no settings_set, no update_install |
// | AC-06.e | installUpdate calls update_install once with a progress channel; phase downloading meanwhile |
// | AC-06.f | a failed install leaves downloading |
// | AC-06.i | start reads update_pending once; an update there → available, null → idle; stop ends listening |
// | AC-07.c | checkNow calls update_check once with updates.check = false; phase checking meanwhile |
// | AC-07.d | checkNow null → up-to-date |
// | AC-07.e | checkNow UpdateInfo (even the skipped version) → available |
// | AC-07.f | checkNow error → error |
//
// Names follow the contract: startUpdateListener / checkNow / installUpdate / skipVersion / remindLater,
// `phase` ∈ idle|checking|available|up-to-date|downloading|error, IPC update_pending / update_check /
// update_install, event `update://available`, setting `updates`.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { userSettings } from '../../test/app-backend';
import { calls, emitEvent, mockCommands } from '../../test/ipc-mock';

type Json = any;

const AVAILABLE = 'update://available';
const NEW = '9.9.9';
const CURRENT = '0.1.0';
const info = (patch: Json = {}): Json => ({ version: NEW, current_version: CURRENT, notes: 'Faster sends.', date: null, ...patch });

const sources = import.meta.glob(['./update.ts', './settings.ts']);

/** Lets pending promises and listener registrations finish. */
const flush = () => new Promise((r) => setTimeout(r, 0));

/** The value of `phase`, whether the store exports it as a Svelte store or a plain value/getter. */
function phaseOf(store: Json): string {
  const p = store.phase;
  if (p && typeof p.subscribe === 'function') {
    let v: unknown;
    p.subscribe((x: unknown) => (v = x))();
    return v as string;
  }
  return typeof p === 'function' ? p() : p;
}

let stop: (() => void) | null = null;

/**
 * Fresh store + settings modules over `handlers`, settings loaded with `updates`; starts the listener
 * unless `listen` is false.
 */
async function boot(handlers: Json = {}, opts: { updates?: Json; listen?: boolean } = {}): Promise<Json> {
  vi.resetModules();
  const load = sources['./update.ts'];
  expect(load, 'lib/stores/update.ts').toBeDefined();
  const settingsValue = { ...userSettings('en'), updates: opts.updates ?? { check: true, skipped_version: null } };
  mockCommands({
    settings_get: () => ({ settings: settingsValue, revision: 0 }),
    settings_set: (a: Json) => ({ settings: a.settings, revision: 1 }),
    update_pending: () => null,
    update_check: () => null,
    update_install: () => new Promise(() => {}),
    app_info: () => ({ version: CURRENT }),
    ...handlers,
  });
  const { settings } = (await sources['./settings.ts']()) as Json;
  await settings.load(null);
  const store = (await load!()) as Json;
  if (opts.listen !== false) {
    stop = store.startUpdateListener();
    await flush();
  }
  return store;
}

/** The progress channel the UI handed to `update_install` (any argument with an `onmessage`). */
function channelOf(args: Json): Json {
  const ch = Object.values(args ?? {}).find((v: Json) => v && typeof v === 'object' && 'onmessage' in v);
  if (!ch) throw new Error(`update_install got no channel: ${JSON.stringify(args)}`);
  return ch;
}

afterEach(() => {
  stop?.();
  stop = null;
});

describe('startUpdateListener', () => {
  it('reads update_pending once and returns a stop function', async () => {
    const store = await boot({}, { listen: false });
    const s = store.startUpdateListener();
    expect(typeof s).toBe('function');
    stop = s;
    await flush();
    expect(calls('update_pending')).toHaveLength(1);
    expect(phaseOf(store)).toBe('idle');
  });

  it('a pending update (sent before the webview listened) makes the phase available without an event', async () => {
    const store = await boot({ update_pending: () => info() });
    await vi.waitFor(() => expect(phaseOf(store)).toBe('available'));
  });

  it('the available event makes the phase available', async () => {
    const store = await boot();
    expect(phaseOf(store)).toBe('idle');
    await emitEvent(AVAILABLE, info(), 'main');
    await flush();
    expect(phaseOf(store)).toBe('available');
  });

  it('after stop the event is not heard', async () => {
    const store = await boot();
    stop!();
    stop = null;
    await flush();
    await emitEvent(AVAILABLE, info(), 'main');
    await flush();
    expect(phaseOf(store)).toBe('idle');
  });
});

describe('checkNow', () => {
  it('calls update_check once even with automatic checks off, checking while it runs', async () => {
    let release: (v: Json) => void = () => {};
    const store = await boot({ update_check: () => new Promise((r) => (release = r)) }, { updates: { check: false, skipped_version: null } });
    const run = store.checkNow();
    await flush();
    expect(calls('update_check')).toHaveLength(1);
    expect(phaseOf(store)).toBe('checking');
    release(null);
    await run;
    expect(calls('update_check')).toHaveLength(1);
  });

  it('null → up-to-date', async () => {
    const store = await boot({ update_check: () => null });
    await store.checkNow();
    expect(phaseOf(store)).toBe('up-to-date');
  });

  it('an update, even the skipped version → available', async () => {
    const store = await boot({ update_check: () => info() }, { updates: { check: true, skipped_version: NEW } });
    await store.checkNow();
    expect(phaseOf(store)).toBe('available');
  });

  it('an error → error', async () => {
    const store = await boot({
      update_check: () => {
        throw { code: 'update.check_failed', message: 'x', detail: { reason: 'connection refused' } };
      },
    });
    await store.checkNow();
    expect(phaseOf(store)).toBe('error');
  });
});

describe('installUpdate', () => {
  it('calls update_install once with a progress channel; downloading while it runs', async () => {
    const store = await boot({ update_pending: () => info() });
    await vi.waitFor(() => expect(phaseOf(store)).toBe('available'));
    void store.installUpdate();
    await flush();
    expect(calls('update_install')).toHaveLength(1);
    const ch = channelOf(calls('update_install')[0]);
    expect(phaseOf(store)).toBe('downloading');
    ch.onmessage({ downloaded: 150_000, total: 300_000 });
    await flush();
    expect(phaseOf(store)).toBe('downloading');
  });

  it('a failed install leaves downloading', async () => {
    const store = await boot({
      update_pending: () => info(),
      update_install: () => {
        throw { code: 'update.signature_invalid', message: 'x', detail: {} };
      },
    });
    await vi.waitFor(() => expect(phaseOf(store)).toBe('available'));
    await store.installUpdate();
    expect(calls('update_install')).toHaveLength(1);
    expect(phaseOf(store)).not.toBe('downloading');
  });
});

describe('skipVersion / remindLater', () => {
  it('skipVersion writes updates.skipped_version once, keeps the rest, and closes', async () => {
    const store = await boot({ update_pending: () => info() }, { updates: { check: true, skipped_version: null } });
    await vi.waitFor(() => expect(phaseOf(store)).toBe('available'));
    await store.skipVersion();
    await vi.waitFor(() => expect(calls('settings_set')).toHaveLength(1));
    const written = (calls('settings_set')[0] as Json).settings;
    expect(written.updates.skipped_version).toBe(NEW);
    expect(written.updates.check).toBe(true);
    expect(written.language).toBe('en');
    expect(phaseOf(store)).toBe('idle');
    expect(calls('update_install')).toHaveLength(0);
  });

  it('remindLater closes without writing settings or installing', async () => {
    const store = await boot({ update_pending: () => info() });
    await vi.waitFor(() => expect(phaseOf(store)).toBe('available'));
    store.remindLater();
    await flush();
    expect(phaseOf(store)).toBe('idle');
    expect(calls('settings_set')).toHaveLength(0);
    expect(calls('update_install')).toHaveLength(0);
  });
});
