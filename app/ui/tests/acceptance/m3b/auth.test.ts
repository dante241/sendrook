// Auth in the GUI (AC-10.a–g): the request `auth` tab after `params` with every auth type, field edits
// through `request_edit {Auth}`, masked secret fields with the template overlay, the inherited-auth
// line from `request_inherited_auth`, the Auth section of the container config dialog, the OAuth2
// panel (authorize → wait, token status, device code, clear, errors) and the Sent origins `auth` /
// `cookie_jar`. Visual consistency (AC-10.g) is [manual].

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { REQUEST_TABS } from '../../../src/lib/components/editor/request-tabs';
import {
  ID,
  arg,
  byTestId,
  callCount,
  calls,
  defaultRequests,
  ipcLog,
  lastCall,
  one,
  openRequest,
  request,
  requestTab,
  reveal,
  showResponse,
  toast,
  tr,
  type Json,
} from '../harness';
import { find, hasKey, settle, trCode } from '../m2/helpers';
import { dialog, lang, primaryButton, setValue, sentHeader, viewWithSent } from '../m3/helpers';
import {
  authField,
  bootM3b,
  choose,
  configure,
  expectEnKeysInVi,
  expectLocaleParity,
  oauth2,
  overlayOf,
  sections,
  tokenInfo,
  visibleText,
  waitAuthField,
  type M3bOptions,
} from './helpers';

const ALL_TYPES = ['inherit', 'none', 'basic', 'bearer', 'api_key', 'digest', 'oauth2', 'oauth1', 'aws_sigv4', 'jwt'];

function withAuth(auth: Json): Record<string, Json> {
  return {
    ...defaultRequests(),
    [ID.list]: request(ID.list, 'List users', 'GET', 'https://api.x/users', {
      auth,
    }),
  };
}

/** Boots, opens `ID.list` pinned and shows its auth tab; resolves with the `auth-editor`. */
async function authTab(auth: Json = { type: 'inherit' }, opts: M3bOptions = {}): Promise<HTMLElement> {
  await bootM3b({ requests: withAuth(auth), ...opts });
  await openRequest(ID.list, true);
  await requestTab('auth' as never);
  return find('auth-editor');
}

function authType(root: ParentNode): HTMLSelectElement {
  const el = one('auth-type', root);
  if (!el) throw new Error('no auth-type');
  return el as HTMLSelectElement;
}

function optionValues(select: HTMLSelectElement): string[] {
  return Array.from(select.options).map((o) => o.value);
}

function authEdits(): Json[] {
  return (calls('request_edit' as never) as Json[]).filter((c) => c.edit && 'Auth' in c.edit).map((c) => c.edit.Auth);
}

/** Text of a node plus every `datetime` attribute below it (a `<time>` may carry the instant). */
function statusText(el: HTMLElement): string {
  const times = Array.from(el.querySelectorAll('[datetime]')).map((t) => t.getAttribute('datetime') ?? '');
  return [visibleText(el), el.getAttribute('datetime') ?? '', ...times].join(' ');
}

describe('AC-10.a auth tab', () => {
  it('ac10_a_request_tabs_order', async () => {
    expect([...REQUEST_TABS]).toEqual(['params', 'auth', 'headers', 'body', 'scripts', 'settings', 'docs', 'examples']);
    await bootM3b();
    await openRequest(ID.list, true);
    await waitFor(() => expect(one('req-tab-auth')).not.toBeNull());
    const order = Array.from(document.querySelectorAll<HTMLElement>('[data-testid^="req-tab-"]')).map((t) => t.dataset.testid);
    expect(order.indexOf('req-tab-auth')).toBe(order.indexOf('req-tab-params') + 1);
    expect(order.indexOf('req-tab-headers')).toBe(order.indexOf('req-tab-auth') + 1);
  });

  it('ac10_a_auth_tab_lists_every_type', async () => {
    const editor = await authTab();
    expect(optionValues(authType(editor))).toEqual(ALL_TYPES);
    expect(authType(editor).value).toBe('inherit');
  });

  it('ac10_a_collection_dialog_has_no_inherit', async () => {
    await bootM3b({
      configs: {
        [ID.users]: { variables: [], headers: [], auth: { type: 'none' } },
      },
    });
    const dlg = await configure(ID.users);
    await fireEvent.click(await find('item-config-section-auth', dlg));
    const editor = await find('auth-editor', dlg);
    expect(optionValues(authType(editor))).toEqual(ALL_TYPES.filter((t) => t !== 'inherit'));
  });
});

