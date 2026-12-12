// The Environments view (AC-25, AC-09.b, AC-10.d): colour dots and the active mark in the list, Use This
// Environment, the colour pop-up, delete without asking + Undo (with the Trash warning), and secret
// values never shown. Driven through `data-testid` and the mocked IPC.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang, t, tCode } from '../../i18n';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { EnvironmentSnapshot } from '../../bindings';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { env } from '../../stores/env';
import { notify } from '../../stores/notify';
import EnvironmentsView from './EnvironmentsView.test.svelte';
import { envFilter } from './env-view';

type Json = any;

const DEV = '01HXENVM4R000000000000000E1';
const PROD = '01HXENVM4R000000000000000E2';
const UNDO = 42;

const byTestId = (id: string, root: ParentNode = document) =>
  Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const settle = (ms = 30) => new Promise((r) => setTimeout(r, ms));
const count = (cmd: string) => calls(cmd as Json).length;
const last = (cmd: string): Json => calls(cmd as Json).at(-1);

function snapshot(): EnvironmentSnapshot {
  return {
    environments: [
      { id: DEV, name: 'Dev', variables: [{ key: 'baseUrl', value: 'http://localhost', enabled: true }] },
      {
        id: PROD,
        name: 'Production',
        color: 'red',
        variables: [
          { key: 'baseUrl', value: 'https://api', enabled: true },
          { key: 'token', value: '', enabled: true, secret: true },
        ],
      },
    ],
    globals: [{ key: 'host', value: 'api.x', enabled: true }],
    active: PROD,
    revision: 5,
  } as EnvironmentSnapshot;
}

let snap: EnvironmentSnapshot;

function engine(handlers: Record<string, (a: Json) => unknown> = {}) {
  const bump = (patch: Partial<EnvironmentSnapshot>) => (snap = { ...snap, ...patch, revision: snap.revision + 1 } as EnvironmentSnapshot);
  mockCommands({
    env_list: () => snap,
    env_select: (a: Json) => bump({ active: a.id }),
    env_save: (a: Json) => bump({ environments: snap.environments.map((e) => (e.id === a.environment.id ? a.environment : e)) as Json }),
    env_delete: (a: Json) => ({ snapshot: bump({ environments: snap.environments.filter((e) => e.id !== a.id) as Json }), undo: UNDO, warnings: [] }),
    env_restore: () => bump({ environments: snapshot().environments as Json }),
    vars_context: () => ({ request_id: '', revision: snap.revision, variables: [], requests: [], issues: [] }),
    ...handlers,
  } as Json);
}

async function view(): Promise<HTMLElement> {
  await env.load();
  render(EnvironmentsView, { props: { onclose: () => {} } });
  const root = await waitFor(() => byTestId('environments-window')[0] ?? Promise.reject(new Error('no view')));
  await waitFor(() => expect(byTestId('env-list-item', root)).toHaveLength(2));
  return root;
}

const item = (name: string) => byTestId('env-list-item').find((i) => (i.textContent ?? '').includes(name))!;

async function choose(name: string) {
  await fireEvent.click(item(name));
  await waitFor(() => expect(item(name).getAttribute('aria-current')).toBe('true'));
}

const colorSelect = () => byTestId('env-color')[0] as HTMLSelectElement;

beforeEach(() => {
  setLang('en');
  notify.clear();
  snap = snapshot();
  engine();
});

afterEach(() => {
  cleanup();
  notify.clear();
});

describe('environments list', () => {
  it('each environment shows its colour dot and data-env-color; no colour is a gray dot', async () => {
    await view();
    expect(item('Production').dataset.envColor).toBe('red');
    expect(item('Production').querySelector('.dotc')!.classList.contains('env-red')).toBe(true);
    expect(item('Dev').hasAttribute('data-env-color')).toBe(false);
    expect(item('Dev').querySelector('.dotc')!.classList.contains('env-gray')).toBe(true);
  });

  it('the active mark sits only on the active environment and follows env_select', async () => {
    await view();
    expect(byTestId('env-active')).toHaveLength(1);
    expect(item('Production').contains(byTestId('env-active')[0])).toBe(true);
    expect(byTestId('env-active')[0].getAttribute('aria-label')).toBe(t('env-active'));
    await choose('Dev');
    await fireEvent.click(byTestId('env-use')[0]);
    await waitFor(() => expect(item('Dev').contains(byTestId('env-active')[0] ?? null)).toBe(true));
    expect(byTestId('env-active')).toHaveLength(1);
  });

  it('Globals has no colour, use or colour controls', async () => {
    const root = await view();
    expect(byTestId('env-globals', root)[0].getAttribute('aria-current')).toBe('true');
    expect(byTestId('env-use', root)).toHaveLength(0);
    expect(byTestId('env-color', root)).toHaveLength(0);
    expect(byTestId('env-delete', root)).toHaveLength(0);
  });
});

