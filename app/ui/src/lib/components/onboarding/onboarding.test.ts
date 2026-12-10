// The first-run panel on its own: keys from the effective bindings, the send keys send once and mark it
// seen, Skip and Esc mark it seen without sending, a custom send binding replaces the default one.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ShortcutBinding, UserSettings_Serialize } from '../../bindings';
import { registerCommands } from '../../commands';
import { t } from '../../i18n';
import { isMac, type Overrides } from '../../shortcuts';
import { settings } from '../../stores/settings';
import { calls, mockCommands } from '../../../test/ipc-mock';
import Onboarding from './Onboarding.svelte';

const MAC = isMac();
const CUSTOM_SEND: ShortcutBinding = { key: 'Enter', code: 'Enter', mod_key: true, alt: false, shift: true };

let unregister: (() => void) | null = null;

afterEach(() => {
  cleanup();
  unregister?.();
  unregister = null;
  settings.reset();
});

/** Opens the panel over loaded settings (flag not seen) with a spy as the send command. */
async function open(overrides: Overrides = {}) {
  let saved = { onboarding_seen: false, shortcuts: overrides } as unknown as UserSettings_Serialize;
  let revision = 0;
  mockCommands({
    settings_get: () => ({ settings: saved, revision }),
    settings_set: (a) => {
      saved = a.settings;
      revision += 1;
      return { settings: saved, revision };
    },
  });
  await settings.load(null);
  const send = vi.fn();
  unregister = registerCommands({ send: { run: send } });
  const onclose = vi.fn();
  render(Onboarding, { overrides, onclose });
  const panel = await waitFor(() => {
    const el = document.querySelector<HTMLElement>('[data-testid="onboarding"]');
    if (!el) throw new Error('onboarding not shown');
    return el;
  });
  return { panel, send, onclose, saves: () => calls('settings_set') as { settings: UserSettings_Serialize }[] };
}

const flat = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, '');
const key = (el: Element, init: KeyboardEventInit) => fireEvent.keyDown(el, { bubbles: true, cancelable: true, ...init });

describe('onboarding panel', () => {
  it('a dialog with the greeting, the default send keys, the palette and sheet hints and a focused Skip', async () => {
    const { panel } = await open();
    expect(panel.getAttribute('role')).toBe('dialog');
    expect(panel.getAttribute('aria-modal')).toBe('true');
    const title = panel.querySelector('h2.ttl')!;
    expect(title.textContent).toBe(t('onboarding-title'));
    expect(panel.getAttribute('aria-labelledby')).toBe(title.id);
    expect(panel.textContent).toContain(t('onboarding-body'));
    expect(panel.querySelector('.app-icon')).not.toBeNull();
    const keys = panel.querySelector('[data-testid="onboarding-send-keys"]')!;
    expect(keys.querySelector('kbd.kbd')).not.toBeNull();
    expect(flat(keys)).toBe(MAC ? '⌘↵' : 'Ctrl+↵');
    expect(flat(keys.parentElement)).toBe(flat({ textContent: `${t('onboarding-press')}${flat(keys)}${t('onboarding-to-send')}` } as Element));
    // The sheet hint is its Cmd/Ctrl binding (`?` alone does nothing in a text field).
    expect(flat(panel)).toContain(`${MAC ? '⌘K' : 'Ctrl+K'}${t('onboarding-hint-palette').replace(/\s+/g, '')}`);
    expect(flat(panel)).toContain(`${MAC ? '⌘/' : 'Ctrl+/'}${t('onboarding-hint-cheatsheet').replace(/\s+/g, '')}`);
    const skip = panel.querySelector<HTMLElement>('[data-testid="onboarding-skip"]')!;
    expect(skip.matches('button.btn.link')).toBe(true);
    expect(skip.textContent).toBe(t('onboarding-skip'));
    await waitFor(() => expect(document.activeElement).toBe(skip));
  });

  it('the send keys close it, send once and save the flag once', async () => {
    const { panel, send, onclose, saves } = await open();
    const event = new KeyboardEvent('keydown', { key: 'Enter', metaKey: MAC, ctrlKey: !MAC, bubbles: true, cancelable: true });
    document.activeElement!.dispatchEvent(event);
    expect(event.defaultPrevented, 'the app shortcuts must not send it again').toBe(true);
    // A second press before the panel is gone does nothing more.
    await key(panel, { key: 'Enter', metaKey: MAC, ctrlKey: !MAC });
    expect(onclose).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(saves()).toHaveLength(1));
    expect(saves()[0].settings.onboarding_seen).toBe(true);
    expect(send).toHaveBeenCalledTimes(1);
  });

  it('other keys inside the panel neither send nor close it', async () => {
    const { panel, send, onclose, saves } = await open();
    await key(panel, { key: 'Enter' });
    await key(panel, { key: 'k', code: 'KeyK', metaKey: MAC, ctrlKey: !MAC });
    expect(onclose).not.toHaveBeenCalled();
    expect(send).not.toHaveBeenCalled();
    expect(saves()).toHaveLength(0);
  });

  it('Skip closes it and saves the flag without sending', async () => {
    const { panel, send, onclose, saves } = await open();
    await fireEvent.click(panel.querySelector('[data-testid="onboarding-skip"]')!);
    expect(onclose).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(saves()).toHaveLength(1));
    expect(saves()[0].settings.onboarding_seen).toBe(true);
    expect(send).not.toHaveBeenCalled();
  });

  it('Esc closes it and saves the flag without sending', async () => {
    const { send, onclose, saves } = await open();
    await key(document.activeElement!, { key: 'Escape' });
    expect(onclose).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(saves()).toHaveLength(1));
    expect(saves()[0].settings.onboarding_seen).toBe(true);
    expect(send).not.toHaveBeenCalled();
  });

  it('a custom send binding is shown and sends; the default one no longer does', async () => {
    const { panel, send, onclose } = await open({ send: [CUSTOM_SEND] });
    expect(flat(panel.querySelector('[data-testid="onboarding-send-keys"]'))).toBe(MAC ? '⇧⌘↵' : 'Ctrl+Shift+↵');
    await key(panel, { key: 'Enter', code: 'Enter', metaKey: MAC, ctrlKey: !MAC });
    expect(send).not.toHaveBeenCalled();
    await key(panel, { key: 'Enter', code: 'Enter', metaKey: MAC, ctrlKey: !MAC, shiftKey: true });
    expect(onclose).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(send).toHaveBeenCalledTimes(1));
  });

  it('with send unbound the press line is left out and Skip still closes it', async () => {
    const { panel, onclose } = await open({ send: [] });
    expect(panel.querySelector('[data-testid="onboarding-send-keys"]')).toBeNull();
    expect(panel.textContent).not.toContain(t('onboarding-to-send'));
    await fireEvent.click(panel.querySelector('[data-testid="onboarding-skip"]')!);
    expect(onclose).toHaveBeenCalledTimes(1);
  });
});
