// Prompt-variables dialog (AC-15.d dialog part, AC-15.e cancel/Escape, AC-15.f asks again), driven the
// way the app reaches it: `request_send` fails with `template.prompt_required` (detail `keys` split by
// `\n`, `default:<key>`), `responses.send` opens the mounted `PromptVariablesDialog`.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../i18n';
import { calls, mockCommands } from '../../../test/ipc-mock';
import { responses } from '../../stores/responses';
import type * as DialogModule from './PromptVariablesDialog.svelte';

type Json = any;

// Loaded by glob: a missing dialog fails each test's assertions instead of the whole file's import.
const dialog = Object.values(
  import.meta.glob<typeof DialogModule>('./PromptVariablesDialog.svelte', { eager: true }),
)[0];

const TAB = 'tab-prompt-dialog';
const REQ = '01HXPROMPTD0000000000000D1';

const one = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const inputs = () => Array.from(document.querySelectorAll<HTMLInputElement>('[data-testid="prompt-input"]'));
const input = (key: string) => inputs().find((el) => el.dataset.key === key);
const settle = (ms = 20) => new Promise((r) => setTimeout(r, ms));
const sends = () => calls('request_send') as Json[];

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

/** Text naming `el`: its `<label>`s, `aria-label` and `aria-labelledby` targets. */
function accessibleName(el: HTMLElement): string {
  const labels = Array.from((el as HTMLInputElement).labels ?? []).map((l) => l.textContent ?? '');
  const aria = el.getAttribute('aria-label') ?? '';
  const by = (el.getAttribute('aria-labelledby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent ?? '');
  return [...labels, aria, ...by].join(' ');
}

async function typeInto(el: HTMLElement, value: string) {
  el.focus();
  await fireEvent.input(el, { target: { value } });
  await fireEvent.change(el, { target: { value } });
}

/**
 * An engine whose request needs prompt variables `keys` (with `defaults`): `request_send` without an
 * answer for each key fails with `template.prompt_required`, with all of them it starts the send.
 */
function engine(keys: string[], defaults: Record<string, string> = {}) {
  const detail: Record<string, string> = { keys: keys.join('\n') };
  for (const [k, v] of Object.entries(defaults)) detail[`default:${k}`] = v;
  mockCommands({
    request_send: (a: Json) => {
      const answers = (arg(a, 'prompt_answers') ?? {}) as Record<string, string>;
      if (keys.some((k) => !(k in answers))) {
        throw { code: 'template.prompt_required', message: `Enter a value for: ${keys.join('\n')}`, detail };
      }
      return null;
    },
    request_cancel: () => null,
    response_close: () => null,
  });
}

beforeEach(() => {
  setLang('en');
  responses.reset();
  engine(['otp'], { otp: '000' });
  expect(dialog?.default, 'PromptVariablesDialog.svelte').toBeTruthy();
  render(dialog!.default);
});

afterEach(() => {
  responses.reset();
  cleanup();
  vi.restoreAllMocks();
});

describe('AC-15.d prompt dialog', () => {
  it('ac15_d_nothing_is_shown_until_a_send_needs_it', async () => {
    await settle();
    expect(one('prompt-dialog')).toBeNull();
  });

  it('ac15_d_one_input_per_key_labelled_and_prefilled_with_the_default', async () => {
    void responses.send(TAB, REQ);
    await find('prompt-dialog');
    expect(inputs()).toHaveLength(1);
    const otp = input('otp')!;
    expect(otp).toBeTruthy();
    expect(otp.value).toBe('000');
    expect(accessibleName(otp)).toContain('otp');
  });

  it('ac15_d_several_keys_get_their_own_inputs_and_defaults', async () => {
    engine(['host', 'otp'], { otp: '000' });
    void responses.send(TAB, REQ);
    await find('prompt-dialog');
    expect(inputs().map((el) => el.dataset.key)).toEqual(expect.arrayContaining(['host', 'otp']));
    expect(inputs()).toHaveLength(2);
    expect(input('host')!.value).toBe('');
    expect(input('otp')!.value).toBe('000');
    expect(accessibleName(input('host')!)).toContain('host');
    expect(accessibleName(input('otp')!)).toContain('otp');
  });

  it('ac15_d_submit_sends_the_typed_answer_once_and_closes', async () => {
    const sending = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await typeInto(input('otp')!, '123');
    await fireEvent.click(one('prompt-submit')!);
    await sending;
    await settle();
    expect(sends()).toHaveLength(2);
    expect(arg(sends()[1], 'tab_id')).toBe(TAB);
    expect(arg(sends()[1], 'id')).toBe(REQ);
    expect(arg(sends()[1], 'prompt_answers')).toEqual({ otp: '123' });
    await waitFor(() => expect(one('prompt-dialog')).toBeNull());
  });

  it('ac15_d_submit_keeps_untouched_defaults', async () => {
    engine(['host', 'otp'], { otp: '000' });
    const sending = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await typeInto(input('host')!, 'api.local');
    await fireEvent.click(one('prompt-submit')!);
    await sending;
    expect(sends()).toHaveLength(2);
    expect(arg(sends()[1], 'prompt_answers')).toEqual({ host: 'api.local', otp: '000' });
  });
});

describe('AC-15.e cancelling the prompt', () => {
  it('ac15_e_cancel_sends_nothing_more_and_closes', async () => {
    const sending = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await typeInto(input('otp')!, '123');
    await fireEvent.click(one('prompt-cancel')!);
    await sending;
    await settle();
    expect(sends()).toHaveLength(1);
    expect(responses.isSending(TAB)).toBe(false);
    await waitFor(() => expect(one('prompt-dialog')).toBeNull());
  });

  it('ac15_e_escape_sends_nothing_more_and_closes', async () => {
    const sending = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await fireEvent.keyDown(input('otp')!, { key: 'Escape' });
    await sending;
    await settle();
    expect(sends()).toHaveLength(1);
    expect(responses.isSending(TAB)).toBe(false);
    await waitFor(() => expect(one('prompt-dialog')).toBeNull());
  });
});

describe('AC-15.f answers live for one send', () => {
  it('ac15_f_the_next_prompt_starts_from_the_default_again', async () => {
    const first = responses.send(TAB, REQ);
    await find('prompt-dialog');
    await typeInto(input('otp')!, '123');
    await fireEvent.click(one('prompt-submit')!);
    await first;
    await waitFor(() => expect(one('prompt-dialog')).toBeNull());

    void responses.send(TAB, REQ);
    await find('prompt-dialog');
    expect(input('otp')!.value).toBe('000');
  });
});
