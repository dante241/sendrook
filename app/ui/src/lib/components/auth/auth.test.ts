// Auth components on their own (AC-10.a/b/c/e/g): the auth-type select and per-kind fields of
// `AuthEditor`, masked secret fields with the template overlay, the inherited-auth line of
// `InheritedAuth`, and the OAuth2 panel (authorize → wait, token status, device code, clear, errors).

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import type { Component } from 'svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { calls, listenerTargets, mockCommands } from '../../../test/ipc-mock';
import type { Auth, InheritedAuth_Serialize, TokenInfo_Serialize } from '../../bindings';
import { setLang, t, tCode } from '../../i18n';
import type { CommandName } from '../../ipc';
import { notify } from '../../stores/notify';

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

// Loaded lazily so a missing component fails its own tests instead of the whole file.
const modules = import.meta.glob<{ default: Component<any> }>('./*.svelte');

async function component(name: 'AuthEditor' | 'InheritedAuth' | 'OAuth2Panel'): Promise<Component<any>> {
  const load = modules[`./${name}.svelte`];
  if (!load) throw new Error(`components/auth/${name}.svelte does not exist`);
  return (await load()).default;
}

const vi_ftl = import.meta.glob<string>('../../../../../../locales/vi/auth.ftl', { query: '?raw', import: 'default', eager: true });
const en_ftl = import.meta.glob<string>('../../../../../../locales/en/auth.ftl', { query: '?raw', import: 'default', eager: true });

/** Message ids defined in a `.ftl` source. */
function keys(src: Record<string, string>): string[] {
  const text = Object.values(src)[0] ?? '';
  return [...text.matchAll(/^([a-z][a-z0-9-]*)\s*=/gm)].map((m) => m[1]);
}

const ALL_TYPES = ['inherit', 'none', 'basic', 'bearer', 'api_key', 'digest', 'oauth2', 'oauth1', 'aws_sigv4', 'jwt'];
const OWNER = '01HXAUTHR00000000000000R1';
const USERS = '01HXAUTHC00000000000000C1';

/** Argument `name` of a recorded call, whichever case the caller used. */
function arg(call: unknown, name: string): unknown {
  const a = call as Record<string, unknown>;
  const camel = name.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
  return a[name] ?? a[camel];
}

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

function typeSelect(): HTMLSelectElement {
  const el = one('auth-type');
  if (!(el instanceof HTMLSelectElement)) throw new Error('auth-type is not a select');
  return el;
}

/** The control of the `auth-field` whose `data-key` is `key`. */
function field(key: string): HTMLInputElement {
  const el = [...document.querySelectorAll<HTMLElement>('[data-testid="auth-field"]')].find((f) => f.dataset.key === key);
  if (!el) throw new Error(`no auth-field ${key}`);
  if (el.matches('input, textarea, select')) return el as HTMLInputElement;
  const control = el.querySelector<HTMLInputElement>('input, textarea, select');
  if (!control) throw new Error(`auth-field ${key} has no control`);
  return control;
}

function overlayOf(input: HTMLElement): HTMLElement | undefined {
  return [...document.querySelectorAll<HTMLElement>('[data-testid="template-overlay"]')].find((o) => o.parentElement?.contains(input));
}

async function type(input: HTMLInputElement, text: string) {
  input.focus();
  await fireEvent.input(input, { target: { value: text } });
  await fireEvent.change(input, { target: { value: text } });
  input.blur();
  await fireEvent.blur(input);
  await fireEvent.focusOut(input);
}

async function editor(auth: Auth, container?: boolean) {
  const onchange = vi.fn();
  const AuthEditor = await component('AuthEditor');
  mockCommands({});
  const view = render(AuthEditor, { auth, onchange, ...(container === undefined ? {} : { container }) });
  await find('auth-editor');
  return { onchange, view };
}

function lastChange(onchange: ReturnType<typeof vi.fn>): any {
  return onchange.mock.calls.at(-1)?.[0];
}

function tokenInfo(patch: Partial<TokenInfo_Serialize> = {}): TokenInfo_Serialize {
  return { token_type: 'Bearer', scope: null, expires_at: '2030-01-02T03:04:05Z', has_refresh: false, ...patch };
}

/** Text of a node plus its fields' values, titles, labels and every `datetime` attribute below it. */
function statusText(el: HTMLElement): string {
  const extra = [...el.querySelectorAll<HTMLElement>('[datetime], [title], [aria-label], input')].flatMap((e) => [
    e.getAttribute('datetime') ?? '',
    e.title,
    e.getAttribute('aria-label') ?? '',
    (e as HTMLInputElement).value ?? '',
  ]);
  return [el.textContent ?? '', el.getAttribute('datetime') ?? '', el.title, ...extra].join(' ');
}

