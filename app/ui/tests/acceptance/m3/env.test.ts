// Environments in the GUI (AC-04.*): the status bar environment pop-up, the palette
// switcher, the environments view (Globals + environments in the sidebar, variables with a Type pop-up
// in the content area), compare-and-swap writes with reload on a stale revision, and vi/en strings.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { executeCommand } from '../../../src/lib/commands';
import {
  ID,
  arg,
  boot,
  bootWorkspace,
  byTestId,
  callCount,
  calls,
  defaultRequests,
  emitEvent,
  errorInfo,
  ipcLog,
  lastCall,
  one,
  openRequest,
  toast,
  tr,
  treeOf,
  userSettings,
  variable,
  type Json,
} from '../harness';
import { activate, find, gone, hasKey, openPalette, paletteInput, query, settle, trCode, waitOption } from '../m2/helpers';
import {
  ENV,
  dialog,
  envWorld,
  ftlKeys,
  kvValue,
  lang,
  nameEdit,
  openDialogCount,
  setValue,
} from './helpers';

const NAMES = ['Prod', 'dev', 'Môi trường thử', 'Alpha'];

async function envSelect(): Promise<HTMLSelectElement> {
  const select = (await find('status-env')).querySelector('select')!;
  await waitFor(() => expect(select.options.length).toBe(NAMES.length + 1));
  return select;
}

function optionTexts(select: HTMLSelectElement): string[] {
  return Array.from(select.options).map((o) => (o.textContent ?? '').trim());
}

function selectedText(select: HTMLSelectElement): string {
  return (select.selectedOptions[0]?.textContent ?? '').trim();
}

async function choose(select: HTMLSelectElement, text: string) {
  const option = Array.from(select.options).find((o) => (o.textContent ?? '').trim() === text);
  if (!option) throw new Error(`status-env has no option ${text}`);
  select.value = option.value;
  await fireEvent.change(select, { target: { value: option.value } });
}

/** Opens the environments view; its scopes sit in the window sidebar, its variables in the content area. */
async function manage(): Promise<HTMLElement> {
  await executeCommand('toggle-environments');
  await dialog('environments-view');
  const dlg = await find('window');
  await waitFor(() => expect(byTestId('env-list-item', dlg)).toHaveLength(NAMES.length));
  return dlg;
}

/** The type of variable row `row` (text, secret, prompt), as its Type pop-up shows it. */
const kindOf = (row: HTMLElement | undefined) => row?.querySelector<HTMLSelectElement>('[data-testid="env-type"]')?.value;

