// Sending with prompt variables (AC-15.d, AC-15.e, AC-15.f): `responses.send` meets
// `template.prompt_required` from `request_send`, asks through the prompt dialog and sends again with
// the answers once; cancelling sends nothing; the answers live for that one send only.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang, t, tCode } from '../i18n';
import { commandList } from '../commands';
import { searchPalette } from '../palette-search';
import { calls, emitEvent, listenerTargets, mockCommands } from '../../test/ipc-mock';
import type * as DialogModule from '../components/prompt/PromptVariablesDialog.svelte';
import { responses } from './responses';
import { notify } from './notify';

type Json = any;

const TAB = 'tab-prompt-1';
const REQ = '01HXPROMPTR0000000000000R1';

// Loaded by glob: without the dialog the store tests fail on behaviour, not on the file's import.
const dialog = Object.values(
  import.meta.glob<typeof DialogModule>('../components/prompt/PromptVariablesDialog.svelte', { eager: true }),
)[0];
const SECRET = '123';

const one = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const input = (key: string) =>
  Array.from(document.querySelectorAll<HTMLInputElement>('[data-testid="prompt-input"]')).find(
    (el) => el.dataset.key === key,
  );
const settle = (ms = 30) => new Promise((r) => setTimeout(r, ms));

async function find(id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

/** `name` argument of a command call, whether sent camelCase or snake_case. */
function arg(call: Json, snake: string): unknown {
  const camel = snake.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());
  return camel in call ? call[camel] : call[snake];
}

async function typeInto(el: HTMLElement, value: string) {
  el.focus();
  await fireEvent.input(el, { target: { value } });
  await fireEvent.change(el, { target: { value } });
}

const sends = () => calls('request_send') as Json[];

/** Commands that persist or record state: none of them may ever carry a prompt answer. */
const RECORDING = ['request_edit', 'workspace_local_set', 'settings_set'] as const;

/** Listeners on `response://<TAB>` at the moment of each `request_send`, in call order. */
let listenersAtSend: number[];

/**
 * An engine whose request needs prompt variables `keys` (with `defaults`): `request_send` without an
 * answer for each key fails with `template.prompt_required`, with all of them it starts the send.
 */
function engine(keys: string[], defaults: Record<string, string> = {}) {
  listenersAtSend = [];
  const detail: Record<string, string> = { keys: keys.join('\n') };
  for (const [k, v] of Object.entries(defaults)) detail[`default:${k}`] = v;
  const handlers: Record<string, (a: Json) => unknown> = {
    request_send: (a: Json) => {
      listenersAtSend.push(listenerTargets(`response://${arg(a, 'tab_id')}`).length);
      const answers = (arg(a, 'prompt_answers') ?? {}) as Record<string, string>;
      if (keys.some((k) => !(k in answers))) {
        throw {
          code: 'template.prompt_required',
          message: `Enter a value for: ${keys.join('\n')}`,
          detail,
        };
      }
      return null;
    },
    request_cancel: () => null,
    response_close: () => null,
  };
  for (const cmd of RECORDING) handlers[cmd] = () => null;
  mockCommands(handlers);
}

beforeEach(() => {
  setLang('en');
  notify.clear();
  responses.reset();
  engine(['otp'], { otp: '000' });
  if (dialog) render(dialog.default);
});

afterEach(() => {
  responses.reset();
  cleanup();
  vi.restoreAllMocks();
});

