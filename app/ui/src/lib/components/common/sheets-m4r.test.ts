// The small dialogs as sheets: prompt variables, secret unlock, save example and item config render
// `Sheet` (a `.sheet` with `role="dialog"`, fields in `FormRow`s, the default `.btn.def` last in
// `.sheet-foot`); Esc closes them, Tab stays inside, closing gives focus back to the opener, and
// Enter in a field submits through the foot's default button.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { ItemConfig_Serialize, PromptField_Deserialize } from '../../bindings';
import { setLang } from '../../i18n';
import { notify } from '../../stores/notify';
import ItemConfigDialog from '../config/ItemConfigDialog.svelte';
import SaveExampleDialog from '../examples/SaveExampleDialog.svelte';
import PromptVariablesDialog, { promptVariables } from '../prompt/PromptVariablesDialog.svelte';
import { unlockSecrets } from '../secrets/SecretUnlockDialog.svelte';

const ITEM = '01HXSHEETC0000000000000C1';
const REQ = '01HXSHEETR0000000000000R1';
const SNAPSHOT = '01HXSHEETS0000000000000S1';

const FIELDS: PromptField_Deserialize[] = [
  { key: 'otp', default: '', description: 'One-time code from your authenticator' },
  { key: 'traceId', default: 'abc' },
];

const CONFIG: ItemConfig_Serialize = { id: ITEM, variables: [], headers: [], auth: { type: 'inherit' }, revision: 3 };

const one = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);

