// The Update sheet driven by the update store over the IPC double: texts, the auto-check box, Skip /
// Later / Install with progress and errors, empty notes, Vietnamese, the up-to-date and error notices of
// Check Now, and the update.ftl keys.
//
// | Clause  | Tests |
// | AC-06.a | event → update-sheet with update-title / update-body / update-notes and the 3 buttons |
// | AC-06.b | update-auto-check checked = updates.check; unticking → settings_set updates.check = false |
// | AC-06.c | update-skip → 1 settings_set with updates.skipped_version = 9.9.9, sheet gone |
// | AC-06.d | update-later → sheet gone, 0 settings_set, 0 update_install |
// | AC-06.e | update-install → 1 update_install, update-progress role=progressbar, aria-valuenow floor(…), none when total null, 3 buttons disabled |
// | AC-06.f | update.signature_invalid → update-error with key update-signature_invalid, sheet open, install enabled again |
// | AC-06.g | notes '' / null → no update-notes |
// | AC-06.h | lang=vi → title / buttons / body from locales/vi/update.ftl; en + vi update.ftl keys |
// | AC-06.i | a pending update at start shows the sheet with no event |
// | AC-07.c | checkNow with updates.check = false calls update_check once |
// | AC-07.d | null → update-up-to-date "Sendrook 0.1.0 is the latest version." ($version = app_info().version), no sheet |
// | AC-07.e | an UpdateInfo (even the skipped one) → update-sheet |
// | AC-07.f | update.check_failed → update-error with key update-check_failed |
//
// The sheet is mounted bare (App mounts it in `main` only; that part is the m13 acceptance suite).

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import type { Component } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { userSettings } from '../../../test/app-backend';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import { setLang, t } from '../../i18n';
import { settings } from '../../stores/settings';

type Json = any;

const AVAILABLE = 'update://available';
const NEW = '9.9.9';
const CURRENT = '0.1.0';
const NOTES = 'Faster sends.\n- Fixed a crash on close';
const BUTTONS = ['update-skip', 'update-later', 'update-install'];
const info = (patch: Json = {}): Json => ({ version: NEW, current_version: CURRENT, notes: NOTES, date: null, ...patch });

const sheets = import.meta.glob<{ default: Component }>('./UpdateSheet.svelte');
const stores = import.meta.glob<Json>('../../stores/update.ts');

const locales = import.meta.glob('../../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

function ftl(language: string, file: string): string {
  return Object.entries(locales).find(([path]) => path.endsWith(`/locales/${language}/${file}`))?.[1] ?? '';
}

/** `key → value` of the single-line messages of an .ftl source. */
function messages(source: string): Record<string, string> {
  return Object.fromEntries([...source.matchAll(/^([A-Za-z][\w-]*)\s*=\s*(.*)$/gm)].map((m) => [m[1], m[2].trim()]));
}

const UPDATE_KEYS = [
  'update-title',
  'update-body',
  'update-notes',
  'update-auto-check',
  'update-skip',
  'update-later',
  'update-install',
  'update-checking',
  'update-downloading',
  'update-up-to-date',
  'update-ok',
];

function one(id: string, root: ParentNode = document): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => one(id, root) ?? Promise.reject(new Error(`${id} not rendered`)));
}

async function gone(id: string): Promise<void> {
  await waitFor(() => expect(one(id)).toBeNull());
}

const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const flush = (ms = 0) => new Promise((r) => setTimeout(r, ms));

function inputOf(el: HTMLElement): HTMLInputElement {
  const c = el.matches('input') ? el : el.querySelector<HTMLElement>('input');
  if (!c) throw new Error(`${el.dataset.testid} has no input`);
  return c as HTMLInputElement;
}

function isDisabled(el: HTMLElement): boolean {
  const c = el.matches('button, input') ? el : (el.querySelector<HTMLElement>('button, input') ?? el);
  return (c as HTMLButtonElement).disabled === true || c.getAttribute('aria-disabled') === 'true' || el.getAttribute('aria-disabled') === 'true';
}

