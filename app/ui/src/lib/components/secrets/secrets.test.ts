// Secret store and unlock dialog (AC-05.b, AC-05.c, AC-05.e, AC-05.f): `stores/secrets.ts` hands
// set/reveal/unlock to the engine without keeping a value; `SecretUnlockDialog` (and `unlockSecrets`)
// asks for the passphrase, unlocks through `secret_unlock` and reports whether the store got unlocked.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { SecretScope } from '../../bindings';
import { setLang, tCode } from '../../i18n';
import type { CommandName } from '../../ipc';
import type * as StoreModule from '../../stores/secrets';
import type * as DialogModule from './SecretUnlockDialog.svelte';
import { get, type Readable } from 'svelte/store';

type Json = any;
type Handlers = Partial<Record<CommandName, (args: Json) => unknown>>;

// Loaded by glob: a missing module fails each test's assertions instead of the whole file's import.
const first = <T>(mods: Record<string, T>): T | undefined => Object.values(mods)[0];
const store = first(import.meta.glob<typeof StoreModule>('../../stores/secrets.ts', { eager: true }));
const Dialog = first(import.meta.glob<typeof DialogModule>('./SecretUnlockDialog.svelte', { eager: true }));

const SECRET = 's3cr3t-Ωvalue';
const PASS = 'pa55-phrase';
const ENV_SCOPE: SecretScope = { type: 'environment', id: '01HXSECUI0000000000000000E1' };

