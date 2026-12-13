// Auth of a collection or folder in `ItemConfigDialog` (AC-10.d, with AC-10.a/AC-10.g): a third
// Segmented option `item-config-section-auth` beside Variables and Headers shows the container
// `auth-editor` (a collection has no Inherit) and Save sends it in the one
// `item_config_set {id, variables, headers, auth, expectedRevision}`.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { Auth_Serialize, ItemConfig_Serialize, WorkspaceTree_Serialize } from '../../bindings';
import type { CommandName } from '../../ipc';
import { notify } from '../../stores/notify';
import { workspace } from '../../stores/workspace';
import ItemConfigDialog from './ItemConfigDialog.svelte';

const COLLECTION = '01HXCONFA00000000000000C1';
const FOLDER = '01HXCONFA00000000000000F1';

const TREE: WorkspaceTree_Serialize = {
  root: '/w',
  name: 'Auth WS',
  read_only: false,
  nodes: [
    {
      id: COLLECTION,
      kind: 'Collection',
      name: 'Users',
      method: null,
      url: null,
      request_kind: null,
      children: [{ id: FOLDER, kind: 'Folder', name: 'Admin', method: null, url: null, request_kind: null, children: [] }],
    },
  ],
};

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

function config(id: string, auth: Auth_Serialize, revision = 7): ItemConfig_Serialize {
  return {
    id,
    variables: [{ key: 'team', value: 'core' }],
    headers: [{ key: 'X-Team', value: 'core' }],
    auth,
    revision,
  };
}

function engine(id: string, auth: Auth_Serialize, over: Handlers = {}): Handlers {
  return {
    item_config_get: () => config(id, auth),
    item_config_set: (a: { auth: Auth_Serialize }) => config(id, a.auth, 8),
    ...over,
  };
}

function byTestId(id: string, root: ParentNode = document): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
}

async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = byTestId(id, root)[0];
    expect(el, id).toBeDefined();
    return el;
  });
}

/** Argument `snake` of a logged call, whichever case the IPC layer used. */
function arg(call: unknown, snake: string): unknown {
  const a = call as Record<string, unknown>;
  const camel = snake.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
  return a[snake] ?? a[camel];
}

async function mount(id: string, handlers: Handlers): Promise<HTMLElement> {
  cleanup();
  notify.clear();
  mockCommands(handlers);
  workspace.adopt(TREE);
  render(ItemConfigDialog, { id, onclose: () => {} });
  const dlg = await find('item-config-dialog');
  await waitFor(() => expect(calls('item_config_get').length).toBeGreaterThan(0));
  return dlg;
}

async function openAuth(dlg: HTMLElement): Promise<HTMLElement> {
  await fireEvent.click(await find('item-config-section-auth', dlg));
  return find('auth-editor', dlg);
}

function authType(editor: HTMLElement): HTMLSelectElement {
  const select = byTestId('auth-type', editor)[0] as HTMLSelectElement | undefined;
  expect(select, 'auth-type').toBeDefined();
  return select!;
}

function authInput(root: ParentNode, key: string): HTMLInputElement {
  const field = byTestId('auth-field', root).find((f) => f.dataset.key === key);
  expect(field, `auth-field ${key}`).toBeDefined();
  const control = field!.matches('input') ? field! : field!.querySelector('input');
  expect(control, `auth-field ${key} input`).not.toBeNull();
  return control as HTMLInputElement;
}

async function choose(select: HTMLSelectElement, value: string) {
  select.value = value;
  await fireEvent.change(select, { target: { value } });
}

async function setValue(el: HTMLInputElement, value: string) {
  el.focus();
  await fireEvent.input(el, { target: { value } });
  await fireEvent.change(el, { target: { value } });
  await fireEvent.blur(el);
}

/** The confirming button: outside the switch and the editor, not close/cancel; `.primary`/submit first. */
function saveButton(dlg: HTMLElement): HTMLButtonElement {
  const buttons = [...dlg.querySelectorAll<HTMLButtonElement>('button')].filter(
    (b) =>
      !b.disabled &&
      !b.closest('[data-testid="auth-editor"], [data-testid="kv-table"]') &&
      !b.closest('.segmented, [role="group"], [role="radiogroup"], [role="tablist"]') &&
      !/cancel|close/i.test(`${b.dataset.testid ?? ''} ${b.className}`),
  );
  const primary = buttons.filter((b) => b.classList.contains('primary') || b.type === 'submit');
  const pick = primary.at(-1) ?? buttons.at(-1);
  expect(pick, 'save button').toBeDefined();
  return pick!;
}