afterEach(() => {
  cleanup();
  notify.clear();
  setLang('en');
});

describe('AC-10.a auth-type', () => {
  it('ac10_a_lists_every_type_in_order', async () => {
    await editor({ type: 'inherit' });
    expect([...typeSelect().options].map((o) => o.value)).toEqual(ALL_TYPES);
    expect(typeSelect().value).toBe('inherit');
  });

  it('ac10_a_container_has_no_inherit', async () => {
    await editor({ type: 'none' }, true);
    expect([...typeSelect().options].map((o) => o.value)).toEqual(ALL_TYPES.filter((k) => k !== 'inherit'));
    expect(typeSelect().value).toBe('none');
  });

  it('ac10_a_shows_the_current_type', async () => {
    await editor({ type: 'bearer', token: 'abc' });
    expect(typeSelect().value).toBe('bearer');
    expect(field('token').value).toBe('abc');
  });
});

describe('AC-10.b fields', () => {
  it('ac10_b_choosing_a_type_calls_onchange_with_it', async () => {
    const { onchange } = await editor({ type: 'none' });
    await fireEvent.change(typeSelect(), { target: { value: 'basic' } });
    await waitFor(() => expect(lastChange(onchange)).toMatchObject({ type: 'basic' }));
  });

  it('ac10_b_basic_username_password_onchange', async () => {
    const { onchange, view } = await editor({ type: 'basic', username: '', password: '' });
    await type(field('username'), 'alice');
    await waitFor(() => expect(lastChange(onchange)).toMatchObject({ type: 'basic', username: 'alice' }));
    await view.rerender({ auth: { type: 'basic', username: 'alice', password: '' }, onchange });
    await type(field('password'), 'p@ss');
    await waitFor(() => expect(lastChange(onchange)).toMatchObject({ type: 'basic', username: 'alice', password: 'p@ss' }));
  });

  it('ac10_b_fields_carry_snake_case_data_key', async () => {
    await editor({ type: 'basic', username: 'u', password: 'p' });
    expect(field('username').value).toBe('u');
    expect(field('password').value).toBe('p');
    cleanup();
    await editor({ type: 'api_key', key: 'X-Key', value: 'v', add_to: 'header' });
    expect(field('key').value).toBe('X-Key');
    expect(field('value').value).toBe('v');
    cleanup();
    await editor({ type: 'aws_sigv4', access_key: 'AK', secret_key: 'SK', region: 'eu-west-1', service: 's3', add_to: 'header' });
    expect(field('access_key').value).toBe('AK');
    expect(field('secret_key').value).toBe('SK');
  });

  it('ac10_b_bearer_token_edit_onchange', async () => {
    const { onchange } = await editor({ type: 'bearer', token: '' });
    await type(field('token'), '{{tok}}');
    await waitFor(() => expect(lastChange(onchange)).toMatchObject({ type: 'bearer', token: '{{tok}}' }));
  });

  it('ac10_b_secret_fields_masked_with_overlay', async () => {
    const cases: [Auth, string][] = [
      [{ type: 'basic', username: 'u', password: '{{pw}}' }, 'password'],
      [{ type: 'bearer', token: '{{tok}}' }, 'token'],
      [{ type: 'digest', username: 'u', password: 'p' }, 'password'],
      [{ type: 'aws_sigv4', access_key: 'AK', secret_key: 'SK', region: 'r', service: 's', add_to: 'header' }, 'secret_key'],
      [
        {
          type: 'oauth2',
          grant: 'client_credentials',
          token_url: 'http://127.0.0.1:9/token',
          client_id: 'cid',
          client_secret: 'cs',
          pkce: false,
          client_auth: 'basic',
          add_to: 'header',
          auto_refresh: true,
        },
        'client_secret',
      ],
    ];
    for (const [auth, key] of cases) {
      cleanup();
      await editor(auth);
      const input = field(key);
      expect(input.tagName, `${auth.type}.${key}`).toBe('INPUT');
      expect(input.type, `${auth.type}.${key}`).toBe('password');
      await waitFor(() => expect(overlayOf(input), `${auth.type}.${key} overlay`).toBeDefined());
    }
    cleanup();
    await editor({ type: 'basic', username: 'u', password: 'p' });
    expect(field('username').type).not.toBe('password');
  });

  it('a text field draws what is being typed before it is committed; a secret is never drawn', async () => {
    const { onchange } = await editor({ type: 'basic', username: 'u', password: 'p' });
    const input = field('username');
    input.focus();
    await fireEvent.input(input, { target: { value: 'u{{who}}x' } });
    await waitFor(() => expect(overlayOf(input)?.querySelector('[aria-hidden="true"]')?.textContent).toBe('u{{who}}x'));
    expect(onchange).not.toHaveBeenCalled();
    expect(overlayOf(field('password'))?.classList.contains('draw')).toBe(false);
  });
});

