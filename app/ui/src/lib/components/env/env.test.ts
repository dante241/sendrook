// Environment UI (AC-04.b selector, AC-04.c switch dialog, AC-04.d manage dialog, AC-04.e stale revision,
// AC-04.f strings): `EnvSelector`, `EnvSwitchDialog` and `ManageEnvironments` over the `env` store,
// driven through the DOM (`data-testid`, ARIA) and the mocked IPC.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang, tCode } from '../../i18n';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import type { EnvironmentSnapshot, Variable } from '../../bindings';
import { notify } from '../../stores/notify';
import ErrorCard from '../../ui/ErrorCard.svelte';
import type * as EnvModule from '../../stores/env';
import type * as SelectorModule from './EnvSelector.svelte';
import type * as SwitchModule from './EnvSwitchDialog.svelte';
import type * as ManageModule from './ManageEnvironments.svelte';
import { boot, bootWorkspace, userSettings } from '../../../../tests/acceptance/harness';
import { activate, openPalette, paletteInput, query, waitOption } from '../../../../tests/acceptance/m2/helpers';
import { dialog, envWorld, lang } from '../../../../tests/acceptance/m3/helpers';

type Json = any;

// Loaded by glob: a missing module fails each test's assertions instead of the whole file's import.
const first = <T>(mods: Record<string, T>): T | undefined => Object.values(mods)[0];
const store = first(import.meta.glob<typeof EnvModule>('../../stores/env.ts', { eager: true }));
const Selector = first(import.meta.glob<typeof SelectorModule>('./EnvSelector.svelte', { eager: true }));
const Switch = first(import.meta.glob<typeof SwitchModule>('./EnvSwitchDialog.svelte', { eager: true }));
const Manage = first(import.meta.glob<typeof ManageModule>('./ManageEnvironments.svelte', { eager: true }));

const locales = import.meta.glob('../../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const ENV = {
  dev: '01HXENVUI0000000000000000E1',
  prod: '01HXENVUI0000000000000000E2',
  test: '01HXENVUI0000000000000000E3',
  alpha: '01HXENVUI0000000000000000E4',
} as const;

const NAMES = ['Prod', 'dev', 'Môi trường thử', 'Alpha'];

const settle = (ms = 20) => new Promise((r) => setTimeout(r, ms));
const byTestId = (id: string, root: ParentNode = document) =>
  Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const one = (id: string, root: ParentNode = document) => byTestId(id, root)[0] ?? null;

async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id, root);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

/** `name` argument of a command call, whether sent camelCase or snake_case. */
function arg(call: Json, snake: string): unknown {
  const camel = snake.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());
  return camel in call ? call[camel] : call[snake];
}

const last = (cmd: string): Json => calls(cmd as Json).at(-1);
const count = (cmd: string) => calls(cmd as Json).length;

function variable(key: string, value: string, prompt = false): Variable {
  return { key, value, enabled: true, prompt };
}

/** Dev (a prompt variable `token` + `base`), Prod, a Vietnamese-named env and Alpha; none active. */
function snapshot(patch: Partial<EnvironmentSnapshot> = {}): EnvironmentSnapshot {
  return {
    environments: [
      { id: ENV.prod, name: 'Prod', variables: [variable('base', 'https://prod')] },
      { id: ENV.dev, name: 'dev', variables: [variable('token', '', true), variable('base', 'https://dev')] },
      { id: ENV.test, name: 'Môi trường thử', variables: [variable('Đăng nhập', 'xin chào')] },
      { id: ENV.alpha, name: 'Alpha', variables: [] },
    ],
    globals: [variable('host', 'api.x')],
    active: null,
    revision: 3,
    ...patch,
  } as EnvironmentSnapshot;
}

let world: { snap: EnvironmentSnapshot };
let counter: { ipc: number; cmds: string[] };

/** An engine holding `world` (CAS writes answer the next revision); `counter` records every command. */
function engine(handlers: Record<string, (a: Json) => unknown> = {}) {
  counter = { ipc: 0, cmds: [] };
  const bump = (patch: Partial<EnvironmentSnapshot>) => {
    world.snap = { ...world.snap, ...patch, revision: world.snap.revision + 1 } as EnvironmentSnapshot;
    return world.snap;
  };
  const base: Record<string, (a: Json) => unknown> = {
    env_list: () => world.snap,
    env_select: (a) => bump({ active: arg(a, 'id') as string | null }),
    env_create: (a) =>
      bump({ environments: [...world.snap.environments, { id: 'new', name: String(a.name), variables: [] }] as Json }),
    env_save: (a) =>
      bump({
        environments: world.snap.environments.map((e) => (e.id === a.environment.id ? a.environment : e)) as Json,
      }),
    env_delete: (a) => ({
      snapshot: bump({ environments: world.snap.environments.filter((e) => e.id !== arg(a, 'id')) as Json }),
      undo: 1,
      warnings: [],
    }),
    globals_set: (a) => bump({ globals: a.variables }),
    vars_context: () => ({ request_id: '', revision: world.snap.revision, variables: [], requests: [], issues: [] }),
    ...handlers,
  };
  const routed = new Proxy(
    {},
    {
      get: (_, cmd: string) => (a: Json) => {
        counter.ipc++;
        counter.cmds.push(cmd);
        const h = base[cmd];
        if (!h) throw { code: 'engine.internal', message: `unmocked command ${cmd}`, detail: { message: cmd } };
        return h(a);
      },
    },
  );
  mockCommands(routed as Json);
}

