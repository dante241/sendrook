// T16 — shared accessibility of the common components: the modal focus trap, inert background and
// focus return (AC-22.e), the polite toast region (AC-22.h) and translated names of their controls
// (AC-23.d). Black-box: DOM roles/attributes and document.activeElement only.

import { FluentBundle, FluentResource } from '@fluent/bundle';
import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { createRawSnippet, tick } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../../i18n';
import { toasts } from '../../stores/toasts';
import Modal from './Modal.svelte';
import Toasts from './Toasts.svelte';

/** Content: two reachable controls, then controls the trap must skip (hidden, disabled, inert). */
const BODY = `<div>
  <button type="button" data-k="first-content">First</button>
  <input data-k="last" aria-label="Last" />
  <button type="button" data-k="skip" hidden>Hidden</button>
  <div hidden><button type="button" data-k="skip">Inside hidden</button></div>
  <button type="button" data-k="skip" disabled>Disabled</button>
  <input data-k="skip" aria-label="Disabled input" disabled />
  <div inert><button type="button" data-k="skip">Inside inert</button></div>
</div>`;

const content = createRawSnippet(() => ({ render: () => BODY }));

let chrome: HTMLElement;
let opener: HTMLButtonElement;
let host: HTMLElement;
let aside: HTMLElement;

beforeEach(() => {
  // The app chrome holds the page and the button that opens the modal; the modal mounts inside it
  // like the app's dialogs do. A second region sits beside the chrome.
  chrome = document.createElement('div');
  chrome.dataset.testid = 'app-chrome';
  chrome.innerHTML = '<main><button type="button" data-k="opener">Open</button><a href="#x">Link</a></main>';
  host = document.createElement('div');
  chrome.append(host);
  aside = document.createElement('aside');
  aside.innerHTML = '<button type="button" data-k="aside">Elsewhere</button>';
  document.body.append(chrome, aside);
  opener = chrome.querySelector<HTMLButtonElement>('[data-k="opener"]')!;
  opener.focus();
});

afterEach(() => {
  cleanup();
  toasts.clear();
  chrome.remove();
  aside.remove();
  setLang('en');
});

function open(onclose: () => void = () => {}) {
  const view = render(Modal, { target: host, props: { title: 'Dialog', onclose, children: content } });
  const dialog = document.querySelector<HTMLElement>('[role="dialog"]');
  if (!dialog) throw new Error('no dialog');
  return { ...view, dialog };
}

const active = () => document.activeElement as HTMLElement | null;
const isSkipped = (el: Element | null) => !!el && (el as HTMLElement).dataset.k === 'skip';

async function press(key: string, init: KeyboardEventInit = {}) {
  await fireEvent.keyDown(active() ?? document.body, { key, ...init });
}

describe('AC-22.e modal focus trap', () => {
  it('ac22_e_tab_on_the_last_reachable_control_wraps_to_the_first_skipping_hidden_disabled_and_inert', async () => {
    const { dialog } = open();
    dialog.querySelector<HTMLElement>('[data-k="last"]')!.focus();
    await press('Tab');
    const first = active();
    expect(dialog.contains(first)).toBe(true);
    expect(first?.dataset.k).not.toBe('last');
    expect(isSkipped(first)).toBe(false);
    expect(first?.closest('[hidden], [inert]')).toBeNull();
    expect(first?.hasAttribute('disabled')).toBe(false);
  });

  it('ac22_e_shift_tab_on_the_first_control_wraps_to_the_last_reachable_one', async () => {
    const { dialog } = open();
    dialog.querySelector<HTMLElement>('[data-k="last"]')!.focus();
    await press('Tab');
    const first = active();
    await press('Tab', { shiftKey: true });
    expect(active()).toBe(dialog.querySelector('[data-k="last"]'));
    expect(active()).not.toBe(first);
  });

  it('ac22_e_focus_never_lands_on_a_hidden_disabled_or_inert_control_while_cycling', async () => {
    const { dialog } = open();
    const seen: (HTMLElement | null)[] = [];
    dialog.querySelector<HTMLElement>('[data-k="last"]')!.focus();
    for (let i = 0; i < 4; i++) {
      await press('Tab');
      seen.push(active());
      await press('Tab', { shiftKey: true });
      seen.push(active());
    }
    for (const el of seen) {
      expect(dialog.contains(el)).toBe(true);
      expect(isSkipped(el)).toBe(false);
    }
  });

  it('ac22_e_content_outside_the_modal_is_inert_while_it_is_open', () => {
    const { dialog } = open();
    expect(opener.closest('[inert]')).not.toBeNull();
    expect(aside.closest('[inert]')).not.toBeNull();
    expect(dialog.closest('[inert]')).toBeNull();
  });

  it('ac22_e_closing_removes_inert_and_returns_focus_to_the_opener', async () => {
    const { unmount } = open();
    expect(active()).not.toBe(opener);
    unmount();
    await tick();
    expect(opener.closest('[inert]')).toBeNull();
    expect(aside.closest('[inert]')).toBeNull();
    expect(active()).toBe(opener);
  });

  it('ac22_e_when_the_opener_is_gone_focus_falls_back_into_the_app_chrome_without_error', async () => {
    const errors: unknown[] = [];
    const onError = (e: ErrorEvent) => errors.push(e.error);
    window.addEventListener('error', onError);
    try {
      const { unmount } = open();
      opener.remove();
      expect(() => unmount()).not.toThrow();
      await tick();
      expect(chrome.contains(active())).toBe(true);
      expect(errors).toEqual([]);
    } finally {
      window.removeEventListener('error', onError);
    }
  });
});