describe('AC-15.d asking and sending again', () => {
  it('ac15_d_prompt_required_opens_the_dialog_prefilled_with_the_default', async () => {
    void responses.send(TAB, REQ);
    await find('prompt-dialog');
    const otp = input('otp');
    expect(otp).toBeTruthy();
    expect(otp!.value).toBe('000');
    expect(sends()).toHaveLength(1);
  });

  it('ac15_d_submit_sends_again_once_with_the_typed_answer', async () => {
    const sending = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await typeInto(input('otp')!, SECRET);
    await fireEvent.click(one('prompt-submit')!);
    await sending;
    await settle();

    expect(sends()).toHaveLength(2);
    const retry = sends()[1];
    expect(arg(retry, 'tab_id')).toBe(TAB);
    expect(arg(retry, 'id')).toBe(REQ);
    expect(arg(retry, 'prompt_answers')).toEqual({ otp: SECRET });
    await waitFor(() => expect(one('prompt-dialog')).toBeNull());
  });

  it('ac15_d_untouched_default_is_sent_as_the_answer', async () => {
    const sending = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await fireEvent.click(one('prompt-submit')!);
    await sending;
    expect(sends()).toHaveLength(2);
    expect(arg(sends()[1], 'prompt_answers')).toEqual({ otp: '000' });
  });

  it('the dialog names the request; the answers are kept until quit only when Remember is ticked', async () => {
    const plain = responses.send(TAB, REQ, 'Login');
    await find('prompt-dialog');
    expect(one('prompt-dialog')!.textContent).toContain('Login');
    const box = one('prompt-remember') as HTMLInputElement;
    expect(box.checked).toBe(false);
    expect(box.closest('label')!.textContent).toContain(t('prompt-remember'));
    await fireEvent.click(one('prompt-submit')!);
    await plain;
    expect(sends()).toHaveLength(2);
    expect(arg(sends()[0], 'remember')).toBe(false);
    expect(arg(sends()[1], 'remember')).toBe(false);
    await waitFor(() => expect(one('prompt-dialog')).toBeNull());

    const kept = responses.send(`${TAB}-b`, REQ, 'Login');
    await find('prompt-dialog');
    // Every ask starts unticked.
    expect((one('prompt-remember') as HTMLInputElement).checked).toBe(false);
    await fireEvent.click(one('prompt-remember')!);
    await typeInto(input('otp')!, SECRET);
    await fireEvent.click(one('prompt-submit')!);
    await kept;
    expect(sends()).toHaveLength(4);
    expect(arg(sends()[3], 'prompt_answers')).toEqual({ otp: SECRET });
    expect(arg(sends()[3], 'remember')).toBe(true);
  });

  it('ac15_d_every_key_of_the_error_is_asked_and_answered', async () => {
    engine(['host', 'otp'], { otp: '000' });
    const sending = responses.send(TAB, REQ);
    await find('prompt-dialog');
    expect(input('host')!.value).toBe('');
    expect(input('otp')!.value).toBe('000');
    await typeInto(input('host')!, 'api.local');
    await fireEvent.click(one('prompt-submit')!);
    await sending;
    expect(sends()).toHaveLength(2);
    expect(arg(sends()[1], 'prompt_answers')).toEqual({
      host: 'api.local',
      otp: '000',
    });
  });

  it('ac15_d_the_retry_listens_before_it_sends_and_shows_the_response', async () => {
    const sending = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await typeInto(input('otp')!, SECRET);
    await fireEvent.click(one('prompt-submit')!);
    await sending;
    expect(listenersAtSend).toHaveLength(2);
    expect(listenersAtSend[1]).toBeGreaterThan(0);

    await emitEvent(`response://${TAB}`, 'Started');
    await waitFor(() => expect(get(responses)[TAB]?.state).toBe('sending'));
  });
});

describe('AC-15.e cancelling the prompt', () => {
  it('ac15_e_cancel_sends_nothing_more_and_the_tab_is_not_sending', async () => {
    const sending = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await typeInto(input('otp')!, SECRET);
    await fireEvent.click(one('prompt-cancel')!);
    await sending;
    await settle();

    expect(sends()).toHaveLength(1);
    expect(responses.isSending(TAB)).toBe(false);
    expect(get(responses)[TAB]?.state).not.toBe('sending');
    await waitFor(() => expect(one('prompt-dialog')).toBeNull());
  });

  it('ac15_e_escape_sends_nothing_more_and_the_tab_is_not_sending', async () => {
    const sending = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await fireEvent.keyDown(input('otp')!, { key: 'Escape' });
    await sending;
    await settle();

    expect(sends()).toHaveLength(1);
    expect(responses.isSending(TAB)).toBe(false);
    expect(get(responses)[TAB]?.state).not.toBe('sending');
    await waitFor(() => expect(one('prompt-dialog')).toBeNull());
  });

  it('ac15_e_cancelling_a_second_send_leaves_the_running_send_alone', async () => {
    const first = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await fireEvent.click(one('prompt-submit')!);
    await first;
    await emitEvent(`response://${TAB}`, 'Started');
    await waitFor(() => expect(responses.isSending(TAB)).toBe(true));
    await waitFor(() => expect(one('prompt-dialog')).toBeNull());

    // Send again while the first send runs, then cancel the prompt this asks for.
    const second = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await fireEvent.click(one('prompt-cancel')!);
    await second;
    await settle();

    expect(sends()).toHaveLength(3);
    expect(responses.isSending(TAB)).toBe(true);
    expect(listenerTargets(`response://${TAB}`).length).toBeGreaterThan(0);
    await emitEvent(`response://${TAB}`, 'Cancelled');
    await waitFor(() => expect(get(responses)[TAB]?.state).toBe('cancelled'));
  });

  it('each accepted send listens afresh, so it is heard even when the old listener is gone', async () => {
    mockCommands({ request_send: () => null });
    await responses.send(TAB, REQ);
    await emitEvent(`response://${TAB}`, 'Cancelled');
    await waitFor(() => expect(get(responses)[TAB]?.state).toBe('cancelled'));

    // A new backend has no listeners: the next send must register its own.
    mockCommands({ request_send: () => null });
    await responses.send(TAB, REQ);
    expect(listenerTargets(`response://${TAB}`)).toHaveLength(1);
    await emitEvent(`response://${TAB}`, 'Cancelled');
    await waitFor(() => expect(get(responses)[TAB]?.state).toBe('cancelled'));
  });
});

