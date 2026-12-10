// Auth on the macOS kit: the `auth-type` pop-up with every supported kind, the OAuth 2.0 grant as a
// pop-up, the inherited-auth row naming the kind in effect and where it comes from (AC-19.g), and
// the device code sign-in as a sheet: default button last in the foot, Esc closes, Tab stays inside,
// closing gives focus back to the button that opened it (AC-22.a/b).

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mockCommands } from '../../../test/ipc-mock';
import type { Auth, InheritedAuth_Serialize, OAuth2Flow_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import { notify } from '../../stores/notify';
import PopUp from '../../ui/PopUp.svelte';
import AuthEditor from './AuthEditor.svelte';
import DeviceCodeDialog from './DeviceCodeDialog.svelte';
import InheritedAuth from './InheritedAuth.svelte';

// The components keep the props they already have (`auth`/`onchange`, `requestId`/`onopen` with the
// `request_inherited_auth` answer, `flow`/`oncancel`); only what they render is new.

/** Inherit, None, Basic, Bearer, API Key, Digest, OAuth 2.0, OAuth 1.0a, AWS SigV4, JWT. */
const ORDER = ['inherit', 'none', 'basic', 'bearer', 'api_key', 'digest', 'oauth2', 'oauth1', 'aws_sigv4', 'jwt'];
const GRANTS = ['client_credentials', 'authorization_code', 'device_code', 'password'];
const OWNER = '01HXAUTHM4R0000000000000R1';

const OAUTH2 = {
  type: 'oauth2',
  grant: 'authorization_code',
  token_url: 'http://127.0.0.1:9/token',
  client_id: 'cid',
  pkce: true,
  client_auth: 'basic',
  add_to: 'header',
  auto_refresh: true,
} as unknown as Auth;

const DEVICE: OAuth2Flow_Serialize = {
  flow_id: 'flow-d',
  authorize_url: null,
  user_code: 'WDJB-MJHT',
  verification_uri: 'https://example.test/device',
  interval_secs: 5,
};

function one(id: string, root: ParentNode = document): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id, root);
    if (!el) throw new Error(`no ${id}`);
    return el;
  });
}

/** The native select behind a pop-up (the test id may sit on the select or on its wrapper). */
function selectOf(el: HTMLElement): HTMLSelectElement {
  const select = el instanceof HTMLSelectElement ? el : el.querySelector('select');
  if (!select) throw new Error('no select');
  return select;
}

const values = (select: HTMLSelectElement) => Array.from(select.options).map((o) => o.value);

/** Whether `select` is drawn by the kit's `PopUp`: inside the same wrapper `PopUp` itself renders. */
function isPopUp(select: HTMLSelectElement): boolean {
  const view = render(PopUp, { value: 'a', options: [{ value: 'a', label: 'A' }] });
  const wrapper = view.container.querySelector('select')!.parentElement!;
  const classes = Array.from(wrapper.classList);
  view.unmount();
  expect(classes.length, 'PopUp wraps its select').toBeGreaterThan(0);
  const host = select.parentElement;
  return host !== null && host.tagName === wrapper.tagName && classes.every((c) => host.classList.contains(c));
}

function editor(auth: Auth) {
  const onchange = vi.fn();
  mockCommands({});
  render(AuthEditor, { auth, onchange });
  return { onchange };
}

function topDialog(): HTMLElement {
  const all = document.querySelectorAll<HTMLElement>('[role="dialog"]');
  const box = all[all.length - 1];
  if (!box) throw new Error('no dialog');
  return box;
}

/** Controls Tab can reach inside `box`. */
function focusables(box: HTMLElement): HTMLElement[] {
  return Array.from(box.querySelectorAll<HTMLElement>('button, [href], input, select, textarea, [tabindex="0"]')).filter(
    (el) => !el.matches(':disabled'),
  );
}

/** Opens the device code sheet from a focused opener; the sheet goes away when it asks to close. */
async function openDeviceSheet() {
  const opener = document.createElement('button');
  opener.textContent = 'open';
  document.body.append(opener);
  opener.focus();
  const view = render(DeviceCodeDialog, { flow: DEVICE, oncancel: () => view.unmount() });
  const box = await waitFor(topDialog);
  return { opener, box };
}