/** Loads the snapshot through the store, then mounts `component` with `props`. */
async function mount(component: Json, props: Record<string, unknown> = {}) {
  expect(store?.env, 'stores/env.ts exports env').toBeTruthy();
  expect(component, 'component module').toBeTruthy();
  await store!.env.load();
  render(component.default, { props });
}

beforeEach(() => {
  setLang('en');
  notify.clear();
  world = { snap: snapshot() };
  engine();
});

afterEach(() => {
  cleanup();
  notify.clear();
  vi.restoreAllMocks();
});

// ---------------------------------------------------------------- selector

async function envSelect(): Promise<HTMLSelectElement> {
  const select = (await find('env-select')) as HTMLSelectElement;
  await waitFor(() => expect(select.options.length).toBe(NAMES.length + 1));
  return select;
}

const optionTexts = (select: HTMLSelectElement) => Array.from(select.options).map((o) => (o.textContent ?? '').trim());
const selectedText = (select: HTMLSelectElement) => (select.selectedOptions[0]?.textContent ?? '').trim();

async function choose(select: HTMLSelectElement, text: string) {
  const option = Array.from(select.options).find((o) => (o.textContent ?? '').trim() === text);
  if (!option) throw new Error(`env-select has no option ${text}`);
  select.value = option.value;
  await fireEvent.change(select, { target: { value: option.value } });
}

describe('EnvSelector', () => {
  it('AC-04.b choosing dev sends exactly one env_select with the id of dev', async () => {
    await mount(Selector, { onmanage: () => {} });
    const select = await envSelect();
    await choose(select, 'dev');
    await waitFor(() => expect(count('env_select')).toBe(1));
    await settle(50);
    expect(count('env_select')).toBe(1);
    expect(arg(last('env_select'), 'id')).toBe(ENV.dev);
    await waitFor(() => expect(selectedText(select)).toBe('dev'));
  });

  it('AC-04.b workspace://changed with another active_env changes env-select without IPC', async () => {
    await mount(Selector, { onmanage: () => {} });
    const select = await envSelect();
    await settle();
    const before = counter.ipc;
    await emitEvent('workspace://changed', {
      tree: null,
      changed: [],
      removed: [],
      conflicts: [],
      active_env: ENV.prod,
      vars_revision: 3,
    });
    await waitFor(() => expect(selectedText(select)).toBe('Prod'));
    await settle(50);
    expect(counter.ipc).toBe(before);
  });

  it('env-manage calls onmanage', async () => {
    const onmanage = vi.fn();
    await mount(Selector, { onmanage });
    await fireEvent.click(await find('env-manage'));
    expect(onmanage).toHaveBeenCalledTimes(1);
  });

  it('AC-04.a "No environment" comes first, then the names ordered by Intl.Collator, with a translated label', async () => {
    await mount(Selector, { onmanage: () => {} });
    const select = await envSelect();
    const expected = [...NAMES].sort(new Intl.Collator('en').compare);
    expect(expected).not.toEqual([...NAMES].sort());
    expect(optionTexts(select)).toEqual(['No environment', ...expected]);
    expect(select.options[0].value).toBe('');
    const label = select.labels?.[0]?.textContent?.trim() || select.getAttribute('aria-label') || '';
    expect(label).not.toBe('');
  });

  it('AC-04.f a Vietnamese environment name is shown verbatim in vi', async () => {
    setLang('vi');
    await mount(Selector, { onmanage: () => {} });
    expect(optionTexts(await envSelect())).toContain('Môi trường thử');
  });
});

// ---------------------------------------------------------------- switch dialog

function envOption(dlg: HTMLElement, name: string): HTMLElement {
  const el = byTestId('env-option', dlg).find((o) => (o.textContent ?? '').trim() === name);
  if (!el) throw new Error(`no env-option ${name}`);
  return el;
}

async function switcher(onclose: () => void): Promise<HTMLElement> {
  await mount(Switch, { onclose });
  const dlg = await find('env-switch-dialog');
  expect(dlg.querySelector('[role="listbox"]')).not.toBeNull();
  await waitFor(() => expect(byTestId('env-option', dlg).length).toBeGreaterThanOrEqual(NAMES.length));
  return dlg;
}