const ftl = import.meta.glob('../../../../../../locales/*/*.ftl', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;

/** Message ids of `locales/<language>/<file>` (all files when `file` is null); `null` when the file is missing. */
function ids(language: string, file: string | null): string[] | null {
  const sources = Object.entries(ftl).filter(
    ([path]) => path.split('/').at(-2) === language && (file === null || path.split('/').at(-1) === file),
  );
  if (file !== null && sources.length === 0) return null;
  return sources.flatMap(([, text]) => [...text.matchAll(/^([A-Za-z][\w-]*)\s*=/gm)].map((m) => m[1]));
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

const settle = (ms = 30) => new Promise((r) => setTimeout(r, ms));
const one = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const count = (cmd: string) => calls(cmd as CommandName).length;
const last = (cmd: string): Json => calls(cmd as CommandName).at(-1);

async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id, root);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

async function typeInto(el: HTMLElement, value: string) {
  el.focus();
  await fireEvent.input(el, { target: { value } });
  await fireEvent.change(el, { target: { value } });
}

function secrets() {
  expect(store?.secrets, 'stores/secrets.ts exports secrets').toBeTruthy();
  return store!.secrets;
}

function mountDialog(onclose: (unlocked: boolean) => void) {
  expect(Dialog?.default, 'SecretUnlockDialog.svelte').toBeTruthy();
  render(Dialog!.default, { props: { onclose } });
}

/** `secret_unlock` succeeds unless `bad`, then it fails with `secret.bad_passphrase`. */
function engine(over: Handlers = {}, bad = false) {
  mockCommands({
    secret_set: () => null,
    secret_reveal: () => SECRET,
    secret_unlock: () => {
      if (bad) throw { code: 'secret.bad_passphrase', message: 'bad passphrase', detail: {} };
      return null;
    },
    ...over,
  });
}

beforeEach(() => {
  setLang('en');
  engine();
});

afterEach(() => {
  cleanup();
  setLang('en');
  vi.restoreAllMocks();
});

describe('AC-05.b/c secrets store', () => {
  it('ac05_b_set_calls_secret_set_once_and_keeps_no_value', async () => {
    await secrets().set(ENV_SCOPE, 'token', SECRET);
    expect(count('secret_set')).toBe(1);
    expect(last('secret_set')).toMatchObject({ scope: ENV_SCOPE, key: 'token', value: SECRET });
    expect(storeDump()).not.toContain(SECRET);
  });

  it('ac05_b_set_globals_scope', async () => {
    await secrets().set({ type: 'globals' }, 'host', SECRET);
    expect(last('secret_set')).toMatchObject({ scope: { type: 'globals' }, key: 'host', value: SECRET });
  });

  it('ac05_c_reveal_calls_secret_reveal_once_and_returns_the_value', async () => {
    expect(await secrets().reveal(ENV_SCOPE, 'token')).toBe(SECRET);
    expect(count('secret_reveal')).toBe(1);
    expect(last('secret_reveal')).toMatchObject({ scope: ENV_SCOPE, key: 'token' });
    expect(storeDump()).not.toContain(SECRET);
  });

  it('ac05_c_reveal_of_an_unset_secret_is_null', async () => {
    engine({ secret_reveal: () => null });
    expect(await secrets().reveal(ENV_SCOPE, 'token')).toBeNull();
  });

  it('ac05_e_unlock_calls_secret_unlock_with_the_passphrase', async () => {
    await secrets().unlock(PASS);
    expect(count('secret_unlock')).toBe(1);
    expect(last('secret_unlock')).toMatchObject({ passphrase: PASS });
  });
});

describe('AC-05.e SecretUnlockDialog', () => {
  it('ac05_e_dialog_has_a_password_passphrase_field', async () => {
    mountDialog(() => {});
    const dlg = await find('secret-unlock-dialog');
    const pass = (await find('secret-passphrase', dlg)) as HTMLInputElement;
    expect(pass.tagName).toBe('INPUT');
    expect(pass.type).toBe('password');
    expect(one('secret-unlock-submit', dlg)).not.toBeNull();
    expect(one('secret-unlock-cancel', dlg)).not.toBeNull();
  });

  it('ac05_e_submit_unlocks_once_and_closes_unlocked', async () => {
    const onclose = vi.fn();
    mountDialog(onclose);
    const dlg = await find('secret-unlock-dialog');
    await typeInto(await find('secret-passphrase', dlg), PASS);
    await fireEvent.click(await find('secret-unlock-submit', dlg));
    await waitFor(() => expect(onclose).toHaveBeenCalledWith(true));
    expect(count('secret_unlock')).toBe(1);
    expect(last('secret_unlock')).toMatchObject({ passphrase: PASS });
    expect(onclose).toHaveBeenCalledTimes(1);
  });

  it('ac05_e_cancel_closes_without_unlocking', async () => {
    const onclose = vi.fn();
    mountDialog(onclose);
    await fireEvent.click(await find('secret-unlock-cancel'));
    await waitFor(() => expect(onclose).toHaveBeenCalledWith(false));
    await settle();
    expect(count('secret_unlock')).toBe(0);
    expect(onclose).not.toHaveBeenCalledWith(true);
  });

  it('ac05_e_bad_passphrase_shows_the_translated_message_and_stays_open', async () => {
    engine({}, true);
    const onclose = vi.fn();
    mountDialog(onclose);
    const dlg = await find('secret-unlock-dialog');
    await typeInto(await find('secret-passphrase', dlg), 'wrong');
    await fireEvent.click(await find('secret-unlock-submit', dlg));
    await waitFor(() => expect(count('secret_unlock')).toBe(1));
    const message = tCode('secret.bad_passphrase');
    expect(message).not.toBe('secret.bad_passphrase');
    await waitFor(() => expect(dlg.textContent).toContain(message));
    await settle();
    expect(one('secret-unlock-dialog')).not.toBeNull();
    expect(onclose).not.toHaveBeenCalled();
  });

  it('ac05_e_bad_passphrase_message_follows_vi', async () => {
    setLang('vi');
    engine({}, true);
    mountDialog(() => {});
    const dlg = await find('secret-unlock-dialog');
    await typeInto(await find('secret-passphrase', dlg), 'wrong');
    await fireEvent.click(await find('secret-unlock-submit', dlg));
    const message = tCode('secret.bad_passphrase');
    expect(message).not.toBe('secret.bad_passphrase');
    await waitFor(() => expect(dlg.textContent).toContain(message));
  });
});

describe('AC-05.e unlockSecrets', () => {
  function unlockSecrets(): Promise<boolean> {
    expect(Dialog?.unlockSecrets, 'SecretUnlockDialog.svelte exports unlockSecrets').toBeTypeOf('function');
    return Dialog!.unlockSecrets();
  }

  it('ac05_e_unlock_secrets_resolves_true_after_submit', async () => {
    const unlocking = unlockSecrets();
    const dlg = await find('secret-unlock-dialog');
    await typeInto(await find('secret-passphrase', dlg), PASS);
    await fireEvent.click(await find('secret-unlock-submit', dlg));
    await expect(unlocking).resolves.toBe(true);
    expect(count('secret_unlock')).toBe(1);
    await waitFor(() => expect(one('secret-unlock-dialog')).toBeNull());
  });

  it('ac05_e_unlock_secrets_resolves_false_after_cancel', async () => {
    const unlocking = unlockSecrets();
    await fireEvent.click(await find('secret-unlock-cancel'));
    await expect(unlocking).resolves.toBe(false);
    expect(count('secret_unlock')).toBe(0);
    await waitFor(() => expect(one('secret-unlock-dialog')).toBeNull());
  });
});

describe('AC-05.f strings', () => {
  it('ac05_f_secrets_ftl_has_the_same_keys_in_en_and_vi', () => {
    const en = ids('en', 'secrets.ftl');
    const vi = ids('vi', 'secrets.ftl');
    expect(en, 'locales/en/secrets.ftl').not.toBeNull();
    expect(vi, 'locales/vi/secrets.ftl').not.toBeNull();
    expect(en!.length).toBeGreaterThan(0);
    expect([...vi!].sort()).toEqual([...en!].sort());
  });

  it.each(['env.ftl', 'config.ftl'])('ac05_f_every_%s_key_exists_in_vi', (file) => {
    const vi = new Set(ids('vi', null));
    expect((ids('en', file) ?? []).filter((id) => !vi.has(id))).toEqual([]);
  });
});