describe('Use This Environment', () => {
  it('env-use sends env_select with the chosen id once', async () => {
    await view();
    await choose('Dev');
    const use = byTestId('env-use')[0] as HTMLButtonElement;
    expect(use.textContent?.trim()).toBe('Use This Environment');
    await fireEvent.click(use);
    await waitFor(() => expect(count('env_select')).toBe(1));
    expect(last('env_select').id).toBe(DEV);
  });

  it('on the active environment it reads In Use and is disabled', async () => {
    await view();
    await choose('Production');
    const use = byTestId('env-use')[0] as HTMLButtonElement;
    expect(use.disabled).toBe(true);
    expect(use.textContent?.trim()).toBe('In Use');
  });
});

describe('colour pop-up', () => {
  it('offers None, Green, Amber, Red and shows the current colour', async () => {
    await view();
    await choose('Production');
    const select = colorSelect();
    expect(Array.from(select.options).map((o) => [o.value, o.textContent?.trim()])).toEqual([
      ['', 'None'],
      ['green', 'Green'],
      ['amber', 'Amber'],
      ['red', 'Red'],
    ]);
    expect(select.value).toBe('red');
    expect(select.getAttribute('aria-label')).toBe('Color');
  });

  it('choosing Red saves the environment with color red, same id, name and variables', async () => {
    await view();
    await choose('Dev');
    expect(colorSelect().value).toBe('');
    await fireEvent.change(colorSelect(), { target: { value: 'red' } });
    await waitFor(() => expect(count('env_save')).toBe(1));
    const call = last('env_save');
    expect(call.expectedRevision ?? call.expected_revision).toBe(5);
    expect(call.environment).toMatchObject({ id: DEV, name: 'Dev', color: 'red' });
    expect(call.environment.variables).toEqual([expect.objectContaining({ key: 'baseUrl', value: 'http://localhost' })]);
    await waitFor(() => expect(item('Dev').dataset.envColor).toBe('red'));
  });

  it('choosing None saves color null', async () => {
    await view();
    await choose('Production');
    await fireEvent.change(colorSelect(), { target: { value: '' } });
    await waitFor(() => expect(count('env_save')).toBe(1));
    expect(last('env_save').environment.color).toBeNull();
  });

  it('vi labels come from the vi messages', async () => {
    setLang('vi');
    await view();
    await choose('Dev');
    expect(Array.from(colorSelect().options).map((o) => o.textContent?.trim())).toEqual(['Không màu', 'Xanh lá', 'Vàng', 'Đỏ']);
    expect(byTestId('env-use')[0].textContent?.trim()).toBe('Dùng environment này');
  });
});

describe('sidebar add and remove', () => {
  afterEach(() => setMenuBackend(null));

  it("an environment's context menu deletes that environment, not the one on display", async () => {
    let opened: MenuEntry[] = [];
    setMenuBackend(async (items) => void (opened = items));
    await view();
    await choose('Production');
    await fireEvent.contextMenu(item('Dev'));
    await waitFor(() => expect(opened.length).toBeGreaterThan(0));
    const remove = opened.find((e): e is Extract<MenuEntry, { action: unknown }> => 'action' in e && e.id === 'env-remove');
    expect(remove?.label).toBe(t('env-remove'));
    await remove!.action();
    await waitFor(() => expect(count('env_delete')).toBe(1));
    expect(last('env_delete')).toMatchObject({ id: DEV });
    await waitFor(() => expect(item('Dev')).toBeUndefined());
    expect(item('Production').getAttribute('aria-current')).toBe('true');
  });

  it('Delete on a focused environment row deletes it', async () => {
    await view();
    await fireEvent.keyDown(item('Dev'), { key: 'Delete' });
    await waitFor(() => expect(count('env_delete')).toBe(1));
    expect(last('env_delete')).toMatchObject({ id: DEV });
  });

  it('with only the globals, a hint offers a new environment that opens the name field', async () => {
    snap = { ...snapshot(), environments: [], active: null } as EnvironmentSnapshot;
    await env.load();
    render(EnvironmentsView, { props: { onclose: () => {} } });
    const hint = await waitFor(() => byTestId('env-empty-hint')[0] ?? Promise.reject(new Error('no hint')));
    await fireEvent.click(byTestId('env-empty-add')[0]);
    await waitFor(() => expect(byTestId('env-list')[0].querySelector(`input[aria-label="${t('env-name-label')}"]`)).not.toBeNull());
    expect(hint.isConnected).toBe(false);
  });
});