const timeout = { code: 'http.timeout', message: 'socket idle after 30000 ms', detail: { timeout_ms: '30000' } };

/** The polite status region holding `el`, if any. */
const politeRegion = (el: Element) => el.closest('[role="status"][aria-live="polite"]');

describe('AC-22.h toasts are announced politely, once each', () => {
  it('ac22_h_info_and_error_toasts_sit_inside_a_polite_status_region', async () => {
    render(Toasts);
    toasts.info('app-toast-details');
    toasts.error(timeout);
    const shown = await waitFor(() => {
      const all = Array.from(document.querySelectorAll('[data-testid="toast"]'));
      expect(all).toHaveLength(2);
      return all;
    });
    for (const toast of shown) expect(politeRegion(toast), toast.outerHTML).not.toBeNull();
    expect(politeRegion(shown[0])).toBe(politeRegion(shown[1]));
  });

  it('ac22_h_adding_a_toast_does_not_re_insert_the_text_of_an_earlier_one', async () => {
    render(Toasts);
    toasts.info('app-toast-details');
    const first = await waitFor(() => {
      const el = document.querySelector('[data-testid="toast"]');
      expect(el).not.toBeNull();
      return el!;
    });
    const text = first.textContent ?? '';
    const region = politeRegion(first)!;
    expect(region).not.toBeNull();

    const added: Node[] = [];
    const observer = new MutationObserver((records) => records.forEach((r) => added.push(...r.addedNodes)));
    observer.observe(region, { childList: true, subtree: true, characterData: true });
    toasts.error(timeout);
    toasts.info('app-toast-code');
    await waitFor(() => expect(document.querySelectorAll('[data-testid="toast"]')).toHaveLength(3));
    observer.disconnect();

    expect(first.isConnected).toBe(true);
    expect(first.textContent).toBe(text);
    for (const node of added) expect(first.contains(node)).toBe(false);
  });
});

const sources = import.meta.glob('../../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

/** Message ids whose plain value in `language` is exactly `text`. */
function idsWithText(language: string, text: string): string[] {
  const bundle = new FluentBundle(language, { useIsolating: false });
  const files = Object.entries(sources).filter(([path]) => path.includes(`/locales/${language}/`));
  for (const [, source] of files) bundle.addResource(new FluentResource(source));
  const out: string[] = [];
  for (const [, source] of files) {
    for (const m of source.matchAll(/^([a-z][a-z0-9-]*)\s*=/gm)) {
      const message = bundle.getMessage(m[1]);
      if (message?.value && bundle.formatPattern(message.value, {}, []) === text) out.push(m[1]);
    }
  }
  return out;
}

describe('AC-23.d controls of the common components are named from keys in en and vi', () => {
  /** Accessible name of every button the modal and the toasts render, by position. */
  async function names(): Promise<string[]> {
    const { unmount } = open();
    render(Toasts);
    toasts.error(timeout);
    toasts.info('app-toast-details');
    await waitFor(() => expect(document.querySelectorAll('[data-testid="toast"]')).toHaveLength(2));
    // The modal's own and the toasts' buttons: everything except the page and dialog content above.
    const scope = Array.from(document.querySelectorAll<HTMLElement>('button')).filter((b) => !b.closest('[data-k]') && !b.dataset.k);
    const out = scope.map((b) => (b.getAttribute('aria-label') ?? b.textContent ?? '').trim());
    unmount();
    cleanup();
    toasts.clear();
    return out;
  }

  it('ac23_d_every_icon_or_text_button_has_a_name_from_one_key_in_both_languages', async () => {
    const en = await names();
    setLang('vi');
    const vi = await names();
    expect(vi).toHaveLength(en.length);
    en.forEach((label, i) => {
      expect(label, `button ${i}`).toBeTruthy();
      expect(vi[i], `button ${i}`).toBeTruthy();
      const shared = idsWithText('en', label).filter((key) => idsWithText('vi', vi[i]).includes(key));
      expect(shared, `"${label}" / "${vi[i]}"`).not.toHaveLength(0);
    });
  });
});