const ftl = import.meta.glob('../../../../../../locales/*/config.ftl', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;
function keys(language: string): string[] {
  const text = Object.entries(ftl).find(([path]) => path.split('/').at(-2) === language)?.[1] ?? '';
  return [...text.matchAll(/^([a-z][a-z0-9-]*)\s*=/gm)].map((m) => m[1]).sort();
}

afterEach(() => {
  cleanup();
  notify.clear();
  workspace.reset();
});

describe('AC-10.d item config auth segment', () => {
  it('ac10_d_auth_segment_sits_with_variables_and_headers', async () => {
    const dlg = await mount(COLLECTION, engine(COLLECTION, { type: 'none' }));
    const auth = await find('item-config-section-auth', dlg);
    const group = auth.closest('[role="group"], .segmented, [role="tablist"], [role="radiogroup"]');
    expect(group, 'auth is an option of the dialog switch').not.toBeNull();
    expect(group!.querySelectorAll('button, [role="tab"], [role="radio"]').length).toBe(4);
  });

  it('ac10_d_auth_segment_shows_loaded_auth_in_auth_editor', async () => {
    const dlg = await mount(COLLECTION, engine(COLLECTION, { type: 'basic', username: 'alice', password: 'pw' }));
    const editor = await openAuth(dlg);
    await waitFor(() => expect(authType(editor).value).toBe('basic'));
    expect(authInput(editor, 'username').value).toBe('alice');
  });

  it('ac10_d_save_sends_auth_and_expected_revision_once', async () => {
    const dlg = await mount(COLLECTION, engine(COLLECTION, { type: 'none' }));
    const editor = await openAuth(dlg);
    await choose(authType(editor), 'bearer');
    await setValue(await waitFor(() => authInput(editor, 'token')), 'abc');
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('item_config_set')).toHaveLength(0);
    await fireEvent.click(saveButton(dlg));
    await waitFor(() => expect(calls('item_config_set')).toHaveLength(1));
    await new Promise((r) => setTimeout(r, 50));
    expect(calls('item_config_set')).toHaveLength(1);
    const call = calls('item_config_set')[0] as Record<string, unknown>;
    expect(arg(call, 'id')).toBe(COLLECTION);
    expect(arg(call, 'expected_revision')).toBe(7);
    expect(call.auth).toMatchObject({ type: 'bearer', token: 'abc' });
    expect(call.variables).toEqual([expect.objectContaining({ key: 'team', value: 'core' })]);
    expect(call.headers).toEqual([expect.objectContaining({ key: 'X-Team', value: 'core' })]);
  });

  it('ac10_d_save_without_touching_auth_sends_loaded_auth', async () => {
    const auth: Auth_Serialize = { type: 'basic', username: 'alice', password: 'pw' };
    const dlg = await mount(FOLDER, engine(FOLDER, auth));
    await waitFor(() => expect(saveButton(dlg).disabled).toBe(false));
    await fireEvent.click(saveButton(dlg));
    await waitFor(() => expect(calls('item_config_set')).toHaveLength(1));
    const call = calls('item_config_set')[0] as Record<string, unknown>;
    expect(arg(call, 'id')).toBe(FOLDER);
    expect(call.auth).toMatchObject(auth);
  });
});

describe('AC-10.a container auth types', () => {
  it('ac10_a_collection_auth_has_no_inherit', async () => {
    const dlg = await mount(COLLECTION, engine(COLLECTION, { type: 'none' }));
    const editor = await openAuth(dlg);
    const values = [...authType(editor).options].map((o) => o.value);
    expect(values).not.toContain('inherit');
    expect(values).toEqual(expect.arrayContaining(['none', 'basic', 'bearer', 'api_key', 'digest', 'oauth2', 'aws_sigv4', 'jwt', 'oauth1']));
  });
});

describe('AC-10.g strings', () => {
  it('ac10_g_config_strings_exist_in_en_and_vi', () => {
    const en = keys('en');
    expect(en.length).toBeGreaterThan(0);
    expect(keys('vi')).toEqual(en);
  });
});
