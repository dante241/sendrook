// Secret variables in the GUI (AC-05.a–f): the Type pop-up of the environments view (env + Globals)
// and the KvTable secret column of the container config dialog, the masked value cell set through
// `secret_set` and shown through `secret_reveal` (Change…/Reveal… on the card of the picked row), the
// flag kept by key on later edits, and the unlock dialog that resends once after `secret.locked`.
// Visual consistency (AC-05.g) is [manual]; hover (AC-05.h) is in leaks.test.ts.

import { fireEvent, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { executeCommand } from '../../../src/lib/commands';
import {
  ID,
  arg,
  byTestId,
  callCount,
  calls,
  errorInfo,
  lastCall,
  one,
  openRequest,
  sendActive,
  typeInto,
  variable,
  type Json,
} from '../harness';
import { find, gone, settle, trCode } from '../m2/helpers';
import { dialog, primaryButton, setValue } from '../m3/helpers';
import {
  ENV,
  allIds,
  bootM3b,
  closeDialog,
  configure,
  expectEnKeysInVi,
  expectLocaleParity,
  kvRow,
  messagesIn,
  secretVar,
  secretWorld,
  sections,
  settingsWithNetwork,
  storeDump,
  visibleText,
  webStorage,
} from './helpers';

const SECRET = 's3cr3t-Ωvalue';

/** World whose Dev env has `token` as a secret row (no value) and `base`. */
function lockedDev(patch: Json = {}): Json {
  return secretWorld({
    environments: [
      {
        id: ENV.dev,
        name: 'dev',
        variables: [secretVar('token'), variable('base', 'https://dev')],
      },
      {
        id: ENV.prod,
        name: 'Prod',
        variables: [variable('base', 'https://prod')],
      },
    ],
    ...patch,
  });
}

/** Opens the environments view; its scopes sit in the window sidebar, its variables in the content area. */
async function manage(): Promise<HTMLElement> {
  await executeCommand('toggle-environments');
  await dialog('environments-view');
  const dlg = await find('window');
  await waitFor(() => expect(byTestId('env-list-item', dlg).length).toBeGreaterThanOrEqual(2));
  return dlg;
}

/** The type of variable row `row` (text, secret, prompt), as its Type pop-up shows it. */
const kindOf = (row: HTMLElement) => row.querySelector<HTMLSelectElement>('[data-testid="env-type"]')?.value;

/** Picks `kind` in the Type pop-up of variable row `row`. */
async function setKind(row: HTMLElement, kind: 'text' | 'secret' | 'prompt') {
  const select = row.querySelector<HTMLSelectElement>('[data-testid="env-type"]')!;
  select.value = kind;
  await fireEvent.change(select);
}

/** Picks variable row `row`, then clicks `testid` on the card of the picked variable. */
async function onCard(dlg: HTMLElement, row: HTMLElement, testid: string) {
  await fireEvent.click(row);
  await fireEvent.click(await find(testid, dlg));
}

async function openEnv(dlg: HTMLElement, name: string): Promise<void> {
  const entry = byTestId('env-list-item', dlg).find((i) => (i.textContent ?? '').includes(name));
  if (!entry) throw new Error(`no env-list-item ${name}`);
  await fireEvent.click(entry);
}

async function devRow(key: string, envSnapshot: Json = lockedDev(), extra: Json = {}): Promise<{ dlg: HTMLElement; row: HTMLElement }> {
  await bootM3b({
    envSnapshot,
    extra,
    world: { settings: settingsWithNetwork() },
  });
  const dlg = await manage();
  await openEnv(dlg, 'dev');
  return { dlg, row: await kvRow(dlg, key) };
}

function secretCell(row: HTMLElement): HTMLElement {
  const cell = one('kv-secret-value', row);
  if (!cell) throw new Error('no kv-secret-value');
  return cell;
}

function plainTextInputs(root: ParentNode): HTMLInputElement[] {
  return Array.from(root.querySelectorAll<HTMLInputElement>('input, textarea')).filter((i) => {
    const type = (i.getAttribute('type') ?? 'text').toLowerCase();
    return i.tagName === 'TEXTAREA' || type === 'text' || type === 'search' || type === '';
  });
}

describe('AC-05.a secret column', () => {
  it('ac05_a_env_secret_column_saves_empty_value', async () => {
    const { dlg, row } = await devRow('token', secretWorld());
    expect(byTestId('env-type', dlg).length).toBe(byTestId('kv-row', dlg).filter((r) => r.dataset.key).length);
    await setKind(row, 'secret');
    await waitFor(() => expect(callCount('env_save')).toBe(1));
    const call = lastCall('env_save');
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(call.environment.id).toBe(ENV.dev);
    expect(call.environment.variables).toEqual([
      expect.objectContaining({ key: 'token', secret: true, value: '' }),
      expect.objectContaining({ key: 'base', value: 'https://dev' }),
    ]);
    expect(call.environment.variables[1].secret ?? false).toBe(false);
  });

  it('ac05_a_globals_secret_column', async () => {
    await bootM3b({ envSnapshot: secretWorld() });
    const dlg = await manage();
    await fireEvent.click(await find('env-globals', dlg));
    const host = await kvRow(dlg, 'host');
    await setKind(host, 'secret');
    await waitFor(() => expect(callCount('globals_set')).toBe(1));
    expect(arg(lastCall('globals_set'), 'expected_revision')).toBe(3);
    expect(lastCall('globals_set').variables).toEqual([expect.objectContaining({ key: 'host', secret: true, value: '' })]);
    expect(callCount('env_save')).toBe(0);
  });

  it('ac05_a_item_config_secret_column', async () => {
    await bootM3b({
      envSnapshot: secretWorld(),
      configs: {
        [ID.users]: {
          variables: [variable('team', 'core')],
          headers: [],
          auth: { type: 'none' },
        },
      },
    });
    const dlg = await configure(ID.users);
    await fireEvent.click(sections(dlg)[0]);
    const team = await kvRow(dlg, 'team');
    await fireEvent.click(await find('kv-secret', team));
    await settle();
    await fireEvent.click(primaryButton(dlg));
    await waitFor(() => expect(callCount('item_config_set')).toBe(1));
    const call = lastCall('item_config_set');
    expect(arg(call, 'id')).toBe(ID.users);
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(call.variables).toEqual([expect.objectContaining({ key: 'team', secret: true, value: '' })]);
  });
});

describe('AC-05.b masked value and secret_set', () => {
  it('ac05_b_secret_value_masked_no_text_input', async () => {
    const { row } = await devRow('token');
    const cell = secretCell(row);
    expect(cell.textContent).toContain('•••');
    expect(plainTextInputs(cell)).toEqual([]);
    expect(Array.from(row.querySelectorAll<HTMLInputElement>('input[data-field="value"]')).filter((i) => i.type !== 'password')).toEqual(
      [],
    );
  });

  it('ac05_b_secret_set_once_password_input', async () => {
    const { dlg, row } = await devRow('token');
    await onCard(dlg, row, 'kv-secret-set');
    const input = (await find('kv-secret-input', dlg)) as HTMLInputElement;
    expect(input.type).toBe('password');
    await typeInto(input, SECRET);
    await fireEvent.click(await find('kv-secret-save', dlg));
    await waitFor(() => expect(callCount('secret_set')).toBe(1));
    await settle(50);
    expect(callCount('secret_set')).toBe(1);
    const call = lastCall('secret_set');
    expect(call.scope).toEqual({ type: 'environment', id: ENV.dev });
    expect(call.key).toBe('token');
    expect(call.value).toBe(SECRET);
    for (const cmd of ['env_save', 'globals_set', 'item_config_set'])
      expect(JSON.stringify(calls(cmd as never)), cmd).not.toContain(SECRET);
  });

  it('ac05_b_value_not_kept_after_close', async () => {
    const { dlg, row } = await devRow('token');
    await onCard(dlg, row, 'kv-secret-set');
    await typeInto((await find('kv-secret-input', dlg)) as HTMLInputElement, SECRET);
    await fireEvent.click(await find('kv-secret-save', dlg));
    await waitFor(() => expect(callCount('secret_set')).toBe(1));
    await waitFor(() => expect(one('kv-secret-input', dlg)).toBeNull());
    expect(document.body.innerHTML).not.toContain(SECRET);
    await closeDialog('environments-view');
    await settle(50);
    expect(storeDump()).not.toContain(SECRET);
    expect(webStorage()).not.toContain(SECRET);
    expect(document.body.innerHTML).not.toContain(SECRET);
  });
});

describe('AC-05.c reveal', () => {
  it('ac05_c_reveal_once_until_close', async () => {
    const { dlg, row } = await devRow('token', lockedDev(), {
      secret_reveal: () => SECRET,
    });
    await onCard(dlg, row, 'kv-secret-reveal');
    await waitFor(() => expect(callCount('secret_reveal')).toBe(1));
    expect(lastCall('secret_reveal').scope).toEqual({
      type: 'environment',
      id: ENV.dev,
    });
    expect(lastCall('secret_reveal').key).toBe('token');
    await waitFor(() => expect(visibleText(row)).toContain(SECRET));
    await settle(50);
    expect(callCount('secret_reveal')).toBe(1);

    await closeDialog('environments-view');
    expect(document.body.innerHTML).not.toContain(SECRET);
    const again = await manage();
    await openEnv(again, 'dev');
    const fresh = await kvRow(again, 'token');
    expect(visibleText(fresh)).not.toContain(SECRET);
    expect(secretCell(fresh).textContent).toContain('•••');
    expect(callCount('secret_reveal')).toBe(1);
  });

  it('ac05_c_reveal_null_shows_translated_not_set', async () => {
    const { dlg, row } = await devRow('token', lockedDev(), {
      secret_reveal: () => null,
    });
    const before = new Set(messagesIn('en', visibleText(row)));
    await onCard(dlg, row, 'kv-secret-reveal');
    await waitFor(() => expect(callCount('secret_reveal')).toBe(1));
    const added = await waitFor(() => {
      const now = messagesIn('en', visibleText(row)).filter((id) => !before.has(id));
      if (now.length === 0) throw new Error('no translated "not set" label');
      return now;
    });
    const vi = allIds('vi');
    expect(
      added.filter((id) => !vi.has(id)),
      'the "not set" label has a vi translation',
    ).toEqual([]);
  });

  it('ac05_c_reveal_null_label_follows_vi', async () => {
    await bootM3b({
      envSnapshot: lockedDev(),
      extra: { secret_reveal: () => null },
      world: { settings: settingsWithNetwork({}, { language: 'vi' }) },
    });
    const dlg = await manage();
    await openEnv(dlg, 'dev');
    const row = await kvRow(dlg, 'token');
    const before = new Set(messagesIn('vi', visibleText(row)));
    await onCard(dlg, row, 'kv-secret-reveal');
    await waitFor(() => {
      const now = messagesIn('vi', visibleText(row)).filter((id) => !before.has(id));
      if (now.length === 0) throw new Error('no vi "not set" label');
    });
  });
});

describe('AC-05.d edits keep the flag', () => {
  it('ac05_d_no_bulk_text_and_edits_keep_secret_flag_with_empty_value', async () => {
    const { dlg, row } = await devRow('token');
    const view = await find('environments-view');
    const table = row.closest('[data-testid="kv-table"]') as HTMLElement;
    // The view edits rows only: no bulk text that could drop the flag of a key.
    expect(within(table).queryByTestId('bulk-toggle')).toBeNull();
    expect(view.querySelector('textarea')).toBeNull();
    expect(kindOf(row)).toBe('secret');
    await settle(100);
    expect(callCount('env_save')).toBe(0);
    const base = byTestId('kv-row', dlg)
      .find((r) => r.dataset.key === 'base')!
      .querySelector('input[data-field="value"]') as HTMLInputElement;
    await setValue(base, 'https://dev2');
    await waitFor(() => expect(callCount('env_save')).toBe(1));
    const vars = lastCall('env_save').environment.variables as Json[];
    expect(vars.find((v) => v.key === 'token')).toMatchObject({
      secret: true,
      value: '',
    });
    expect(vars.find((v) => v.key === 'base')?.secret ?? false).toBe(false);
  });
});

describe('AC-05.e unlock on send', () => {
  /** `request_send` fails with `secret.locked` until `secret_unlock` succeeded. */
  function lockedSend(unlock: (a: Json) => unknown = () => null) {
    let unlocked = false;
    return {
      request_send: () => {
        if (!unlocked) throw errorInfo('secret.locked');
        return null;
      },
      secret_unlock: (a: Json) => {
        const out = unlock(a);
        unlocked = true;
        return out;
      },
    };
  }

  async function lockedDialog(extra: Json = lockedSend()): Promise<{ tab: string; dlg: HTMLElement }> {
    await bootM3b({ envSnapshot: lockedDev(), extra });
    await openRequest(ID.list, true);
    const tab = await sendActive();
    const dlg = await dialog('secret-unlock-dialog');
    return { tab, dlg };
  }

  it('ac05_e_locked_unlock_resends_once', async () => {
    const { tab, dlg } = await lockedDialog();
    const pass = (await find('secret-passphrase', dlg)) as HTMLInputElement;
    expect(pass.type).toBe('password');
    await typeInto(pass, 'pw');
    await fireEvent.click(await find('secret-unlock-submit', dlg));
    await waitFor(() => expect(callCount('secret_unlock')).toBe(1));
    expect(lastCall('secret_unlock').passphrase).toBe('pw');
    await waitFor(() => expect(callCount('request_send')).toBe(2));
    await gone('secret-unlock-dialog');
    await settle(100);
    expect(callCount('request_send')).toBe(2);
    expect(arg(lastCall('request_send'), 'tab_id')).toBe(tab);
    expect(arg(lastCall('request_send'), 'id')).toBe(ID.list);
  });

  it('ac05_e_cancel_does_not_resend', async () => {
    const { dlg } = await lockedDialog();
    await fireEvent.click(await find('secret-unlock-cancel', dlg));
    await gone('secret-unlock-dialog');
    await settle(100);
    expect(callCount('secret_unlock')).toBe(0);
    expect(callCount('request_send')).toBe(1);
  });

  it('ac05_e_bad_passphrase_message_in_dialog', async () => {
    let tries = 0;
    const extra = {
      request_send: () => {
        throw errorInfo('secret.locked');
      },
      secret_unlock: () => {
        tries += 1;
        throw errorInfo('secret.bad_passphrase');
      },
    };
    const { dlg } = await lockedDialog(extra);
    await typeInto((await find('secret-passphrase', dlg)) as HTMLInputElement, 'wrong');
    await fireEvent.click(await find('secret-unlock-submit', dlg));
    await waitFor(() => expect(tries).toBe(1));
    const message = trCode('en', 'secret.bad_passphrase');
    expect(message).not.toBe('secret.bad_passphrase');
    await waitFor(() => expect(dlg.textContent).toContain(message));
    expect(one('secret-unlock-dialog')).not.toBeNull();
    await settle(50);
    expect(callCount('request_send')).toBe(1);
  });
});

describe('AC-05.f strings', () => {
  it('ac05_f_secrets_strings_en_vi', () => {
    expectLocaleParity('secrets.ftl');
    expectEnKeysInVi('env.ftl');
    expectEnKeysInVi('config.ftl');
  });

  it('ac05_f_user_variable_name_verbatim', async () => {
    const name = 'Đăng nhập';
    const envs = [
      { id: ENV.dev, name: 'dev', variables: [secretVar(name)] },
      { id: ENV.prod, name: 'Prod', variables: [] },
    ];
    const { row } = await devRow(name, lockedDev({ environments: envs }));
    expect(row.dataset.key).toBe(name);
    expect(visibleText(row)).toContain(name);
  });
});