describe('a tab closed while its send waits for the engine', () => {
  /** `request_send` stays pending until the returned `accept` (or `refuse`) is called. */
  function slowEngine() {
    let accept!: () => void;
    let refuse!: () => void;
    mockCommands({
      request_send: () =>
        new Promise((resolve, reject) => {
          accept = () => resolve(null);
          refuse = () => reject({ code: 'http.timeout', message: 'refused' });
        }),
      response_close: () => null,
    });
    return { accept: () => accept(), refuse: () => refuse() };
  }

  for (const [how, forget] of [
    ['closed', () => responses.close(TAB)],
    ['dropped', () => responses.drop(TAB)],
    ['reset', () => responses.reset()],
  ] as const) {
    it(`a tab ${how} before the engine accepts does not come back and stops listening`, async () => {
      const engine = slowEngine();
      const sending = responses.send(TAB, REQ);
      await waitFor(() => expect(sends()).toHaveLength(1));
      await forget();
      engine.accept();
      await sending;
      await emitEvent(`response://${TAB}`, 'Started');
      await settle();

      expect(get(responses)[TAB]).toBeUndefined();
      expect(listenerTargets(`response://${TAB}`)).toHaveLength(0);
    });
  }

  it('a tab closed before the engine refuses shows no failure', async () => {
    const engine = slowEngine();
    const error = vi.spyOn(notify, 'error');
    const sending = responses.send(TAB, REQ);
    await waitFor(() => expect(sends()).toHaveLength(1));
    await responses.close(TAB);
    engine.refuse();
    await sending;

    expect(get(responses)[TAB]).toBeUndefined();
    expect(error).not.toHaveBeenCalled();
    expect(listenerTargets(`response://${TAB}`)).toHaveLength(0);
  });
});

describe('AC-15.f answers live for one send', () => {
  it('ac15_f_the_next_send_asks_again', async () => {
    const first = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await typeInto(input('otp')!, SECRET);
    await fireEvent.click(one('prompt-submit')!);
    await first;
    await waitFor(() => expect(one('prompt-dialog')).toBeNull());

    void responses.send(TAB, REQ);
    await find('prompt-dialog');
    expect(sends()).toHaveLength(3);
    expect(arg(sends()[2], 'prompt_answers') ?? {}).toEqual({});
    expect(input('otp')!.value).toBe('000');
  });

  it('ac15_f_answers_are_not_stored_recorded_or_logged', async () => {
    const logged = (['log', 'info', 'debug', 'warn', 'error', 'trace'] as const).map((level) =>
      vi.spyOn(console, level).mockImplementation(() => {}),
    );

    const sending = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await typeInto(input('otp')!, 'otp-answer-7f3a');
    await fireEvent.click(one('prompt-submit')!);
    await sending;
    await settle();
    expect(arg(sends()[1], 'prompt_answers')).toEqual({
      otp: 'otp-answer-7f3a',
    });

    for (const cmd of RECORDING) {
      expect(JSON.stringify(calls(cmd)), cmd).not.toContain('otp-answer-7f3a');
    }
    expect(JSON.stringify({ ...localStorage })).not.toContain('otp-answer-7f3a');
    expect(JSON.stringify({ ...sessionStorage })).not.toContain('otp-answer-7f3a');
    for (const spy of logged) expect(JSON.stringify(spy.mock.calls)).not.toContain('otp-answer-7f3a');

    // The palette keeps no history of its own: what it lists and finds after the send carries no answer.
    const paletteCommands = commandList().map((c) => ({ ...c, label: t(c.labelKey) }));
    expect(JSON.stringify(paletteCommands)).not.toContain('otp-answer-7f3a');
    for (const query of ['', '>', 'otp', 'otp-answer-7f3a']) {
      expect(JSON.stringify(searchPalette(query, [], paletteCommands)), query).not.toContain('otp-answer-7f3a');
    }
  });
});