describe('AC-10.c InheritedAuth', () => {
  const FROM_USERS: InheritedAuth_Serialize = {
    auth: { type: 'basic', username: 'u', password: 'p' },
    owner: { kind: 'collection', id: USERS, name: 'Users' },
  };

  async function inherited(answer: InheritedAuth_Serialize) {
    const onopen = vi.fn();
    const InheritedAuth = await component('InheritedAuth');
    mockCommands({ request_inherited_auth: () => answer });
    render(InheritedAuth, { requestId: OWNER, onopen });
    return { onopen, line: await find('auth-inherited') };
  }

  it('ac10_c_text_en_from_request_inherited_auth', async () => {
    const { line } = await inherited(FROM_USERS);
    await waitFor(() => expect(line.textContent).toContain('Using Basic Auth from collection Users'));
    expect(calls('request_inherited_auth').some((c) => arg(c, 'id') === OWNER)).toBe(true);
  });

  it('ac10_c_text_vi_keeps_user_name', async () => {
    setLang('vi');
    const { line } = await inherited(FROM_USERS);
    await waitFor(() => expect(line.textContent).toContain('Users'));
    expect(line.textContent).not.toContain('Using Basic Auth from collection Users');
  });

  it('ac10_c_open_calls_onopen_with_owner', async () => {
    const { onopen } = await inherited(FROM_USERS);
    await fireEvent.click(await find('auth-inherited-open'));
    expect(onopen).toHaveBeenCalledWith(USERS);
  });

  it('ac10_c_no_owner_no_auth', async () => {
    const { line } = await inherited({ auth: { type: 'none' }, owner: null });
    await waitFor(() => expect(line.textContent).toContain('No auth'));
  });
});