describe('delete without asking + Undo', () => {
  it('env-delete calls env_delete once, no dialog, status message names it, Undo calls env_restore once and reselects it', async () => {
    await view();
    await choose('Production');
    await fireEvent.click(byTestId('env-delete')[0]);
    await waitFor(() => expect(count('env_delete')).toBe(1));
    expect(last('env_delete')).toMatchObject({ id: PROD, expectedRevision: 5 });
    expect(document.querySelectorAll('[role="dialog"], [role="alertdialog"], dialog[open]')).toHaveLength(0);
    await waitFor(() => expect(item('Production')).toBeUndefined());
    expect(byTestId('env-globals')[0].getAttribute('aria-current')).toBe('true');
    expect(get(notify.current)).toMatchObject({ key: 'notify-env-deleted', args: { name: 'Production' } });
    expect(notify.undoLatest()).toBe(true);
    await waitFor(() => expect(count('env_restore')).toBe(1));
    expect(last('env_restore').undo).toBe(UNDO);
    await waitFor(() => expect(item('Production')?.getAttribute('aria-current')).toBe('true'));
    await settle();
    expect(count('env_restore')).toBe(1);
  });

  it('a Trash warning adds the translated sentence and keeps Undo', async () => {
    const warning = { code: 'workspace.trash_unavailable', args: { target: 'environment' }, severity: 'warning' };
    engine({
      env_delete: () => ({ snapshot: { ...snap, environments: [snap.environments[0]], revision: 6 }, undo: UNDO, warnings: [warning] }),
    });
    await view();
    await choose('Production');
    await fireEvent.click(byTestId('env-delete')[0]);
    await waitFor(() => expect(get(notify.current)?.key).toBe('env-deleted-warned'));
    const entry = get(notify.current)!;
    expect(entry.args).toEqual({
      deleted: t('notify-env-deleted', { name: 'Production' }),
      warning: tCode('workspace.trash_unavailable', { target: 'environment' }),
    });
    expect(t(entry.key, entry.args)).toContain('Production');
    expect(entry.warnings).toEqual([warning]);
    expect(notify.canUndo()).toBe(true);
  });
});

describe('secret values', () => {
  it('a secret variable shows an empty or masked value and never calls secret_reveal', async () => {
    await view();
    await choose('Production');
    const row = await waitFor(() => byTestId('kv-row').find((r) => r.dataset.key === 'token') ?? Promise.reject(new Error('no token row')));
    const value = row.querySelector<HTMLInputElement>('input[data-field="value"]');
    if (value) expect(value.value === '' || value.type === 'password').toBe(true);
    await settle(80);
    expect(count('secret_reveal')).toBe(0);
  });
});