/** Picks `kind` in the Type pop-up of variable row `row`. */
async function setKind(row: HTMLElement, kind: 'text' | 'secret' | 'prompt') {
  const select = row.querySelector<HTMLSelectElement>('[data-testid="env-type"]')!;
  select.value = kind;
  await fireEvent.change(select);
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

async function openVariables(dlg: HTMLElement, entry: HTMLElement, key: string): Promise<HTMLInputElement> {
  await fireEvent.click(entry);
  return waitFor(() => kvValue(dlg, key));
}

function hiddenSidebar(): Json {
  const base = userSettings();
  return userSettings({ layout: { ...base.layout, sidebar_visible: false } });
}

describe('AC-04 environment selector', () => {
  it('AC-04.a the status bar holds a labelled environment select (No Environment, then collated names); the toolbar has none', async () => {
    await bootWorkspace({ envSnapshot: envWorld() });
    await openRequest(ID.list, true);
    const bar = await find('status-bar');
    const select = await envSelect();
    expect(bar.contains(select)).toBe(true);
    expect((await find('toolbar')).querySelector('select')).toBeNull();
    expect(select.tagName).toBe('SELECT');
    const name = select.getAttribute('aria-label') ?? select.labels?.[0]?.textContent ?? select.getAttribute('title') ?? '';
    expect(name.trim()).not.toBe('');
    const texts = optionTexts(select);
    expect(texts[0]).toBe('No Environment');
    expect(texts.slice(1)).toEqual([...NAMES].sort(new Intl.Collator('en').compare));
  });

  it('AC-04.a the first option is translated in vi', async () => {
    await bootWorkspace(lang('vi', { envSnapshot: envWorld() }));
    const select = await envSelect();
    expect(optionTexts(select)[0]).toBe('Không dùng environment');
  });

  it('AC-04.a the environment select stays visible with the sidebar hidden', async () => {
    await boot({ envSnapshot: envWorld(), settings: hiddenSidebar() });
    const bar = await find('status-bar');
    const select = await envSelect();
    expect(one('sidebar')).toBeNull();
    expect(bar.contains(select)).toBe(true);
  });

  it('AC-04.b choosing dev sends exactly one env_select; a workspace://changed with another active_env updates the select without IPC', async () => {
    const { world } = await bootWorkspace({ envSnapshot: envWorld() });
    const select = await envSelect();
    await choose(select, 'dev');
    await waitFor(() => expect(callCount('env_select')).toBe(1));
    await settle(50);
    expect(callCount('env_select')).toBe(1);
    expect(arg(lastCall('env_select'), 'id')).toBe(ENV.dev);
    await waitFor(() => expect(selectedText(select)).toBe('dev'));

    const before = ipcLog.length;
    await emitEvent('workspace://changed', {
      tree: treeOf(defaultRequests()),
      changed: [],
      removed: [],
      conflicts: [],
      active_env: ENV.prod,
      vars_revision: world.envSnapshot.revision,
    });
    await waitFor(() => expect(selectedText(select)).toBe('Prod'));
    await settle(50);
    expect(ipcLog.slice(before)).toEqual([]);
  });
});

describe('AC-04.c palette env-switch', () => {
  async function openSwitcher(): Promise<HTMLElement> {
    await openPalette();
    await query('>');
    const opt = await waitOption('env-switch');
    expect(opt.getAttribute('aria-disabled')).not.toBe('true');
    expect(opt.textContent ?? '').not.toContain('Available in M3');
    expect(opt.textContent ?? '').not.toContain('Có ở M3');
    await activate(opt);
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    const dlg = await dialog('palette');
    expect(dlg.querySelector('[role="listbox"]')).not.toBeNull();
    await waitFor(() => expect(byTestId('palette-row', dlg).length).toBeGreaterThanOrEqual(NAMES.length));
    return dlg;
  }

  function envOption(dlg: HTMLElement, name: string): HTMLElement {
    const el = byTestId('palette-row', dlg).find((o) => (o.textContent ?? '').trim() === name);
    if (!el) throw new Error(`no environment row ${name}`);
    return el;
  }

  it('AC-04.c env-switch is enabled with a workspace; clicking an environment row of the palette selects it and closes it', async () => {
    await bootWorkspace({ envSnapshot: envWorld() });
    const dlg = await openSwitcher();
    await fireEvent.click(envOption(dlg, 'Prod'));
    await waitFor(() => expect(callCount('env_select')).toBe(1));
    expect(arg(lastCall('env_select'), 'id')).toBe(ENV.prod);
    await gone('palette');
  });

  it('AC-04.c Enter on the highlighted environment row selects it and closes the palette', async () => {
    await bootWorkspace({ envSnapshot: envWorld() });
    const dlg = await openSwitcher();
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
    await waitFor(() => expect(callCount('env_select')).toBe(1));
    expect(arg(lastCall('env_select'), 'id')).toBe(ENV.prod);
    await gone('palette');
  });

  it('AC-04.c without a workspace env-switch is disabled', async () => {
    await boot({ envSnapshot: envWorld(), settings: userSettings({ recent_workspaces: [] }) });
    await openPalette();
    await query('>');
    const opt = await waitOption('env-switch');
    expect(opt.getAttribute('aria-disabled')).toBe('true');
  });
});

describe('AC-04.d manage environments', () => {
  it('AC-04.d env-globals comes first, then one env-list-item per environment', async () => {
    await bootWorkspace({ envSnapshot: envWorld() });
    const dlg = await manage();
    const globals = await find('env-globals', dlg);
    const items = byTestId('env-list-item', dlg);
    expect(globals.compareDocumentPosition(items[0]) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    for (const name of NAMES) expect(items.some((i) => (i.textContent ?? '').includes(name))).toBe(true);
  });

  it('AC-04.d env-add calls env_create with the current expected_revision', async () => {
    await bootWorkspace({ envSnapshot: envWorld() });
    const dlg = await manage();
    await nameEdit(await find('env-add', dlg), dlg, 'Staging', () => callCount('env_create') > 0);
    await waitFor(() => expect(callCount('env_create')).toBe(1));
    const call = lastCall('env_create');
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(typeof call.name).toBe('string');
    expect(String(call.name).trim()).not.toBe('');
  });

  it('AC-04.d renaming calls env_save with the new name, same id and variables', async () => {
    await bootWorkspace({ envSnapshot: envWorld() });
    const dlg = await manage();
    const dev = item(dlg, 'dev');
    const rename = await control(dlg, dev, 'env-rename');
    await nameEdit(rename, dev, 'Development', () => callCount('env_save') > 0);
    await waitFor(() => expect(callCount('env_save')).toBe(1));
    const call = lastCall('env_save');
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(call.environment).toMatchObject({ id: ENV.dev, name: 'Development' });
    expect(call.environment.variables).toEqual([
      expect.objectContaining({ key: 'token', prompt: true }),
      expect.objectContaining({ key: 'base', value: 'https://dev' }),
    ]);
  });

  it('AC-04.d env-delete calls env_delete without asking', async () => {
    await bootWorkspace({ envSnapshot: envWorld() });
    const dlg = await manage();
    const prod = item(dlg, 'Prod');
    const dialogs = openDialogCount();
    await fireEvent.click(await control(dlg, prod, 'env-delete'));
    await waitFor(() => expect(callCount('env_delete')).toBe(1));
    expect(openDialogCount()).toBe(dialogs);
    expect(arg(lastCall('env_delete'), 'id')).toBe(ENV.prod);
    expect(arg(lastCall('env_delete'), 'expected_revision')).toBe(3);
  });

  it('AC-04.d editing a variable saves the environment with expected_revision and keeps each row prompt flag', async () => {
    await bootWorkspace({ envSnapshot: envWorld() });
    const dlg = await manage();
    const base = await openVariables(dlg, item(dlg, 'dev'), 'base');
    const types = byTestId('env-type', dlg);
    expect(types.length).toBeGreaterThanOrEqual(2);
    const tokenRow = byTestId('kv-row', dlg).find((r) => r.dataset.key === 'token')!;
    expect(kindOf(tokenRow)).toBe('prompt');

    await setValue(base, 'https://dev2');
    await waitFor(() => expect(callCount('env_save')).toBe(1));
    const call = lastCall('env_save');
    expect(arg(call, 'expected_revision')).toBe(3);
    expect(call.environment.id).toBe(ENV.dev);
    expect(call.environment.variables).toEqual([
      expect.objectContaining({ key: 'token', prompt: true }),
      expect.objectContaining({ key: 'base', value: 'https://dev2' }),
    ]);
    expect(call.environment.variables[1].prompt ?? false).toBe(false);
  });

  it('AC-04.d the Type pop-up marks a variable as prompt in env_save', async () => {
    await bootWorkspace({ envSnapshot: envWorld() });
    const dlg = await manage();
    await openVariables(dlg, item(dlg, 'dev'), 'base');
    const baseRow = byTestId('kv-row', dlg).find((r) => r.dataset.key === 'base')!;
    await setKind(baseRow, 'prompt');
    await waitFor(() => expect(callCount('env_save')).toBe(1));
    expect(arg(lastCall('env_save'), 'expected_revision')).toBe(3);
    expect(lastCall('env_save').environment.variables).toEqual([
      expect.objectContaining({ key: 'token', prompt: true }),
      expect.objectContaining({ key: 'base', prompt: true }),
    ]);
  });

  it('AC-04.d editing a global calls globals_set with expected_revision', async () => {
    await bootWorkspace({ envSnapshot: envWorld() });
    const dlg = await manage();
    const host = await openVariables(dlg, await find('env-globals', dlg), 'host');
    await setValue(host, 'api.y');
    await waitFor(() => expect(callCount('globals_set')).toBe(1));
    expect(arg(lastCall('globals_set'), 'expected_revision')).toBe(3);
    expect(lastCall('globals_set').variables).toEqual([expect.objectContaining({ key: 'host', value: 'api.y' })]);
    expect(callCount('env_save')).toBe(0);
  });
});

describe('AC-04.e stale revision', () => {
  it('AC-04.e vars.stale_revision shows a translated toast, reloads env_list and shows the fresh data without overwriting', async () => {
    const ref: { world?: Json } = {};
    const fresh = envWorld({
      revision: 9,
      environments: envWorld().environments.map((e: Json) =>
        e.id === ENV.dev ? { ...e, variables: [variable('token', '', { prompt: true }), variable('base', 'https://fresh')] } : e,
      ),
    });
    const booted = await bootWorkspace({
      envSnapshot: envWorld(),
      handlers: {
        env_save: () => {
          ref.world.envSnapshot = fresh;
          throw errorInfo('vars.stale_revision');
        },
      },
    });
    ref.world = booted.world;
    const dlg = await manage();
    const base = await openVariables(dlg, item(dlg, 'dev'), 'base');
    const lists = callCount('env_list');
    await setValue(base, 'https://mine');
    const t = await toast('vars.stale_revision');
    expect(t.textContent).toContain(trCode('en', 'vars.stale_revision'));
    await waitFor(() => expect(callCount('env_list')).toBeGreaterThan(lists));
    const now = await dialog('environments-view');
    await waitFor(() => expect(kvValue(now, 'base').value).toBe('https://fresh'));
    await settle(100);
    expect(callCount('env_save')).toBe(1);
    expect(calls('globals_set' as never)).toHaveLength(0);
  });
});

describe('AC-04.f strings', () => {
  it('AC-04.f env.ftl keys exist in en and vi alike, plus the M3 keys and codes', () => {
    const en = ftlKeys('en', 'env.ftl');
    expect(en.length).toBeGreaterThan(0);
    expect([...ftlKeys('vi', 'env.ftl')].sort()).toEqual([...en].sort());
    for (const file of ['template.ftl', 'config.ftl', 'prompt.ftl']) {
      expect([...ftlKeys('vi', file)].sort(), file).toEqual([...ftlKeys('en', file)].sort());
    }
    const keys = [
      'sent-origin-collection',
      'sent-origin-folder',
      'sent-origin-request',
      'sent-origin-auto',
      'template-undefined',
      'template-prompt-hint',
      'sidebar-configure',
      'viewer-warnings',
      // Error codes map to keys by `.` → `-` only (`vars.stale_revision` → `vars-stale_revision`), as in errors.ftl.
      'vars-stale_revision',
      'template-prompt_required',
      'env-not_found',
      'env-duplicate_name',
      'env-invalid_name',
    ];
    for (const key of keys) {
      expect(hasKey('en', key), `en ${key}`).toBe(true);
      expect(hasKey('vi', key), `vi ${key}`).toBe(true);
    }
    expect(tr('en', 'sent-origin-collection', { name: 'Users' })).toBe('Collection: Users');
    expect(tr('en', 'sent-origin-folder', { name: 'Auth' })).toBe('Folder: Auth');
  });

  it('AC-04.f user-typed environment and variable names are shown verbatim', async () => {
    await bootWorkspace(lang('vi', { envSnapshot: envWorld() }));
    const select = await envSelect();
    expect(optionTexts(select)).toContain('Môi trường thử');
    const dlg = await manage();
    const entry = item(dlg, 'Môi trường thử');
    const value = await openVariables(dlg, entry, 'Đăng nhập');
    expect(value.value).toBe('xin chào');
  });
});