type Install = { channel: Json; resolve: (v: null) => void; reject: (e: Json) => void };
let install: Install | null = null;
let store: Json = null;
let stop: (() => void) | null = null;

/** The progress channel among the `update_install` arguments. */
function channelOf(args: Json): Json {
  return Object.values(args ?? {}).find((v: Json) => v && typeof v === 'object' && 'onmessage' in v);
}

async function installCall(): Promise<Install> {
  return waitFor(() => install ?? Promise.reject(new Error('update_install not called')));
}

async function progress(downloaded: number, total: number | null): Promise<void> {
  const call = await installCall();
  if (!call.channel || typeof call.channel.onmessage !== 'function') throw new Error('update_install got no channel');
  call.channel.onmessage({ downloaded, total });
  await flush();
}

/**
 * Backend double + settings (`language`, `updates`), the sheet mounted, the update listener started.
 * `check` is what update_check answers (an `{ error }` wrapper throws it).
 */
async function mount(opts: { lang?: 'en' | 'vi'; updates?: Json; pending?: Json; check?: Json } = {}): Promise<void> {
  const loadSheet = sheets['./UpdateSheet.svelte'];
  const loadStore = stores['../../stores/update.ts'];
  if (!loadSheet) throw new Error('components/update/UpdateSheet.svelte does not exist');
  if (!loadStore) throw new Error('stores/update.ts does not exist');
  install = null;
  const value = { ...userSettings(opts.lang ?? 'en'), updates: opts.updates ?? { check: true, skipped_version: null } };
  mockCommands({
    settings_get: () => ({ settings: value, revision: 0 }),
    settings_set: (a: Json) => ({ settings: a.settings, revision: 1 }),
    update_pending: () => opts.pending ?? null,
    update_check: () => {
      const c = opts.check ?? null;
      if (c && typeof c === 'object' && 'error' in c) throw c.error;
      return c;
    },
    update_install: (a: Json) =>
      new Promise((resolve, reject) => {
        install = { channel: channelOf(a), resolve, reject };
      }),
    app_info: () => ({
      version: CURRENT,
      system_locale: 'en-US',
      settings_path: '/data/settings.json',
      data_dir: '/data',
      data_dir_warnings: [],
      history_error: null,
      startup_ms: 1,
      settings_error: null,
      platform: 'macos',
      appearance: null,
    }),
  });
  await settings.load(null);
  store = await loadStore();
  render((await loadSheet()).default);
  stop = store.startUpdateListener();
  await flush();
}

async function openSheet(opts: Parameters<typeof mount>[0] = {}, value: Json = info()): Promise<HTMLElement> {
  await mount(opts);
  await emitEvent(AVAILABLE, value, 'main');
  return find('update-sheet');
}

afterEach(async () => {
  stop?.();
  stop = null;
  store?.remindLater?.();
  cleanup();
  settings.reset();
  setLang('en');
  await flush();
});

describe('AC-06.a sheet content', () => {
  it('the available event opens the sheet with title, version line, notes and three buttons', async () => {
    const sheet = await openSheet();
    expect(text(await find('update-title', sheet))).toBe('A new version of Sendrook is available');
    expect(text(await find('update-body', sheet))).toBe(`Sendrook ${NEW} is available. You have ${CURRENT}.`);
    const notes = text(await find('update-notes', sheet));
    expect(notes).toContain('Faster sends.');
    expect(notes).toContain('Fixed a crash on close');
    expect(text(one('update-skip', sheet))).toBe('Skip This Version');
    expect(text(one('update-later', sheet))).toBe('Remind Me Later');
    expect(text(one('update-install', sheet))).toBe('Install and Relaunch');
  });

  it('notes are shown as text, not markup', async () => {
    const sheet = await openSheet({}, info({ notes: '<img src=x onerror="1"><b>bold</b>' }));
    const notes = await find('update-notes', sheet);
    expect(notes.querySelector('img, b')).toBeNull();
    expect(notes.textContent).toContain('<b>bold</b>');
  });
});