describe('EnvSwitchDialog', () => {
  it('AC-04.c the dialog lists every environment as an env-option in a listbox', async () => {
    const dlg = await switcher(() => {});
    const texts = byTestId('env-option', dlg).map((o) => (o.textContent ?? '').trim());
    for (const name of NAMES) expect(texts).toContain(name);
  });

  it('AC-04.c clicking an env-option selects it and closes the dialog', async () => {
    const onclose = vi.fn();
    const dlg = await switcher(onclose);
    await fireEvent.click(envOption(dlg, 'Prod'));
    await waitFor(() => expect(count('env_select')).toBe(1));
    expect(arg(last('env_select'), 'id')).toBe(ENV.prod);
    await waitFor(() => expect(onclose).toHaveBeenCalled());
  });

  it('AC-04.c Enter on the highlighted env-option selects it and closes the dialog', async () => {
    const onclose = vi.fn();
    const dlg = await switcher(onclose);
    const target = envOption(dlg, 'Prod');
    const listbox = dlg.querySelector<HTMLElement>('[role="listbox"]')!;
    const current = () =>
      target.getAttribute('aria-selected') === 'true' ||
      document.activeElement === target ||
      (target.id !== '' && listbox.getAttribute('aria-activedescendant') === target.id) ||
      (target.id !== '' && document.activeElement?.getAttribute('aria-activedescendant') === target.id);
    for (let i = 0; i < 12 && !current(); i++) {
      await fireEvent.keyDown(document.activeElement ?? listbox, { key: 'ArrowDown' });
    }
    expect(current()).toBe(true);
    await fireEvent.keyDown(document.activeElement ?? listbox, { key: 'Enter' });
    await waitFor(() => expect(count('env_select')).toBe(1));
    expect(arg(last('env_select'), 'id')).toBe(ENV.prod);
    await waitFor(() => expect(onclose).toHaveBeenCalled());
  });
});

// ---------------------------------------------------------------- manage dialog

async function manage(): Promise<HTMLElement> {
  await mount(Manage, { onclose: () => {} });
  const dlg = await find('env-manage-dialog');
  await waitFor(() => expect(byTestId('env-list-item', dlg)).toHaveLength(NAMES.length));
  return dlg;
}

function item(dlg: HTMLElement, name: string): HTMLElement {
  const el = byTestId('env-list-item', dlg).find((i) => (i.textContent ?? '').includes(name));
  if (!el) throw new Error(`no env-list-item ${name}`);
  return el;
}

/** `testid` inside `scope`, else (after selecting `scope`) anywhere in the dialog. */
async function control(dlg: HTMLElement, scope: HTMLElement, testid: string): Promise<HTMLElement> {
  const inside = one(testid, scope);
  if (inside) return inside;
  await fireEvent.click(scope);
  return find(testid, dlg);
}

/** Value input of KvTable row `key` under `root`. */
function kvValue(root: ParentNode, key: string): HTMLInputElement {
  const row = byTestId('kv-row', root).find((r) => r.dataset.key === key);
  const input = row?.querySelector<HTMLInputElement>('input[data-field="value"]');
  if (!input) throw new Error(`no kv row ${key}`);
  return input;
}

async function openVariables(dlg: HTMLElement, entry: HTMLElement, key: string): Promise<HTMLInputElement> {
  await fireEvent.click(entry);
  return waitFor(() => kvValue(dlg, key));
}

async function setValue(el: HTMLInputElement | HTMLTextAreaElement, value: string) {
  el.focus();
  await fireEvent.input(el, { target: { value } });
  await fireEvent.change(el, { target: { value } });
}

/**
 * Starts a name edit with `button` (add/rename) and commits `name`: a name field that appears (focused
 * or inside `scope`) gets it followed by Enter; if the click already issued the command, nothing is typed.
 */
async function nameEdit(button: HTMLElement, scope: HTMLElement, name: string, issued: () => boolean) {
  await fireEvent.click(button);
  await settle();
  if (issued()) return;
  const input = await waitFor(() => {
    const active = document.activeElement;
    if (active instanceof HTMLInputElement && active.type !== 'checkbox') return active;
    const inScope = Array.from(scope.querySelectorAll<HTMLInputElement>('input:not([type="checkbox"])')).find(
      (i) => i.dataset.field === undefined,
    );
    if (!inScope) throw new Error('no name field');
    return inScope;
  });
  await setValue(input, name);
  await fireEvent.keyDown(input, { key: 'Enter' });
  await fireEvent.blur(input);
}

const dialogs = () => Array.from(document.querySelectorAll<HTMLElement>('[role="dialog"], [role="alertdialog"], dialog[open]'));

function isCancel(b: HTMLButtonElement): boolean {
  const words = `${b.textContent ?? ''} ${b.getAttribute('aria-label') ?? ''}`;
  return /cancel|close/i.test(b.dataset.testid ?? '') || /cancel|close|huỷ|hủy|đóng/i.test(words);
}