async function find(id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

/** Opens one of the four sheets from a focused button outside it; `answered` resolves with how it closed. */
type Opened = { testid: string; answered: Promise<unknown> };
type Opener = () => Promise<Opened>;

function openPrompt(): Promise<Opened> {
  render(PromptVariablesDialog);
  return Promise.resolve({ testid: 'prompt-dialog', answered: promptVariables(FIELDS, 'Post JSON') });
}

function openUnlock(): Promise<Opened> {
  return Promise.resolve({ testid: 'secret-unlock-dialog', answered: unlockSecrets() });
}

/** Renders `component` the way its host does: gone once it calls `onclose`. */
function hosted(component: Parameters<typeof render>[0], props: Record<string, unknown>): Promise<unknown> {
  return new Promise((resolve) => {
    const view = render(component, {
      ...props,
      onclose: () => {
        view.unmount();
        resolve('closed');
      },
    });
  });
}

function openExample(): Promise<Opened> {
  const answered = hosted(SaveExampleDialog, { requestId: REQ, snapshotId: SNAPSHOT, status: 200, reason: 'OK' });
  return Promise.resolve({ testid: 'example-save-dialog', answered });
}

async function openConfig(): Promise<Opened> {
  const answered = hosted(ItemConfigDialog, { id: ITEM });
  await waitFor(() => expect(calls('item_config_get')).toHaveLength(1));
  return { testid: 'item-config-dialog', answered };
}

const SHEETS: [string, Opener][] = [
  ['prompt variables', openPrompt],
  ['secret unlock', openUnlock],
  ['save example', openExample],
  ['item config', openConfig],
];

/** A focused button outside any sheet, as the control a sheet was opened from. */
function opener(): HTMLButtonElement {
  const button = document.createElement('button');
  button.textContent = 'open';
  document.body.append(button);
  button.focus();
  return button;
}

beforeEach(() => {
  setLang('en');
  mockCommands({
    item_config_get: () => CONFIG,
    item_config_set: () => ({ ...CONFIG, revision: 4 }),
    secret_unlock: () => null,
    example_save: () => ({ id: '01HXSHEETE0000000000000E1', stripped_headers: [] }),
  });
});

afterEach(async () => {
  // A sheet left open is dismissed, so the next test's unlock is a fresh ask.
  if (document.querySelector('.sheet')) await fireEvent.keyDown(document.body, { key: 'Escape' });
  cleanup();
  notify.clear();
  document.body.innerHTML = '';
});

describe('small dialogs are sheets', () => {
  it.each(SHEETS)('%s renders a Sheet with its default button last in the foot', async (_name, open) => {
    opener();
    const { testid } = await open();
    const box = await find(testid);
    expect(box.classList.contains('sheet')).toBe(true);
    expect(box.getAttribute('role')).toBe('dialog');
    expect(box.getAttribute('aria-modal')).toBe('true');
    expect(box.closest('.dim-win')).not.toBeNull();
    expect(box.querySelector('.sheet-head h2')?.textContent?.trim()).not.toBe('');
    const buttons = Array.from(box.querySelectorAll<HTMLButtonElement>('.sheet-foot button'));
    expect(buttons.length).toBe(2);
    expect(buttons.every((b) => b.classList.contains('btn'))).toBe(true);
    expect(buttons.at(-1)!.classList.contains('def')).toBe(true);
    expect(buttons[0].classList.contains('def')).toBe(false);
  });

  it.each(SHEETS)('%s: Esc closes it, Tab stays inside, focus returns to the opener', async (_name, open) => {
    const button = opener();
    const { testid, answered } = await open();
    const box = await find(testid);
    await waitFor(() => expect(box.contains(document.activeElement)).toBe(true));
    const foot = Array.from(box.querySelectorAll<HTMLButtonElement>('.sheet-foot button:not(:disabled)'));
    const last = foot.at(-1)!;
    last.focus();
    await fireEvent.keyDown(last, { key: 'Tab' });
    expect(box.contains(document.activeElement)).toBe(true);
    expect(document.activeElement).not.toBe(last);
    await fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    // The prompt and the unlock answer "nothing" on Esc; the others just close.
    expect(await answered).not.toBe(true);
    await waitFor(() => expect(one(testid)).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(button));
  });

  it('the prompt sheet shows one FormRow per variable, named by its key, its description as the hint', async () => {
    await openPrompt();
    const box = await find('prompt-dialog');
    const rows = Array.from(box.querySelectorAll<HTMLElement>('.box .frow'));
    expect(rows).toHaveLength(2);
    expect(rows[0].querySelector('.l small')?.textContent).toBe('One-time code from your authenticator');
    expect(rows[1].querySelector('.l small')).toBeNull();
    const inputs = rows.map((r) => r.querySelector<HTMLInputElement>('input.input[data-testid="prompt-input"]')!);
    expect(inputs.map((i) => i.dataset.key)).toEqual(['otp', 'traceId']);
    expect(inputs.map((i) => document.getElementById(i.getAttribute('aria-labelledby')!)?.textContent)).toEqual(['otp', 'traceId']);
    expect(inputs[1].value).toBe('abc');
    expect(inputs.every((i) => i.classList.contains('mono'))).toBe(true);
  });

  it('Enter in a prompt field sends the typed values through the Send button of the foot', async () => {
    const { answered } = await openPrompt();
    const box = await find('prompt-dialog');
    const otp = box.querySelector<HTMLInputElement>('[data-key="otp"]')!;
    await fireEvent.input(otp, { target: { value: '482 913' } });
    const send = one('prompt-submit', box) as HTMLButtonElement;
    expect(send.type).toBe('submit');
    expect(send.form).toBe(otp.form);
    await fireEvent.submit(otp.form!);
    expect(await answered).toEqual({ answers: { otp: '482 913', traceId: 'abc' }, remember: false });
  });

  it('clicking Unlock unlocks once with the passphrase typed in its FormRow', async () => {
    const { answered } = await openUnlock();
    const box = await find('secret-unlock-dialog');
    const field = one('secret-passphrase', box) as HTMLInputElement;
    expect(field.type).toBe('password');
    expect(field.closest('.frow')).not.toBeNull();
    expect(document.getElementById(field.getAttribute('aria-labelledby')!)?.textContent).toBe('Passphrase');
    await fireEvent.input(field, { target: { value: 'pa55' } });
    await fireEvent.click(one('secret-unlock-submit', box)!);
    expect(await answered).toBe(true);
    expect(calls('secret_unlock')).toEqual([{ passphrase: 'pa55' }]);
  });

  it('a wrong passphrase keeps the unlock sheet open with the error and the field marked', async () => {
    mockCommands({
      secret_unlock: () => {
        throw { code: 'secret.bad_passphrase', message: 'bad passphrase', detail: {} };
      },
    });
    await openUnlock();
    const box = await find('secret-unlock-dialog');
    await fireEvent.click(one('secret-unlock-submit', box)!);
    await waitFor(() => expect(box.querySelector('[role="alert"]')).not.toBeNull());
    expect(one('secret-passphrase', box)!.getAttribute('aria-invalid')).toBe('true');
    expect(one('secret-unlock-dialog')).toBe(box);
  });

  it('the save example sheet names the example in a FormRow and keeps sensitive headers with a Check', async () => {
    const { answered } = await openExample();
    const box = await find('example-save-dialog');
    const name = one('example-name', box) as HTMLInputElement;
    expect(name.closest('.box .frow')).not.toBeNull();
    expect(name.value).toBe('200 OK');
    const keep = one('example-keep-sensitive', box) as HTMLInputElement;
    expect(keep.type).toBe('checkbox');
    expect(keep.closest('label.check')).not.toBeNull();
    await fireEvent.click(keep);
    await fireEvent.click(one('example-save-confirm', box)!);
    await answered;
    expect(calls('example_save')).toHaveLength(1);
    expect(calls('example_save')[0]).toMatchObject({ name: '200 OK', keepSensitive: true });
  });

  it('the item config sheet saves once from its default button', async () => {
    const { answered } = await openConfig();
    const box = await find('item-config-dialog');
    const save = await waitFor(() => {
      const b = one('item-config-save', box) as HTMLButtonElement;
      expect(b.disabled).toBe(false);
      return b;
    });
    expect(save.classList.contains('def')).toBe(true);
    await fireEvent.click(save);
    await answered;
    expect(calls('item_config_set')).toHaveLength(1);
    expect(calls('item_config_set')[0]).toMatchObject({ id: ITEM, expectedRevision: 3 });
  });
});