describe('AC-10.b editing fields', () => {
  it('ac10_b_basic_fields_request_edit', async () => {
    const editor = await authTab({ type: 'none' });
    await choose(authType(editor), 'basic');
    await waitFor(() => expect(authEdits().at(-1)).toMatchObject({ type: 'basic' }));
    expect(arg(lastCall('request_edit'), 'id')).toBe(ID.list);
    await setValue(await waitAuthField('username'), 'alice');
    await waitFor(() =>
      expect(authEdits().at(-1)).toMatchObject({
        type: 'basic',
        username: 'alice',
      }),
    );
    await setValue(authField('password'), 'p@ss');
    await waitFor(() =>
      expect(authEdits().at(-1)).toMatchObject({
        type: 'basic',
        username: 'alice',
        password: 'p@ss',
      }),
    );
    expect(callCount('request_send')).toBe(0);
  });

  it('ac10_b_secret_fields_masked_with_overlay', async () => {
    await authTab({ type: 'basic', username: 'u', password: '{{pw}}' });
    const password = await waitAuthField('password');
    expect(password.tagName).toBe('INPUT');
    expect(password.type).toBe('password');
    await waitFor(() => expect(overlayOf(password)).toBeDefined());
    expect(authField('username').type).not.toBe('password');

    await authTab({ type: 'bearer', token: '{{tok}}' });
    const token = await waitAuthField('token');
    expect(token.type).toBe('password');
    await waitFor(() => expect(overlayOf(token)).toBeDefined());
  });
});

describe('AC-10.c inherited auth', () => {
  const FROM_USERS = {
    auth: { type: 'basic', username: 'u', password: 'p' },
    owner: { kind: 'collection', id: ID.users, name: 'Users' },
  };

  it('ac10_c_inherited_text_en', async () => {
    await authTab({ type: 'inherit' }, { inheritedAuth: { [ID.list]: FROM_USERS } });
    const line = await find('auth-inherited');
    await waitFor(() => expect(line.textContent).toContain('Using Basic Auth from collection Users'));
    expect(arg(lastCall('request_inherited_auth'), 'id')).toBe(ID.list);
  });

  it('ac10_c_inherited_text_vi', async () => {
    await authTab({ type: 'inherit' }, { inheritedAuth: { [ID.list]: FROM_USERS }, world: lang('vi') });
    const line = await find('auth-inherited');
    await waitFor(() => expect(line.textContent).toContain('Users'));
    expect(line.textContent).not.toContain('Using Basic Auth from collection Users');
    expect(hasKey('vi', 'auth-inherited-from')).toBe(true);
  });

  it('ac10_c_inherited_open_owner_dialog', async () => {
    await authTab({ type: 'inherit' }, { inheritedAuth: { [ID.list]: FROM_USERS } });
    await fireEvent.click(await find('auth-inherited-open'));
    await dialog('item-config-dialog');
    await waitFor(() => expect(callCount('item_config_get')).toBeGreaterThan(0));
    expect(arg(lastCall('item_config_get'), 'id')).toBe(ID.users);
  });

  it('ac10_c_no_owner_no_auth', async () => {
    await authTab({ type: 'inherit' }, { inheritedAuth: { [ID.list]: { auth: { type: 'none' }, owner: null } } });
    const line = await find('auth-inherited');
    await waitFor(() => expect(line.textContent).toContain('No auth'));
  });
});

describe('AC-10.d container auth section', () => {
  it('ac10_d_item_config_auth_segment_saves', async () => {
    await bootM3b({
      configs: {
        [ID.users]: { variables: [], headers: [], auth: { type: 'none' } },
      },
    });
    const dlg = await configure(ID.users);
    const segment = await find('item-config-section-auth', dlg);
    expect(sections(dlg)).toContain(segment);
    expect(sections(dlg).length).toBe(4);
    await fireEvent.click(segment);
    const editor = await find('auth-editor', dlg);
    await choose(authType(editor), 'bearer');
    await setValue(await waitAuthField('token', dlg), 'abc');
    await settle();
    expect(callCount('item_config_set')).toBe(0);
    await fireEvent.click(primaryButton(dlg));
    await waitFor(() => expect(callCount('item_config_set')).toBe(1));
    const call = lastCall('item_config_set');
    expect(arg(call, 'id')).toBe(ID.users);
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(call.auth).toMatchObject({ type: 'bearer', token: 'abc' });
    expect(callCount('request_edit')).toBe(0);
  });
});

