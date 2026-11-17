// Prompt variables at send time (AC-15.d–f): `template.prompt_required` from `request_send` opens the
// prompt dialog prefilled with defaults; Submit resends once with the answers, Cancel/Escape abandon
// the attempt; answers are never stored or logged and are asked again on the next send.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import {
  ID,
  arg,
  bootWorkspace,
  byTestId,
  callCount,
  calls,
  errorInfo,
  lastCall,
  one,
  openRequest,
  press,
  sendActive,
  tr,
  type Json,
} from '../harness';
import { find, gone, openPalette, query, settle } from '../m2/helpers';
import { dialog, setValue } from './helpers';

/** `request_send` that requires `otp` (default `000`) unless answered. */
function promptingSend(a: Json): null {
  const answers = arg(a, 'prompt_answers') ?? {};
  if (!('otp' in answers)) throw errorInfo('template.prompt_required', { keys: 'otp', 'default:otp': '000' });
  return null;
}

async function promptOnSend(): Promise<{ tab: string; input: HTMLInputElement; dlg: HTMLElement }> {
  await bootWorkspace({ handlers: { request_send: promptingSend } });
  await openRequest(ID.list, true);
  const tab = await sendActive();
  const dlg = await dialog('prompt-dialog');
  const input = await waitFor(() => {
    const el = byTestId('prompt-input', dlg).find((i) => i.dataset.key === 'otp');
    if (!el) throw new Error('no prompt-input otp');
    return el as HTMLInputElement;
  });
  return { tab, input, dlg };
}

function labelOf(input: HTMLInputElement): string {
  const labelled = (input.getAttribute('aria-labelledby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent ?? '');
  return [input.labels?.[0]?.textContent ?? '', input.getAttribute('aria-label') ?? '', ...labelled].join(' ');
}

async function expectNotSending() {
  await settle(50);
  expect(callCount('request_send')).toBe(1);
  expect((await find('send-button')).textContent?.trim()).toBe(tr('en', 'editor-send'));
}

describe('AC-15.d prompt dialog', () => {
  it('AC-15.d template.prompt_required opens prompt-dialog with prompt-input "otp" prefilled 000', async () => {
    const { input } = await promptOnSend();
    expect(input.value).toBe('000');
    expect(labelOf(input)).toContain('otp');
    expect(callCount('request_send')).toBe(1);
  });

  it('AC-15.d Submit resends exactly once with {otp: <typed value>}', async () => {
    const { tab, input, dlg } = await promptOnSend();
    await setValue(input, '123456');
    await fireEvent.click(await find('prompt-submit', dlg));
    await waitFor(() => expect(callCount('request_send')).toBe(2));
    await gone('prompt-dialog');
    await settle(50);
    expect(callCount('request_send')).toBe(2);
    const send = lastCall('request_send');
    expect(arg(send, 'tab_id')).toBe(tab);
    expect(arg(send, 'id')).toBe(ID.list);
    expect(arg(send, 'prompt_answers')).toEqual({ otp: '123456' });
  });
});

describe('AC-15.e cancelling', () => {
  it('AC-15.e prompt-cancel sends nothing more and leaves the tab idle', async () => {
    const { dlg } = await promptOnSend();
    await fireEvent.click(await find('prompt-cancel', dlg));
    await gone('prompt-dialog');
    await expectNotSending();
  });

  it('AC-15.e Escape sends nothing more and leaves the tab idle', async () => {
    const { input } = await promptOnSend();
    input.focus();
    press('Escape', {}, input);
    await gone('prompt-dialog');
    await expectNotSending();
  });

  it('AC-15.e promptVariables resolves null on cancel', async () => {
    // The contract names the function, not the file: a `.ts` module or a component's `<script module>` both count.
    const modules = import.meta.glob('/src/lib/components/prompt/*.{ts,svelte}', { eager: true }) as Record<string, Json>;
    const mod = Object.entries(modules).find(([path, m]) => !path.endsWith('.test.ts') && typeof m.promptVariables === 'function');
    expect(mod, 'a module in components/prompt exports promptVariables').toBeDefined();
    await bootWorkspace();
    const answer = mod![1].promptVariables([{ key: 'otp', default: '000', description: null }]) as Promise<unknown>;
    const dlg = await dialog('prompt-dialog');
    await fireEvent.click(await find('prompt-cancel', dlg));
    await expect(answer).resolves.toBeNull();
    expect(callCount('request_send')).toBe(0);
  });
});

describe('AC-15.f answers are not kept', () => {
  it('AC-15.f the answer reaches no request_edit, workspace_local_set, settings_set, storage or palette, and the next send asks again', async () => {
    const secret = '774411';
    const { input, dlg } = await promptOnSend();
    await setValue(input, secret);
    await fireEvent.click(await find('prompt-submit', dlg));
    await waitFor(() => expect(callCount('request_send')).toBe(2));
    await gone('prompt-dialog');
    await settle(100);

    for (const cmd of ['request_edit', 'workspace_local_set', 'settings_set']) {
      expect(JSON.stringify(calls(cmd as never)), cmd).not.toContain(secret);
    }
    const stored = [localStorage, sessionStorage].flatMap((s) => Object.keys(s).map((k) => `${k}=${s.getItem(k)}`)).join('\n');
    expect(stored).not.toContain(secret);
    await openPalette();
    await query('>');
    expect(one('palette')?.textContent ?? '').not.toContain(secret);
    press('Escape');
    await gone('palette');

    await sendActive();
    await waitFor(() => expect(callCount('request_send')).toBe(3));
    expect(arg(lastCall('request_send'), 'prompt_answers') ?? {}).not.toHaveProperty('otp');
    const again = await dialog('prompt-dialog');
    const field = byTestId('prompt-input', again).find((i) => i.dataset.key === 'otp') as HTMLInputElement;
    expect(field.value).toBe('000');
  });
});