describe('AC-10.e OAuth2Panel', () => {
  const FLOW = { flow_id: 'flow-1', authorize_url: 'http://127.0.0.1:9/authorize?x=1', user_code: null, verification_uri: null, interval_secs: null };

  function world(extra: Handlers = {}): Handlers {
    return {
      auth_oauth2_authorize: () => FLOW,
      auth_oauth2_wait: () => tokenInfo(),
      auth_oauth2_cancel: () => null,
      auth_oauth2_token_get: () => null,
      auth_oauth2_token_clear: () => null,
      app_open_link: () => null,
      ...extra,
    };
  }

  async function panel(extra: Handlers = {}) {
    const OAuth2Panel = await component('OAuth2Panel');
    mockCommands(world(extra));
    render(OAuth2Panel, { ownerId: OWNER });
    return find('oauth2-get-token');
  }

  it('ac10_e_get_token_authorize_then_wait', async () => {
    await fireEvent.click(await panel());
    await waitFor(() => expect(calls('auth_oauth2_wait')).toHaveLength(1));
    expect(calls('auth_oauth2_authorize')).toHaveLength(1);
    expect(arg(calls('auth_oauth2_authorize')[0], 'owner_id')).toBe(OWNER);
    expect(arg(calls('auth_oauth2_wait')[0], 'flow_id')).toBe('flow-1');
    const status = await find('oauth2-token-status');
    await waitFor(() => expect(statusText(status)).toContain('2030'));
  });

  it('ac10_e_status_shows_has_refresh', async () => {
    const texts: string[] = [];
    for (const has_refresh of [true, false]) {
      cleanup();
      await fireEvent.click(await panel({ auth_oauth2_wait: () => tokenInfo({ has_refresh }) }));
      const status = await find('oauth2-token-status');
      await waitFor(() => expect(statusText(status)).toContain('2030'));
      texts.push(statusText(status));
    }
    expect(texts[0]).not.toBe(texts[1]);
  });

  it('ac10_e_device_code_dialog_shows_code_and_opens_link', async () => {
    const device = { flow_id: 'flow-d', authorize_url: null, user_code: 'WDJB-MJHT', verification_uri: 'https://example.test/device', interval_secs: 5 };
    await fireEvent.click(await panel({ auth_oauth2_authorize: () => device, auth_oauth2_wait: () => new Promise(() => undefined) }));
    const dlg = await find('oauth2-device-dialog');
    expect((await find('oauth2-device-code', dlg)).textContent).toContain('WDJB-MJHT');
    const shown = [dlg.textContent ?? '', ...[...dlg.querySelectorAll('[href]')].map((a) => a.getAttribute('href') ?? '')].join(' ');
    expect(shown).toContain('https://example.test/device');
    await fireEvent.click(await find('oauth2-device-open', dlg));
    await waitFor(() => expect(calls('app_open_link')).toHaveLength(1));
    expect(arg(calls('app_open_link')[0], 'url')).toBe('https://example.test/device');
  });

  it('ac10_e_listens_to_flow_events_on_this_window', async () => {
    const device = { flow_id: 'flow-d', authorize_url: null, user_code: 'WDJB-MJHT', verification_uri: 'https://example.test/device', interval_secs: 5 };
    await fireEvent.click(await panel({ auth_oauth2_authorize: () => device, auth_oauth2_wait: () => new Promise(() => undefined) }));
    await waitFor(() => expect(calls('auth_oauth2_wait')).toHaveLength(1));
    await waitFor(() => expect(listenerTargets('auth://flow-d').length).toBeGreaterThan(0));
    for (const target of listenerTargets('auth://flow-d')) expect(target.kind).not.toBe('Any');
  });

  it('a token expiring within the day reads as a duration and names the automatic refresh', async () => {
    const soon = new Date(Date.now() + 52 * 60_000 + 10_000).toISOString();
    const OAuth2Panel = await component('OAuth2Panel');
    mockCommands(world({ auth_oauth2_token_get: () => tokenInfo({ expires_at: soon, has_refresh: true }) }));
    render(OAuth2Panel, { ownerId: OWNER, autoRefresh: true });
    const status = await find('oauth2-token-status');
    await waitFor(() => expect(status.textContent).toContain('Expires in 52 min'));
    expect(status.textContent).toContain('refreshes automatically 60 s before');
    cleanup();
    render(OAuth2Panel, { ownerId: OWNER, autoRefresh: false });
    const manual = await find('oauth2-token-status');
    await waitFor(() => expect(manual.textContent).toContain('refresh token kept'));
  });

  it('ac10_e_token_clear', async () => {
    await fireEvent.click(await panel());
    const status = await find('oauth2-token-status');
    await waitFor(() => expect(statusText(status)).toContain('2030'));
    await fireEvent.click(await find('oauth2-token-clear'));
    await waitFor(() => expect(calls('auth_oauth2_token_clear')).toHaveLength(1));
    expect(arg(calls('auth_oauth2_token_clear')[0], 'owner_id')).toBe(OWNER);
  });

  it('ac10_e_error_toast_by_code', async () => {
    const denied = { code: 'auth.oauth2_denied', message: 'denied', detail: {} };
    await fireEvent.click(
      await panel({
        auth_oauth2_wait: () => {
          throw denied;
        },
      }),
    );
    await waitFor(() => expect(get(notify.errors).some((x) => x.error.code === 'auth.oauth2_denied')).toBe(true));
  });

  it('ac10_e_state_mismatch_toast_no_token', async () => {
    const mismatch = { code: 'auth.oauth2_state_mismatch', message: 'state mismatch', detail: {} };
    await fireEvent.click(
      await panel({
        auth_oauth2_wait: () => {
          throw mismatch;
        },
      }),
    );
    await waitFor(() => expect(get(notify.errors).some((x) => x.error.code === 'auth.oauth2_state_mismatch')).toBe(true));
    expect(tCode('auth.oauth2_state_mismatch')).not.toBe('auth.oauth2_state_mismatch');
    const status = one('oauth2-token-status');
    if (status) expect(statusText(status)).not.toContain('2030');
  });
});

describe('AC-10.g strings', () => {
  it('ac10_g_auth_ftl_en_vi_parity', () => {
    const en = keys(en_ftl);
    const vi = keys(vi_ftl);
    expect(en).toContain('auth-inherited-from');
    expect([...vi].sort()).toEqual([...en].sort());
  });

  it('ac10_g_inherited_from_has_type_kind_name', () => {
    expect(t('auth-inherited-from', { type: 'X', kind: 'Y', name: 'Users' })).toBe('Using X from Y Users');
  });
});