describe('AC-10.e OAuth2 panel', () => {
  async function getToken(extra: Json = {}, opts: M3bOptions = {}): Promise<void> {
    await authTab(oauth2('authorization_code'), { extra, ...opts });
    await fireEvent.click(await find('oauth2-get-token'));
  }

  it('ac10_e_get_token_authorize_then_wait_status', async () => {
    await getToken();
    await waitFor(() => expect(callCount('auth_oauth2_wait')).toBe(1));
    expect(callCount('auth_oauth2_authorize')).toBe(1);
    expect(arg(lastCall('auth_oauth2_authorize'), 'owner_id')).toBe(ID.list);
    expect(arg(lastCall('auth_oauth2_wait'), 'flow_id')).toBe('flow-1');
    expect(ipcLog.indexOf('auth_oauth2_authorize')).toBeLessThan(ipcLog.indexOf('auth_oauth2_wait'));
    const status = await find('oauth2-token-status');
    await waitFor(() => expect(statusText(status)).toContain('2030'));
  });

  it('ac10_e_status_shows_refresh', async () => {
    const texts: string[] = [];
    for (const has_refresh of [true, false]) {
      await getToken({ auth_oauth2_wait: () => tokenInfo({ has_refresh }) });
      const status = await find('oauth2-token-status');
      await waitFor(() => expect(statusText(status)).toContain('2030'));
      texts.push(statusText(status));
    }
    expect(texts[0]).not.toBe(texts[1]);
  });

  it('ac10_e_device_code_dialog', async () => {
    await getToken(
      {
        auth_oauth2_authorize: () => ({
          flow_id: 'flow-d',
          authorize_url: null,
          user_code: 'WDJB-MJHT',
          verification_uri: 'https://example.test/device',
          interval_secs: 5,
        }),
        auth_oauth2_wait: () => new Promise(() => undefined),
      },
      {},
    );
    const dlg = await dialog('oauth2-device-dialog');
    expect((await find('oauth2-device-code', dlg)).textContent).toContain('WDJB-MJHT');
    await fireEvent.click(await find('oauth2-device-open', dlg));
    await waitFor(() => expect(callCount('app_open_link')).toBe(1));
    expect(lastCall('app_open_link').url).toBe('https://example.test/device');
  });

  it('ac10_e_token_clear', async () => {
    await getToken({}, { tokens: { [ID.list]: tokenInfo() } });
    await waitFor(() => expect(callCount('auth_oauth2_wait')).toBe(1));
    await fireEvent.click(await find('oauth2-token-clear'));
    await waitFor(() => expect(callCount('auth_oauth2_token_clear')).toBe(1));
    expect(arg(lastCall('auth_oauth2_token_clear'), 'owner_id')).toBe(ID.list);
  });

  it('ac10_e_error_toast', async () => {
    await getToken({
      auth_oauth2_wait: () => {
        throw {
          code: 'auth.oauth2_denied',
          message: 'auth.oauth2_denied message',
          detail: {},
        };
      },
    });
    const t = await toast('auth.oauth2_denied');
    expect(trCode('en', 'auth.oauth2_denied')).not.toBe('auth.oauth2_denied');
    expect(t.textContent).toContain(trCode('en', 'auth.oauth2_denied'));
  });
});