describe('AC-06.b auto-check box', () => {
  it('reflects updates.check on', async () => {
    const sheet = await openSheet({ updates: { check: true, skipped_version: null } });
    expect(inputOf(await find('update-auto-check', sheet)).checked).toBe(true);
    expect(text(sheet)).toContain('Check for updates automatically');
  });

  it('reflects updates.check off', async () => {
    const sheet = await openSheet({ updates: { check: false, skipped_version: null } });
    expect(inputOf(await find('update-auto-check', sheet)).checked).toBe(false);
  });

  it('unticking writes updates.check = false', async () => {
    const sheet = await openSheet({ updates: { check: true, skipped_version: null } });
    await fireEvent.click(inputOf(await find('update-auto-check', sheet)));
    await waitFor(() => expect(calls('settings_set')).toHaveLength(1));
    expect((calls('settings_set')[0] as Json).settings.updates.check).toBe(false);
  });
});

describe('AC-06.c / d skip and later', () => {
  it('Skip saves the version once and closes the sheet', async () => {
    const sheet = await openSheet();
    await fireEvent.click(await find('update-skip', sheet));
    await waitFor(() => expect(calls('settings_set')).toHaveLength(1));
    expect((calls('settings_set')[0] as Json).settings.updates.skipped_version).toBe(NEW);
    await gone('update-sheet');
    await flush(30);
    expect(calls('settings_set')).toHaveLength(1);
    expect(calls('update_install')).toHaveLength(0);
  });

  it('Later closes without settings_set or update_install', async () => {
    const sheet = await openSheet();
    await fireEvent.click(await find('update-later', sheet));
    await gone('update-sheet');
    await flush(30);
    expect(calls('settings_set')).toHaveLength(0);
    expect(calls('update_install')).toHaveLength(0);
  });
});

describe('AC-06.e install', () => {
  it('Install calls update_install once, shows progress, locks the buttons', async () => {
    const sheet = await openSheet();
    await fireEvent.click(await find('update-install', sheet));
    await installCall();
    expect(calls('update_install')).toHaveLength(1);
    await progress(150_000, 300_000);
    const bar = await find('update-progress');
    expect(bar.getAttribute('role')).toBe('progressbar');
    await waitFor(() => expect(bar.getAttribute('aria-valuenow')).toBe('50'));
    for (const id of BUTTONS) expect(isDisabled(one(id)!), `${id} enabled while downloading`).toBe(true);
    await fireEvent.click(one('update-install')!);
    await flush();
    expect(calls('update_install')).toHaveLength(1);
  });

  it('the value rounds down', async () => {
    const sheet = await openSheet();
    await fireEvent.click(await find('update-install', sheet));
    await progress(299_999, 300_000);
    await waitFor(() => expect(one('update-progress')!.getAttribute('aria-valuenow')).toBe('99'));
  });

  it('an unknown total has no aria-valuenow', async () => {
    const sheet = await openSheet();
    await fireEvent.click(await find('update-install', sheet));
    await progress(1_000, null);
    const bar = await find('update-progress');
    expect(bar.getAttribute('role')).toBe('progressbar');
    expect(bar.hasAttribute('aria-valuenow')).toBe(false);
  });
});

describe('AC-06.f install error', () => {
  it('signature_invalid is shown by its key, the sheet stays, Install comes back', async () => {
    const sheet = await openSheet();
    await fireEvent.click(await find('update-install', sheet));
    const call = await installCall();
    install = null;
    call.reject({ code: 'update.signature_invalid', message: 'bad signature', detail: {} });
    const shown = await find('update-error');
    const want = t('update-signature_invalid');
    expect(want).toBe("The update's signature is not valid; it was not installed.");
    expect(text(shown)).toContain(want);
    expect(one('update-sheet')).not.toBeNull();
    await waitFor(() => expect(isDisabled(one('update-install')!)).toBe(false));
  });
});