describe('environment tools', () => {
  const row = (key: string) =>
    waitFor(() => byTestId('kv-row').find((r) => r.dataset.key === key) ?? Promise.reject(new Error(`no row ${key}`)));

  it('Duplicate copies the chosen environment once and shows the copy', async () => {
    const COPY = '01HXENVM4R000000000000000E3';
    engine({
      env_duplicate: (a: Json) => {
        const copy = { ...snap.environments.find((e) => e.id === a.id)!, id: COPY, name: 'Dev copy' };
        snap = { ...snap, environments: [...snap.environments, copy] as Json, revision: snap.revision + 1 };
        return copy;
      },
    });
    await view();
    await choose('Dev');
    await fireEvent.click(byTestId('env-duplicate')[0]);
    await waitFor(() => expect(item('Dev copy')?.getAttribute('aria-current')).toBe('true'));
    expect(calls('env_duplicate' as Json)).toEqual([{ id: DEV }]);
  });

  it('the card of a picked variable counts the requests using that variable', async () => {
    engine({ env_usage: (a: Json) => (a.name === 'baseUrl' ? 3 : 0) });
    await view();
    await choose('Dev');
    await fireEvent.click(await row('baseUrl'));
    await waitFor(() => expect(byTestId('env-used-by')[0]?.textContent).toContain(t('env-used-count', { count: 3 })));
    expect(last('env_usage')).toEqual({ id: DEV, name: 'baseUrl' });
  });

  it('a local value is set and cleared through env_set_local, never saved in the environment', async () => {
    engine({
      env_set_local: (a: Json) => {
        const values = a.value === null ? {} : { [a.name]: a.value };
        snap = { ...snap, local: { [a.envId ?? a.env_id]: values } } as Json;
        return snap;
      },
    });
    await view();
    await choose('Dev');
    const input = (await row('baseUrl')).querySelector<HTMLInputElement>('input[data-field="local"]')!;
    await fireEvent.change(input, { target: { value: 'http://mine' } });
    await waitFor(() => expect(count('env_set_local')).toBe(1));
    expect(last('env_set_local')).toMatchObject({ name: 'baseUrl', value: 'http://mine' });
    await waitFor(() => expect((input as HTMLInputElement).value).toBe('http://mine'));
    await fireEvent.change(input, { target: { value: '' } });
    await waitFor(() => expect(count('env_set_local')).toBe(2));
    expect(last('env_set_local').value).toBeNull();
    expect(count('env_save')).toBe(0);
  });

  it('a secret row has no local value field', async () => {
    await view();
    await choose('Production');
    expect((await row('token')).querySelector('input[data-field="local"]')).toBeNull();
  });

  it('YAML shows the text of the environment file; the globals have no view switch', async () => {
    engine({ env_yaml: (a: Json) => (a.id === DEV ? 'name: Dev\nvariables: []\n' : '') });
    await view();
    expect(byTestId('env-view')).toHaveLength(0);
    await choose('Dev');
    await fireEvent.click(byTestId('env-view-yaml')[0]);
    await waitFor(() => expect(byTestId('env-yaml')[0]?.textContent).toBe('name: Dev\nvariables: []\n'));
    expect(byTestId('kv-table')).toHaveLength(0);
  });

  it('other sources list the workspace .env and the OS environment read-only', async () => {
    engine({ env_sources: () => ({ dotenv: { BASE_URL: 'http://local' }, os: { HOME: '/Users/me' } }) });
    await view();
    const source = (name: string) => byTestId('env-source').find((s) => s.dataset.source === name)!;
    await fireEvent.click(source('dotenv'));
    const table = await waitFor(() => byTestId('env-source-table')[0] ?? Promise.reject(new Error('no table')));
    expect(table.textContent).toContain('BASE_URL');
    expect(table.textContent).toContain('http://local');
    expect(table.querySelector('input')).toBeNull();
    await fireEvent.click(source('os'));
    await waitFor(() => expect(byTestId('env-source-table')[0]?.textContent).toContain('/Users/me'));
    expect(count('env_sources')).toBe(1);
  });

  it('a source value named like a credential stays masked until shown, and the filter skips it', async () => {
    const dotenv = { API_KEY: 'k1', DB_PASSWORD: 'p1', GH_TOKEN: 't1', MY_SECRET: 's1', AUTH_HEADER: 'a1', AWS_CREDENTIALS: 'c1', PASSPHRASE: 'x1' };
    engine({ env_sources: () => ({ dotenv: { ...dotenv, HOME_DIR: '/home' }, os: {} }) });
    await view();
    await fireEvent.click(byTestId('env-source').find((s) => s.dataset.source === 'dotenv')!);
    const table = await waitFor(() => byTestId('env-source-table')[0] ?? Promise.reject(new Error('no table')));
    for (const value of Object.values(dotenv)) expect(table.textContent).not.toContain(value);
    expect(table.textContent).toContain('/home');
    expect(byTestId('env-source-value').map((v) => v.textContent)).toEqual(Array(7).fill('••••'));
    const reveal = () => byTestId('env-source-reveal')[0]!;
    expect(reveal().getAttribute('aria-label')).toBe('Show the value of API_KEY');
    await fireEvent.click(reveal());
    await waitFor(() => expect(byTestId('env-source-value')[0]?.textContent).toBe('k1'));
    expect(table.textContent).not.toContain('p1');
    await fireEvent.click(reveal());
    await waitFor(() => expect(byTestId('env-source-value')[0]?.textContent).toBe('••••'));
    envFilter.set('k1');
    await waitFor(() => expect(byTestId('env-source-empty')).toHaveLength(1));
    envFilter.set('');
  });

  it('the sidebar filter narrows the variables by name or value', async () => {
    await view();
    await choose('Production');
    await row('token');
    envFilter.set('api');
    await waitFor(() => expect(byTestId('kv-row').map((r) => r.dataset.key)).toEqual(['baseUrl']));
    envFilter.set('');
    await waitFor(() => expect(byTestId('kv-row')).toHaveLength(2));
  });
});