describe('AC-10.e OAuth2 token of a container', () => {
  it('ac10_e_inherited_oauth2_authorizes_container_owner', async () => {
    const inheritedAuth = {
      [ID.list]: { auth: oauth2('device_code'), owner: { kind: 'collection', id: ID.users, name: 'Users' } },
    };
    await authTab({ type: 'inherit' }, { inheritedAuth });
    await fireEvent.click(await find('oauth2-get-token'));
    await waitFor(() => expect(callCount('auth_oauth2_authorize')).toBe(1));
    expect(arg(lastCall('auth_oauth2_authorize'), 'owner_id')).toBe(ID.users);
  });

  it('ac10_e_container_dialog_oauth2_authorizes_container', async () => {
    await bootM3b({ configs: { [ID.users]: { variables: [], headers: [], auth: oauth2('authorization_code') } } });
    const dlg = await configure(ID.users);
    await fireEvent.click(await find('item-config-section-auth', dlg));
    await fireEvent.click(await find('oauth2-get-token', dlg));
    await waitFor(() => expect(callCount('auth_oauth2_authorize')).toBe(1));
    expect(arg(lastCall('auth_oauth2_authorize'), 'owner_id')).toBe(ID.users);
  });

  async function containerAuth(auth: Json): Promise<HTMLElement> {
    await bootM3b({ configs: { [ID.users]: { variables: [], headers: [], auth } } });
    const dlg = await configure(ID.users);
    await fireEvent.click(await find('item-config-section-auth', dlg));
    return dlg;
  }

  async function expectSaveFirst(dlg: HTMLElement): Promise<void> {
    const hint = await find('item-config-oauth2-save-first', dlg);
    expect(hint.textContent).toBe(tr('en', 'config-auth-oauth2-save-first'));
    expect(one('oauth2-get-token', dlg)).toBeNull();
  }

  it('ac10_e_container_dialog_unsaved_oauth2_asks_to_save_first', async () => {
    const dlg = await containerAuth({ type: 'none' });
    await choose(authType(await find('auth-editor', dlg)), 'oauth2');
    await expectSaveFirst(dlg);
    await settle();
    expect(callCount('auth_oauth2_authorize')).toBe(0);
  });

  it('ac10_e_container_dialog_edited_oauth2_panel_after_save', async () => {
    let dlg = await containerAuth(oauth2('authorization_code'));
    await find('oauth2-get-token', dlg);
    await setValue(await waitAuthField('client_id', dlg), 'cid-2');
    await expectSaveFirst(dlg);
    await fireEvent.click(primaryButton(dlg));
    await waitFor(() => expect(callCount('item_config_set')).toBe(1));
    await waitFor(() => expect(one('item-config-dialog')).toBeNull());
    dlg = await configure(ID.users);
    await fireEvent.click(await find('item-config-section-auth', dlg));
    await fireEvent.click(await find('oauth2-get-token', dlg));
    await waitFor(() => expect(callCount('auth_oauth2_authorize')).toBe(1));
    expect(arg(lastCall('auth_oauth2_authorize'), 'owner_id')).toBe(ID.users);
    expect(one('item-config-oauth2-save-first', dlg)).toBeNull();
  });
});

describe('AC-10.f Sent origins', () => {
  const HEADERS = [
    sentHeader('Authorization', 'Basic dTpw', {
      kind: 'auth',
      id: ID.users,
      name: 'Users',
    }),
    sentHeader('Cookie', 'sid=1', { kind: 'cookie_jar', id: null, name: null }),
  ];

  async function origins(patch: Json = {}): Promise<string[]> {
    await bootM3b({ world: patch });
    await showResponse(ID.login, viewWithSent(HEADERS));
    await reveal('sent-url');
    const rows = await waitFor(() => {
      const r = byTestId('sent-header-row');
      if (r.length !== HEADERS.length) throw new Error(`${r.length} sent rows`);
      return r;
    });
    return rows.map((r) => (one('sent-header-origin', r)?.textContent ?? '').trim());
  }

  it('ac10_f_sent_origin_auth_and_cookie_jar_en', async () => {
    expect(await origins()).toEqual(['Auth · Users', 'Cookie jar']);
    expect(tr('en', 'sent-origin-auth', { name: 'Users' })).toBe('Auth · Users');
    expect(tr('en', 'sent-origin-cookie-jar')).toBe('Cookie jar');
  });

  it('ac10_f_sent_origin_vi', async () => {
    expect(hasKey('vi', 'sent-origin-auth')).toBe(true);
    expect(hasKey('vi', 'sent-origin-cookie-jar')).toBe(true);
    expect(await origins(lang('vi'))).toEqual([tr('vi', 'sent-origin-auth', { name: 'Users' }), tr('vi', 'sent-origin-cookie-jar')]);
  });
});

describe('AC-10.g strings', () => {
  it('ac10_g_auth_strings_en_vi', () => {
    expectLocaleParity('auth.ftl');
    expectEnKeysInVi('editor.ftl');
    expectEnKeysInVi('sent.ftl');
    for (const key of ['sent-origin-auth', 'sent-origin-cookie-jar', 'auth-inherited-from']) {
      expect(hasKey('en', key), key).toBe(true);
      expect(hasKey('vi', key), key).toBe(true);
    }
  });
});