describe('AC-06.g empty notes', () => {
  it("'' → no notes box", async () => {
    await openSheet({}, info({ notes: '' }));
    expect(one('update-notes')).toBeNull();
  });

  it('null → no notes box', async () => {
    await openSheet({}, info({ notes: null }));
    expect(one('update-notes')).toBeNull();
  });
});

describe('AC-06.h Vietnamese', () => {
  it('lang=vi takes the title, buttons and version line from vi update.ftl', async () => {
    const sheet = await openSheet({ lang: 'vi' });
    const en: Record<string, string> = {
      'update-title': 'A new version of Sendrook is available',
      'update-skip': 'Skip This Version',
      'update-later': 'Remind Me Later',
      'update-install': 'Install and Relaunch',
    };
    for (const [id, english] of Object.entries(en)) {
      const shown = text(await find(id, sheet));
      expect(shown, id).toBe(t(id));
      expect(shown, id).not.toBe(english);
      expect(shown, id).not.toBe(id);
    }
    const body = text(await find('update-body', sheet));
    expect(body).toBe(t('update-body', { version: NEW, current: CURRENT }));
    expect(body).not.toBe(`Sendrook ${NEW} is available. You have ${CURRENT}.`);
  });

  it('update.ftl has every contract key in en and vi, with the contract English', () => {
    const en = messages(ftl('en', 'update.ftl'));
    const vi = messages(ftl('vi', 'update.ftl'));
    for (const key of UPDATE_KEYS) {
      expect(en[key], `en ${key}`).toBeTruthy();
      expect(vi[key], `vi ${key}`).toBeTruthy();
    }
    expect(Object.keys(vi).sort()).toEqual(Object.keys(en).sort());
    expect(en['update-title']).toBe('A new version of Sendrook is available');
    expect(en['update-body']).toBe('Sendrook { $version } is available. You have { $current }.');
    expect(en['update-notes']).toBe('Release notes');
    expect(en['update-auto-check']).toBe('Check for updates automatically');
    expect(en['update-skip']).toBe('Skip This Version');
    expect(en['update-later']).toBe('Remind Me Later');
    expect(en['update-install']).toBe('Install and Relaunch');
    expect(en['update-up-to-date']).toBe('Sendrook { $version } is the latest version.');
  });
});

describe('AC-06.i pending update', () => {
  it('an update pending at start shows the sheet without an event', async () => {
    await mount({ pending: info() });
    expect(calls('update_pending')).toHaveLength(1);
    const sheet = await find('update-sheet');
    expect(text(await find('update-body', sheet))).toBe(`Sendrook ${NEW} is available. You have ${CURRENT}.`);
  });

  it('nothing pending → no sheet', async () => {
    await mount({ pending: null });
    await flush(30);
    expect(one('update-sheet')).toBeNull();
  });
});

describe('AC-07 Check Now', () => {
  it('c: checks once even with automatic checks off', async () => {
    await mount({ updates: { check: false, skipped_version: null }, check: null });
    await store.checkNow();
    await flush(30);
    expect(calls('update_check')).toHaveLength(1);
  });

  it('d: null shows the latest-version notice with app_info().version, no sheet', async () => {
    await mount({ check: null });
    await store.checkNow();
    const note = await find('update-up-to-date');
    expect(text(note)).toContain(`Sendrook ${CURRENT} is the latest version.`);
    expect(one('update-sheet')).toBeNull();
  });

  it('e: an update opens the sheet, even the skipped version', async () => {
    await mount({ updates: { check: true, skipped_version: NEW }, check: info() });
    await store.checkNow();
    const sheet = await find('update-sheet');
    expect(text(await find('update-body', sheet))).toBe(`Sendrook ${NEW} is available. You have ${CURRENT}.`);
  });

  it('f: check_failed is shown by its key', async () => {
    await mount({ check: { error: { code: 'update.check_failed', message: 'x', detail: { reason: 'connection refused' } } } });
    await store.checkNow();
    const shown = await find('update-error');
    const want = t('update-check_failed', { reason: 'connection refused' });
    expect(want).toBe("Couldn't check for updates: connection refused");
    expect(text(shown)).toContain(want);
  });
});