afterEach(() => {
  cleanup();
  notify.clear();
  setLang('en');
  document.body.replaceChildren();
});

describe('AC-19.g auth tab', () => {
  it('auth-type is a PopUp listing every supported kind in order', async () => {
    editor({ type: 'inherit' });
    const select = selectOf(await find('auth-type'));
    expect(values(select)).toEqual(ORDER);
    expect(select.value).toBe('inherit');
    for (const option of Array.from(select.options)) expect(option.textContent?.trim(), option.value).not.toBe('');
    expect(isPopUp(select), 'auth-type is a PopUp').toBe(true);
  });

  it('choosing a kind in the pop-up hands that kind to onchange', async () => {
    const { onchange } = editor({ type: 'none' });
    const select = selectOf(await find('auth-type'));
    for (const kind of ['oauth1', 'jwt']) {
      select.value = kind;
      await fireEvent.change(select);
      await waitFor(() => expect(onchange.mock.calls.at(-1)?.[0]).toMatchObject({ type: kind }));
    }
  });

  it('the OAuth 2.0 grant is a PopUp', async () => {
    editor(OAUTH2);
    const grant = await waitFor(() => {
      const found = Array.from(document.querySelectorAll('select')).find((s) => GRANTS.every((g) => values(s).includes(g)));
      if (!found) throw new Error('no grant select');
      return found;
    });
    // `pkce: true` reads as the one "Authorization code + PKCE" choice.
    expect(grant.value).toBe('authorization_code_pkce');
    expect(isPopUp(grant), 'grant is a PopUp').toBe(true);
  });

  it.for<[string, InheritedAuth_Serialize, string]>([
    ['collection', { auth: { type: 'basic', username: 'u', password: 'p' }, owner: { kind: 'collection', id: OWNER, name: 'Users' } }, 'basic'],
    ['folder', { auth: { type: 'bearer', token: 't' }, owner: { kind: 'folder', id: OWNER, name: 'Admin' } }, 'bearer'],
  ])('the Inherit row shows the kind in effect and its %s', async ([, answer, kind]) => {
    // The kind's name as the auth-type pop-up shows it.
    editor({ type: 'none' });
    const option = Array.from(selectOf(await find('auth-type')).options).find((o) => o.value === kind)!;
    const label = option.textContent!.trim();
    cleanup();
    mockCommands({ request_inherited_auth: () => answer });
    render(InheritedAuth, { requestId: OWNER, onopen: vi.fn() });
    await waitFor(() => expect(document.body.textContent).toContain(label));
    expect(document.body.textContent).toContain(answer.owner!.name!);
  });
});

describe('AC-22.a/b DeviceCodeDialog', () => {
  it('renders a sheet whose default button is the last one in the foot', async () => {
    const { box } = await openDeviceSheet();
    expect(box.textContent).toContain('WDJB-MJHT');
    const foot = box.querySelector('.sheet-foot');
    expect(foot, '.sheet-foot').not.toBeNull();
    const buttons = Array.from(foot!.querySelectorAll('button'));
    const last = buttons[buttons.length - 1];
    expect(last.classList.contains('btn') && last.classList.contains('def'), 'last foot button is .btn.def').toBe(true);
  });

  it('focus moves into it on open; Tab from the last control wraps to the first and back', async () => {
    const { box } = await openDeviceSheet();
    expect(box.contains(document.activeElement), 'focus is in the sheet').toBe(true);
    const all = focusables(box);
    expect(all.length).toBeGreaterThan(1);
    all[all.length - 1].focus();
    await fireEvent.keyDown(document.activeElement!, { key: 'Tab' });
    expect(document.activeElement, 'Tab from the last control').toBe(all[0]);
    await fireEvent.keyDown(document.activeElement!, { key: 'Tab', shiftKey: true });
    expect(document.activeElement, 'Shift+Tab from the first control').toBe(all[all.length - 1]);
  });

  it('Esc closes it and focus returns to the element that opened it', async () => {
    const { opener, box } = await openDeviceSheet();
    await fireEvent.keyDown(box, { key: 'Escape' });
    await waitFor(() => expect(document.querySelectorAll('[role="dialog"]')).toHaveLength(0));
    await waitFor(() => expect(document.activeElement).toBe(opener));
  });
});