// ---------------------------------------------------------------- AC-05.e locked secret store

describe('AC-05.e unlocking the secret store and sending again', () => {
  const PASS = 'pa55-phrase';
  const locked = () => ({ code: 'secret.locked', message: 'locked', detail: {} });

  /** `request_send` fails with `secret.locked` until `secret_unlock` succeeded (or always, with `stayLocked`). */
  function lockedEngine(opts: { badPassphrase?: boolean; stayLocked?: boolean } = {}) {
    let unlocked = false;
    mockCommands({
      request_send: () => {
        if (!unlocked || opts.stayLocked) throw locked();
        return null;
      },
      secret_unlock: () => {
        if (opts.badPassphrase) throw { code: 'secret.bad_passphrase', message: 'bad', detail: {} };
        unlocked = true;
        return null;
      },
      request_cancel: () => null,
      response_close: () => null,
    });
  }

  afterEach(async () => {
    // An unlock dialog left open by a test is cancelled, so the next test starts without one.
    const cancel = one('secret-unlock-cancel');
    if (cancel) await fireEvent.click(cancel);
  });

  it('ac05_e_locked_opens_the_unlock_dialog', async () => {
    lockedEngine();
    const sending = responses.send(TAB, REQ);
    const dlg = await find('secret-unlock-dialog');
    const pass = dlg.querySelector<HTMLInputElement>('[data-testid="secret-passphrase"]');
    expect(pass?.type).toBe('password');
    expect(sends()).toHaveLength(1);
    await fireEvent.click(one('secret-unlock-cancel')!);
    await sending;
  });

  it('ac05_e_submit_unlocks_then_sends_again_once', async () => {
    lockedEngine();
    const sending = responses.send(TAB, REQ);
    await find('secret-unlock-dialog');
    await typeInto(one('secret-passphrase')!, PASS);
    await fireEvent.click(one('secret-unlock-submit')!);
    await sending;
    await settle();

    expect(calls('secret_unlock')).toHaveLength(1);
    expect((calls('secret_unlock')[0] as Json).passphrase).toBe(PASS);
    expect(sends()).toHaveLength(2);
    expect(arg(sends()[1], 'tab_id')).toBe(TAB);
    expect(arg(sends()[1], 'id')).toBe(REQ);
    await waitFor(() => expect(one('secret-unlock-dialog')).toBeNull());
  });

  it('ac05_e_still_locked_after_unlock_does_not_send_a_third_time', async () => {
    lockedEngine({ stayLocked: true });
    const sending = responses.send(TAB, REQ);
    await find('secret-unlock-dialog');
    await typeInto(one('secret-passphrase')!, PASS);
    await fireEvent.click(one('secret-unlock-submit')!);
    await waitFor(() => expect(calls('secret_unlock')).toHaveLength(1));
    await waitFor(() => expect(sends()).toHaveLength(2));
    // A second refusal is not answered with another unlock: cancel any dialog it might open.
    await settle(50);
    const again = one('secret-unlock-cancel');
    if (again) await fireEvent.click(again);
    await sending;
    await settle(50);
    expect(sends()).toHaveLength(2);
  });

  it('ac05_e_cancel_sends_nothing_more', async () => {
    lockedEngine();
    const sending = responses.send(TAB, REQ);
    await find('secret-unlock-dialog');
    await fireEvent.click(one('secret-unlock-cancel')!);
    await sending;
    await settle();

    expect(calls('secret_unlock')).toHaveLength(0);
    expect(sends()).toHaveLength(1);
    expect(responses.isSending(TAB)).toBe(false);
    await waitFor(() => expect(one('secret-unlock-dialog')).toBeNull());
  });

  it('ac05_e_bad_passphrase_is_shown_translated_in_the_dialog_without_sending', async () => {
    lockedEngine({ badPassphrase: true });
    void responses.send(TAB, REQ);
    const dlg = await find('secret-unlock-dialog');
    await typeInto(one('secret-passphrase')!, 'wrong');
    await fireEvent.click(one('secret-unlock-submit')!);
    await waitFor(() => expect(calls('secret_unlock')).toHaveLength(1));
    const message = tCode('secret.bad_passphrase');
    expect(message).not.toBe('secret.bad_passphrase');
    await waitFor(() => expect(dlg.textContent).toContain(message));
    await settle();
    expect(one('secret-unlock-dialog')).not.toBeNull();
    expect(sends()).toHaveLength(1);
  });
});