/** Clicks the confirming (primary, non-cancel) button of the topmost dialog opened after `before` dialogs. */
async function confirmTop(before: number) {
  const top = await waitFor(() => {
    const all = dialogs();
    if (all.length <= before) throw new Error('no confirmation dialog');
    return all[all.length - 1];
  });
  const buttons = Array.from(top.querySelectorAll<HTMLButtonElement>('button')).filter((b) => !b.disabled && !isCancel(b));
  const pick = buttons.filter((b) => b.classList.contains('primary') || b.type === 'submit').at(-1) ?? buttons.at(-1);
  if (!pick) throw new Error('no confirming button');
  await fireEvent.click(pick);
}

describe('ManageEnvironments', () => {
  it('AC-04.d env-globals comes first, then one env-list-item per environment', async () => {
    const dlg = await manage();
    const globals = await find('env-globals', dlg);
    const items = byTestId('env-list-item', dlg);
    expect(globals.compareDocumentPosition(items[0]) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    for (const name of NAMES) expect(items.some((i) => (i.textContent ?? '').includes(name))).toBe(true);
  });

  it('AC-04.d env-add calls env_create with a name and the current expected_revision', async () => {
    const dlg = await manage();
    await nameEdit(await find('env-add', dlg), dlg, 'Staging', () => count('env_create') > 0);
    await waitFor(() => expect(count('env_create')).toBe(1));
    const call = last('env_create');
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(String(call.name ?? '').trim()).not.toBe('');
  });

  it('AC-04.d renaming calls env_save with the new name, same id and variables', async () => {
    const dlg = await manage();
    const dev = item(dlg, 'dev');
    const rename = await control(dlg, dev, 'env-rename');
    await nameEdit(rename, dev, 'Development', () => count('env_save') > 0);
    await waitFor(() => expect(count('env_save')).toBe(1));
    const call = last('env_save');
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(call.environment.id).toBe(ENV.dev);
    expect(call.environment.name).toBe('Development');
    expect(call.environment.variables).toEqual([
      expect.objectContaining({ key: 'token', prompt: true }),
      expect.objectContaining({ key: 'base', value: 'https://dev' }),
    ]);
  });

  it('AC-04.d env-delete asks for confirmation, then calls env_delete with expected_revision', async () => {
    const dlg = await manage();
    const prod = item(dlg, 'Prod');
    const before = dialogs().length;
    await fireEvent.click(await control(dlg, prod, 'env-delete'));
    await settle(50);
    expect(count('env_delete')).toBe(0);
    await confirmTop(before);
    await waitFor(() => expect(count('env_delete')).toBe(1));
    expect(arg(last('env_delete'), 'id')).toBe(ENV.prod);
    expect(arg(last('env_delete'), 'expected_revision')).toBe(3);
  });

  it.each([
    ['vars.stale_revision', 'stale'],
    ['vars.not_found', 'not found'],
  ])('AC-04.d a failed env_delete (%s) keeps the environment selected', async (code, message) => {
    engine({
      env_delete: () => {
        throw { code, message, detail: {} };
      },
    });
    const dlg = await manage();
    const prod = item(dlg, 'Prod');
    const before = dialogs().length;
    await fireEvent.click(await control(dlg, prod, 'env-delete'));
    await waitFor(() => expect(prod.getAttribute('aria-current')).toBe('true'));
    await confirmTop(before);
    await waitFor(() => expect(count('env_delete')).toBe(1));
    await settle(50);
    expect(item(dlg, 'Prod').getAttribute('aria-current')).toBe('true');
    expect((await find('env-globals', dlg)).getAttribute('aria-current')).toBe('false');
  });

  it('AC-04.d editing a variable saves the environment with expected_revision and keeps each row prompt flag', async () => {
    const dlg = await manage();
    const base = await openVariables(dlg, item(dlg, 'dev'), 'base');
    const tokenRow = byTestId('kv-row', dlg).find((r) => r.dataset.key === 'token')!;
    expect((tokenRow.querySelector('[data-testid="kv-prompt"]') as HTMLInputElement).checked).toBe(true);
    await setValue(base, 'https://dev2');
    await waitFor(() => expect(count('env_save')).toBe(1));
    const call = last('env_save');
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(call.environment.id).toBe(ENV.dev);
    expect(call.environment.variables).toEqual([
      expect.objectContaining({ key: 'token', prompt: true }),
      expect.objectContaining({ key: 'base', value: 'https://dev2' }),
    ]);
    expect(call.environment.variables[1].prompt ?? false).toBe(false);
  });

  it('AC-04.d the kv-prompt column marks a variable as prompt in env_save', async () => {
    const dlg = await manage();
    await openVariables(dlg, item(dlg, 'dev'), 'base');
    const baseRow = byTestId('kv-row', dlg).find((r) => r.dataset.key === 'base')!;
    await fireEvent.click(baseRow.querySelector('[data-testid="kv-prompt"]')!);
    await waitFor(() => expect(count('env_save')).toBe(1));
    expect(arg(last('env_save'), 'expected_revision')).toBe(3);
    expect(last('env_save').environment.variables).toEqual([
      expect.objectContaining({ key: 'token', prompt: true }),
      expect.objectContaining({ key: 'base', prompt: true }),
    ]);
  });

  it('AC-04.d bulk text mode is either not offered for variables or keeps each row prompt flag', async () => {
    engine({
      request_bulk_to_text: () => 'token: \nbase: https://dev',
      request_bulk_from_text: () => [
        { key: 'token', value: '', enabled: true },
        { key: 'base', value: 'https://dev3', enabled: true },
      ],
    });
    const dlg = await manage();
    await openVariables(dlg, item(dlg, 'dev'), 'base');
    const toggle = one('bulk-toggle', dlg);
    const tokenPrompt = () =>
      byTestId('kv-row', dlg)
        .find((r) => r.dataset.key === 'token')
        ?.querySelector<HTMLInputElement>('[data-testid="kv-prompt"]')?.checked;
    if (!toggle) {
      // Bulk text cannot carry `prompt`: without it the only editor is the table, which shows the flag.
      expect(one('bulk-text', dlg)).toBeNull();
      expect(tokenPrompt()).toBe(true);
      return;
    }
    await fireEvent.click(toggle);
    const text = (await find('bulk-text', dlg)) as HTMLTextAreaElement;
    await setValue(text, 'token: \nbase: https://dev3');
    await waitFor(() => expect(count('env_save')).toBe(1));
    expect(last('env_save').environment.variables).toEqual([
      expect.objectContaining({ key: 'token', prompt: true }),
      expect.objectContaining({ key: 'base', value: 'https://dev3' }),
    ]);
  });

  it('AC-04.d editing a global calls globals_set with expected_revision', async () => {
    const dlg = await manage();
    const host = await openVariables(dlg, await find('env-globals', dlg), 'host');
    await setValue(host, 'api.y');
    await waitFor(() => expect(count('globals_set')).toBe(1));
    expect(arg(last('globals_set'), 'expected_revision')).toBe(3);
    expect(last('globals_set').variables).toEqual([expect.objectContaining({ key: 'host', value: 'api.y' })]);
    expect(count('env_save')).toBe(0);
  });

  it('AC-04.e vars.stale_revision shows a translated toast, reloads env_list and shows the fresh data without overwriting', async () => {
    const fresh = snapshot({
      revision: 9,
      environments: snapshot().environments.map((e) =>
        e.id === ENV.dev ? { ...e, variables: [variable('token', '', true), variable('base', 'https://fresh')] } : e,
      ) as Json,
    });
    engine({
      env_save: () => {
        world.snap = fresh;
        throw { code: 'vars.stale_revision', message: 'stale', detail: {} };
      },
    });
    render(ErrorCard);
    const dlg = await manage();
    const base = await openVariables(dlg, item(dlg, 'dev'), 'base');
    const lists = count('env_list');
    await setValue(base, 'https://mine');
    const toast = await waitFor(() => {
      const el = byTestId('error-card').find((t) => t.dataset.code === 'vars.stale_revision');
      if (!el) throw new Error('no stale toast');
      return el;
    });
    expect(toast.textContent).toContain(tCode('vars.stale_revision'));
    await waitFor(() => expect(count('env_list')).toBeGreaterThan(lists));
    await waitFor(() => expect(kvValue(dlg, 'base').value).toBe('https://fresh'));
    await settle(100);
    expect(count('env_save')).toBe(1);
    expect(count('globals_set')).toBe(0);
  });

  it('AC-04.f user-typed environment and variable names are shown verbatim in vi', async () => {
    setLang('vi');
    const dlg = await manage();
    const value = await openVariables(dlg, item(dlg, 'Môi trường thử'), 'Đăng nhập');
    expect(value.value).toBe('xin chào');
  });
});

// ---------------------------------------------------------------- AC-05 secret variables

describe('AC-05 secret variables in ManageEnvironments', () => {
  const SECRET = 's3cr3t-Ωvalue';

  /** Text a user sees in `root`: its text, field values, titles and labels. */
  function visibleText(root: Element): string {
    const values = [...root.querySelectorAll<HTMLInputElement>('input, textarea')].map((i) => i.value);
    const attrs = [...root.querySelectorAll<HTMLElement>('[title], [aria-label]')].flatMap((e) => [e.title, e.getAttribute('aria-label') ?? '']);
    return [root.textContent ?? '', ...values, ...attrs].join(' ');
  }

  const secretRow = (key: string): Variable => ({ key, value: '', enabled: true, prompt: false, secret: true }) as Variable;

  /** Dev also holds a secret `apiKey`; the rest of the snapshot is unchanged. */
  function withSecret() {
    world.snap = snapshot({
      environments: snapshot().environments.map((e) =>
        e.id === ENV.dev ? { ...e, variables: [...(e.variables ?? []), secretRow('apiKey')] } : e,
      ) as Json,
      globals: [variable('host', 'api.x'), secretRow('gkey')],
    });
  }

  const kvRow = (dlg: HTMLElement, key: string) => byTestId('kv-row', dlg).find((r) => r.dataset.key === key);

  async function rowOf(dlg: HTMLElement, entry: HTMLElement, key: string): Promise<HTMLElement> {
    await fireEvent.click(entry);
    return waitFor(() => {
      const r = kvRow(dlg, key);
      if (!r) throw new Error(`no kv row ${key}`);
      return r;
    });
  }

  async function setSecret(dlg: HTMLElement, r: HTMLElement, value: string) {
    await fireEvent.click(await find('kv-secret-set', r));
    const input = (await find('kv-secret-input', dlg)) as HTMLInputElement;
    expect(input.type).toBe('password');
    await setValue(input, value);
    await fireEvent.click(await find('kv-secret-save', dlg));
  }

  it('ac05_a_env_rows_have_a_kv_secret_cell_and_turning_it_on_saves_secret_with_an_empty_value', async () => {
    const dlg = await manage();
    const base = await rowOf(dlg, item(dlg, 'dev'), 'base');
    expect(byTestId('kv-secret', dlg).length).toBe(byTestId('kv-row', dlg).filter((r) => r.dataset.key).length);
    await fireEvent.click(await find('kv-secret', base));
    await waitFor(() => expect(count('env_save')).toBe(1));
    const call = last('env_save');
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(call.environment.id).toBe(ENV.dev);
    expect(call.environment.variables).toEqual([
      expect.objectContaining({ key: 'token', prompt: true }),
      expect.objectContaining({ key: 'base', secret: true, value: '' }),
    ]);
    expect(call.environment.variables[0].secret ?? false).toBe(false);
  });

  it('ac05_a_globals_rows_have_a_kv_secret_cell_saved_through_globals_set', async () => {
    const dlg = await manage();
    const host = await rowOf(dlg, await find('env-globals', dlg), 'host');
    await fireEvent.click(await find('kv-secret', host));
    await waitFor(() => expect(count('globals_set')).toBe(1));
    expect(arg(last('globals_set'), 'expected_revision')).toBe(3);
    expect(last('globals_set').variables).toEqual([expect.objectContaining({ key: 'host', secret: true, value: '' })]);
    expect(count('env_save')).toBe(0);
  });

  it('ac05_b_env_secret_value_is_masked_and_set_through_secret_set_with_the_environment_scope', async () => {
    withSecret();
    engine({ secret_set: () => null });
    const dlg = await manage();
    const r = await rowOf(dlg, item(dlg, 'dev'), 'apiKey');
    expect((await find('kv-secret-value', r)).textContent).toContain('•••');
    await setSecret(dlg, r, SECRET);
    await waitFor(() => expect(count('secret_set')).toBe(1));
    await settle(50);
    expect(count('secret_set')).toBe(1);
    expect(last('secret_set')).toMatchObject({ scope: { type: 'environment', id: ENV.dev }, key: 'apiKey', value: SECRET });
    for (const cmd of ['env_save', 'globals_set']) expect(JSON.stringify(calls(cmd as Json)), cmd).not.toContain(SECRET);
  });

  it('ac05_b_globals_secret_is_set_with_the_globals_scope', async () => {
    withSecret();
    engine({ secret_set: () => null });
    const dlg = await manage();
    const r = await rowOf(dlg, await find('env-globals', dlg), 'gkey');
    await setSecret(dlg, r, SECRET);
    await waitFor(() => expect(count('secret_set')).toBe(1));
    expect(last('secret_set')).toMatchObject({ scope: { type: 'globals' }, key: 'gkey', value: SECRET });
  });

  it('ac05_c_reveal_shows_the_value_until_the_dialog_closes', async () => {
    withSecret();
    engine({ secret_reveal: () => SECRET });
    const dlg = await manage();
    const r = await rowOf(dlg, item(dlg, 'dev'), 'apiKey');
    await fireEvent.click(await find('kv-secret-reveal', r));
    await waitFor(() => expect(count('secret_reveal')).toBe(1));
    expect(last('secret_reveal')).toMatchObject({ scope: { type: 'environment', id: ENV.dev }, key: 'apiKey' });
    await waitFor(() => expect(visibleText(kvRow(dlg, 'apiKey')!)).toContain(SECRET));

    cleanup();
    expect(document.body.innerHTML).not.toContain(SECRET);
    const again = await manage();
    const fresh = await rowOf(again, item(again, 'dev'), 'apiKey');
    expect(visibleText(fresh)).not.toContain(SECRET);
    expect(count('secret_reveal')).toBe(1);
  });

  it('ac05_d_bulk_text_keeps_each_row_secret_flag', async () => {
    withSecret();
    engine({
      request_bulk_to_text: () => 'token: \nbase: https://dev\napiKey: ',
      request_bulk_from_text: () => [
        { key: 'token', value: '', enabled: true },
        { key: 'base', value: 'https://dev3', enabled: true },
        { key: 'apiKey', value: '', enabled: true },
      ],
    });
    const dlg = await manage();
    await rowOf(dlg, item(dlg, 'dev'), 'apiKey');
    const toggle = one('bulk-toggle', dlg);
    if (!toggle) {
      // Without bulk text the table is the only editor, and it shows the flag.
      expect(one('bulk-text', dlg)).toBeNull();
      expect((one('kv-secret', kvRow(dlg, 'apiKey')!) as HTMLInputElement).checked).toBe(true);
      return;
    }
    await fireEvent.click(toggle);
    const text = (await find('bulk-text', dlg)) as HTMLTextAreaElement;
    await setValue(text, 'token: \nbase: https://dev3\napiKey: ');
    await fireEvent.blur(text);
    await waitFor(() => expect(count('env_save')).toBeGreaterThan(0));
    const vars = last('env_save').environment.variables as Json[];
    expect(vars.find((v) => v.key === 'apiKey')).toMatchObject({ secret: true, value: '' });
    expect(vars.find((v) => v.key === 'base')?.secret ?? false).toBe(false);
  });

  it('ac05_f_a_secret_variable_name_is_shown_verbatim', async () => {
    world.snap = snapshot({
      environments: snapshot().environments.map((e) => (e.id === ENV.dev ? { ...e, variables: [secretRow('Đăng nhập')] } : e)) as Json,
    });
    const dlg = await manage();
    const r = await rowOf(dlg, item(dlg, 'dev'), 'Đăng nhập');
    expect(visibleText(r)).toContain('Đăng nhập');
  });
});

// ---------------------------------------------------------------- strings

describe('strings', () => {
  const entries = (language: string): Array<[string, string]> =>
    Object.entries(locales)
      .filter(([path]) => path.split('/').at(-2) === language)
      .flatMap(([, text]) =>
        [...text.matchAll(/^([A-Za-z][\w-]*)\s*=[ \t]*(.*)$/gm)].map((m): [string, string] => [m[1], m[2].trim()]),
      );
  const keys = (language: string) => entries(language).map(([k]) => k).sort();

  it('AC-04.f every Fluent key exists in en and vi alike', () => {
    expect(keys('en').length).toBeGreaterThan(0);
    expect(keys('vi')).toEqual(keys('en'));
  });

  it('AC-04.f in vi the selector chrome text comes from a vi .ftl message, user names stay verbatim', async () => {
    setLang('vi');
    await mount(Selector, { onmanage: () => {} });
    const texts = optionTexts(await envSelect());
    const chrome = texts.filter((text) => !NAMES.includes(text));
    expect(chrome.length).toBeGreaterThan(0);
    const viValues = new Set(entries('vi').map(([, v]) => v));
    for (const text of chrome) expect(viValues.has(text), text).toBe(true);
    for (const name of NAMES) expect(texts).toContain(name);
  });
});

// ---------------------------------------------------------------- palette (whole app, acceptance harness)

describe('AC-04.c palette', () => {
  it('AC-04.c with a workspace env-switch is enabled without the M3 reason (en)', async () => {
    await bootWorkspace({ envSnapshot: envWorld() });
    await openPalette();
    await query('>');
    const opt = await waitOption('env-switch');
    expect(opt.getAttribute('aria-disabled')).not.toBe('true');
    expect(opt.textContent ?? '').not.toContain('Available in M3');
  });

  it('AC-04.c with a workspace env-switch is enabled without the M3 reason (vi)', async () => {
    await bootWorkspace(lang('vi', { envSnapshot: envWorld() }));
    await openPalette();
    await query('>');
    const opt = await waitOption('env-switch');
    expect(opt.getAttribute('aria-disabled')).not.toBe('true');
    expect(opt.textContent ?? '').not.toContain('Có ở M3');
  });

  it('AC-04.c running env-switch opens env-switch-dialog with a listbox of env-option', async () => {
    await bootWorkspace({ envSnapshot: envWorld() });
    await openPalette();
    await query('>');
    const opt = await waitOption('env-switch');
    await activate(opt);
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    const dlg = await dialog('env-switch-dialog');
    expect(dlg.querySelector('[role="listbox"]')).not.toBeNull();
    await waitFor(() => expect(byTestId('env-option', dlg).length).toBeGreaterThan(0));
  });

  it('AC-04.c without a workspace env-switch is disabled', async () => {
    await boot({ envSnapshot: envWorld(), settings: userSettings({ recent_workspaces: [] }) });
    await openPalette();
    await query('>');
    const opt = await waitOption('env-switch');
    expect(opt.getAttribute('aria-disabled')).toBe('true');
  });
});

// ---------------------------------------------------------------- AR-126 layout, AR-04 no business logic

const sources = import.meta.glob('./*.svelte', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;

/** CSS written by `file`: its `<style>` blocks, `style="…"` attributes and `style:prop` directives. */
function css(file: string): string {
  const text = sources[file] ?? '';
  const blocks = [...text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1]);
  const attrs = [...text.matchAll(/\sstyle="([^"]*)"/g)].map((m) => m[1]);
  const directives = [...text.matchAll(/\sstyle:([\w-]+)/g)].map((m) => `${m[1]}:`);
  return [...blocks, ...attrs, ...directives].join('\n');
}

const PHYSICAL =
  /\b(margin|padding|border|inset|scroll-margin|scroll-padding)-(left|right)\b|\b(top|bottom)-(left|right)-radius\b|(^|[\s;{])(left|right)\s*:|\b(text-align|float|clear)\s*:\s*(left|right)\b/m;

describe('AR-126 layout', () => {
  const FILES = ['./EnvSelector.svelte', './EnvSwitchDialog.svelte', './ManageEnvironments.svelte'];

  it('AR-126 env components use logical CSS properties only (no left/right)', () => {
    for (const file of FILES) expect(Object.keys(sources), file).toContain(file);
    for (const file of Object.keys(sources)) expect(css(file).match(PHYSICAL)?.[0] ?? null, file).toBeNull();
  });

  it('AR-126 buttons and tabs in env components have no fixed px width', () => {
    for (const file of FILES) expect(Object.keys(sources), file).toContain(file);
    for (const file of Object.keys(sources)) {
      const rules = [...css(file).matchAll(/([^{}]+)\{([^}]*)\}/g)];
      for (const [, selector, body] of rules) {
        if (!/button|\btab\b|role=.?tab/.test(selector)) continue;
        expect(/(^|[\s;])width\s*:\s*[\d.]+px/.test(body), `${file} ${selector.trim()}`).toBe(false);
      }
    }
  });

  const LONG = 'Môi trường tích hợp hệ thống thanh toán nội bộ dành cho kiểm thử hồi quy toàn diện ban đêm';
  const LONG_ID = '01HXENVUI0000000000000000E9';

  function withLong() {
    world.snap = snapshot({
      environments: [...snapshot().environments, { id: LONG_ID, name: LONG, variables: [] }] as Json,
      active: LONG_ID,
    });
  }

  const titled = (root: ParentNode) =>
    Array.from(root.querySelectorAll<HTMLElement>('[title]')).filter((el) => el.getAttribute('title') === LONG);

  it('AR-126 a long active environment name in the selector exposes the full name as a tooltip', async () => {
    withLong();
    await mount(Selector, { onmanage: () => {} });
    const select = (await find('env-select')) as HTMLSelectElement;
    await waitFor(() => expect(selectedText(select)).toBe(LONG));
    expect(titled(document.body).length).toBeGreaterThan(0);
  });

  it('AR-126 a long environment name in the manage list exposes the full name as a tooltip', async () => {
    withLong();
    await mount(Manage, { onclose: () => {} });
    const dlg = await find('env-manage-dialog');
    const entry = await waitFor(() => item(dlg, LONG));
    const self = entry.getAttribute('title') === LONG ? [entry] : [];
    expect([...self, ...titled(entry)].length).toBeGreaterThan(0);
  });
});

describe('AR-04 no business logic in the UI', () => {
  const ALLOWED = [
    'env_list',
    'env_select',
    'env_create',
    'env_save',
    'env_delete',
    'globals_set',
    'vars_context',
    'request_bulk_to_text',
    'request_bulk_from_text',
  ];

  it('AR-04 a templated environment value is sent to env_save verbatim, with no resolve/preview call', async () => {
    const dlg = await manage();
    const base = await openVariables(dlg, item(dlg, 'dev'), 'base');
    await setValue(base, 'https://{{host}}/{{$uuid}}');
    await waitFor(() => expect(count('env_save')).toBe(1));
    expect(last('env_save').environment.variables[1]).toEqual(
      expect.objectContaining({ key: 'base', value: 'https://{{host}}/{{$uuid}}' }),
    );
    await settle(50);
    expect(counter.cmds.filter((c) => !ALLOWED.includes(c))).toEqual([]);
  });

  it('AR-04 a templated global value is sent to globals_set verbatim, with no resolve/preview call', async () => {
    const dlg = await manage();
    const host = await openVariables(dlg, await find('env-globals', dlg), 'host');
    await setValue(host, '{{$uuid}}.{{host}}');
    await waitFor(() => expect(count('globals_set')).toBe(1));
    expect(last('globals_set').variables).toEqual([expect.objectContaining({ key: 'host', value: '{{$uuid}}.{{host}}' })]);
    await settle(50);
    expect(counter.cmds.filter((c) => !ALLOWED.includes(c))).toEqual([]);
  });
});
