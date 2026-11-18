// Variables and headers of a collection or folder (AC-11.a): `ItemConfigDialog` loads
// `item_config_get`, switches Variables/Headers (one KvTable each) and saves once with
// `item_config_set(id, variables, headers, expected_revision)`; a stale save toasts and reloads.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { ItemConfig_Serialize, WorkspaceTree_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import type { CommandName } from '../../ipc';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { toasts } from '../../stores/toasts';
import Sidebar from '../sidebar/Sidebar.svelte';
import ItemConfigDialog from './ItemConfigDialog.svelte';

const ID = '01HXCONFC00000000000000C1';

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

function config(patch: Partial<ItemConfig_Serialize> = {}): ItemConfig_Serialize {
  return {
    id: ID,
    variables: [
      { key: 'team', value: 'core' },
      { key: 'pw', value: '', prompt: true },
    ],
    headers: [{ key: 'X-Team', value: 'core' }],
    revision: 5,
    ...patch,
  };
}

function byTestId(id: string, root: ParentNode = document): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
}

/** Argument `snake` of a logged call, whichever case the IPC layer used. */
function arg(call: unknown, snake: string): unknown {
  const a = call as Record<string, unknown>;
  const camel = snake.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
  return a[snake] ?? a[camel];
}

async function mount(handlers: Handlers, onclose: () => void = () => {}): Promise<HTMLElement> {
  cleanup();
  toasts.clear();
  mockCommands(handlers);
  render(ItemConfigDialog, { id: ID, onclose });
  return waitFor(() => {
    const dlg = byTestId('item-config-dialog')[0];
    expect(dlg).toBeDefined();
    return dlg;
  });
}

/** The dialog's own two-way switch (not a KvTable's table/bulk toggle). */
function segments(dlg: HTMLElement): HTMLButtonElement[] {
  const groups = [...dlg.querySelectorAll<HTMLElement>('.segmented, [role="group"], [role="radiogroup"], [role="tablist"]')];
  const group = groups.find(
    (g) => !g.closest('[data-testid="kv-table"]') && g.querySelectorAll('button, [role="tab"], [role="radio"]').length === 2,
  );
  expect(group, 'Variables/Headers switch').toBeDefined();
  return [...group!.querySelectorAll<HTMLButtonElement>('button, [role="tab"], [role="radio"]')];
}

function kvValue(root: ParentNode, key: string): HTMLInputElement {
  const input = root.querySelector<HTMLInputElement>(`[data-testid="kv-row"][data-key="${key}"] input[data-field="value"]`);
  expect(input, `kv row ${key}`).not.toBeNull();
  return input!;
}

async function setValue(el: HTMLInputElement, value: string) {
  el.focus();
  await fireEvent.input(el, { target: { value } });
  await fireEvent.change(el, { target: { value } });
  await fireEvent.blur(el);
}

/** The confirming button: outside the tables and the switch, not close/cancel; `.primary`/submit first. */
function saveButton(dlg: HTMLElement): HTMLButtonElement {
  const buttons = [...dlg.querySelectorAll<HTMLButtonElement>('button')].filter(
    (b) =>
      !b.disabled &&
      !b.closest('[data-testid="kv-table"]') &&
      !b.closest('.segmented, [role="group"], [role="radiogroup"], [role="tablist"]') &&
      !/cancel|close/i.test(`${b.dataset.testid ?? ''} ${b.className}`),
  );
  const primary = buttons.filter((b) => b.classList.contains('primary') || b.type === 'submit');
  const pick = primary.at(-1) ?? buttons.at(-1);
  expect(pick, 'save button').toBeDefined();
  return pick!;
}

function engine(over: Handlers = {}): Handlers {
  return {
    item_config_get: () => config(),
    item_config_set: ({ variables, headers }: { variables: never[]; headers: never[] }) => config({ variables, headers, revision: 6 }),
    ...over,
  };
}

afterEach(() => {
  cleanup();
  toasts.clear();
});

describe('AC-11.a item config dialog', () => {
  it('AC-11.a loads item_config_get(id) and switches between a Variables KvTable and a Headers KvTable', async () => {
    const dlg = await mount(engine());
    await waitFor(() => expect(calls('item_config_get').length).toBe(1));
    expect(arg(calls('item_config_get')[0], 'id')).toBe(ID);
    const [vars, headers] = segments(dlg);
    await fireEvent.click(vars);
    await waitFor(() => expect(kvValue(dlg, 'team').value).toBe('core'));
    expect(dlg.querySelector('[data-testid="kv-row"][data-key="X-Team"]')).toBeNull();
    const tables = new Set<Element>(byTestId('kv-table', dlg));
    await fireEvent.click(headers);
    await waitFor(() => expect(kvValue(dlg, 'X-Team').value).toBe('core'));
    expect(dlg.querySelector('[data-testid="kv-row"][data-key="team"]')).toBeNull();
    for (const t of byTestId('kv-table', dlg)) tables.add(t);
    expect(tables.size).toBe(2);
  });

  it('AC-11.a Save sends exactly one item_config_set(id, variables, headers, expected_revision)', async () => {
    const dlg = await mount(engine());
    await fireEvent.click(segments(dlg)[0]);
    await setValue(await waitFor(() => kvValue(dlg, 'team')), 'platform');
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('item_config_set')).toHaveLength(0);
    await fireEvent.click(saveButton(dlg));
    await waitFor(() => expect(calls('item_config_set')).toHaveLength(1));
    await new Promise((r) => setTimeout(r, 50));
    expect(calls('item_config_set')).toHaveLength(1);
    const call = calls('item_config_set')[0] as Record<string, unknown>;
    expect(arg(call, 'id')).toBe(ID);
    expect(arg(call, 'expected_revision')).toBe(5);
    expect(call.variables).toEqual([
      expect.objectContaining({ key: 'team', value: 'platform' }),
      expect.objectContaining({ key: 'pw', prompt: true }),
    ]);
    expect(call.headers).toEqual([expect.objectContaining({ key: 'X-Team', value: 'core' })]);
  });

  it('AC-11.a editing the variables as bulk text keeps each row prompt flag in item_config_set', async () => {
    const dlg = await mount(
      engine({
        request_bulk_to_text: () => 'team: core\npw: ',
        // Bulk text has no prompt column: the parsed rows never carry `prompt`.
        request_bulk_from_text: () => [
          { key: 'team', value: 'platform' },
          { key: 'pw', value: '' },
        ],
      }),
    );
    await fireEvent.click(segments(dlg)[0]);
    await waitFor(() => kvValue(dlg, 'pw'));
    await fireEvent.click(byTestId('bulk-toggle', dlg)[0]);
    const text = await waitFor(() => {
      const area = byTestId('bulk-text', dlg)[0] as HTMLTextAreaElement | undefined;
      expect(area).toBeDefined();
      return area!;
    });
    await fireEvent.input(text, { target: { value: 'team: platform\npw: ' } });
    await fireEvent.change(text, { target: { value: 'team: platform\npw: ' } });
    await fireEvent.click(byTestId('table-toggle', dlg)[0]);
    await waitFor(() => expect(kvValue(dlg, 'team').value).toBe('platform'));
    await fireEvent.click(saveButton(dlg));
    await waitFor(() => expect(calls('item_config_set')).toHaveLength(1));
    const call = calls('item_config_set')[0] as Record<string, unknown>;
    expect(call.variables).toEqual([
      expect.objectContaining({ key: 'team', value: 'platform' }),
      expect.objectContaining({ key: 'pw', prompt: true }),
    ]);
  });

  it('AC-11.a a stale save shows a toast and reloads item_config_get', async () => {
    let current = config();
    const dlg = await mount(
      engine({
        item_config_get: () => current,
        item_config_set: () => {
          current = config({ variables: [{ key: 'team', value: 'fresh' }], headers: [], revision: 8 });
          throw { code: 'vars.stale_revision', message: 'stale', detail: {} };
        },
      }),
    );
    await fireEvent.click(segments(dlg)[0]);
    await setValue(await waitFor(() => kvValue(dlg, 'team')), 'mine');
    await fireEvent.click(saveButton(dlg));
    await waitFor(() =>
      expect(get(toasts).some((t) => t.kind === 'error' && t.error.code === 'vars.stale_revision')).toBe(true),
    );
    await waitFor(() => expect(calls('item_config_get').length).toBeGreaterThanOrEqual(2));
    const now = byTestId('item-config-dialog')[0];
    expect(now, 'dialog stays open').toBeDefined();
    await waitFor(() => expect(kvValue(now, 'team').value).toBe('fresh'));
    expect(calls('item_config_set')).toHaveLength(1);
  });
});

describe('AC-11.a "Configure…" in the sidebar context menu', () => {
  const FOLDER = '01HXCONFF00000000000000F1';
  const REQUEST = '01HXCONFR00000000000000R1';
  const TREE: WorkspaceTree_Serialize = {
    root: '/w',
    name: 'Config WS',
    read_only: false,
    nodes: [
      {
        id: ID,
        kind: 'Collection',
        name: 'Users',
        method: null,
        url: null,
        children: [
          {
            id: FOLDER,
            kind: 'Folder',
            name: 'Xác thực',
            method: null,
            url: null,
            children: [{ id: REQUEST, kind: 'Request', name: 'Login', method: 'POST', url: 'https://api.x/login', children: [] }],
          },
        ],
      },
    ],
  };

  let menus: MenuEntry[][] = [];

  afterEach(() => {
    setMenuBackend(null);
    setLang('en');
  });

  async function mountSidebar(language = 'en') {
    cleanup();
    setLang(language);
    mockCommands({
      workspace_tree: () => TREE,
      item_config_get: ({ id }: { id: string }) => config({ id }),
      item_config_set: ({ id }: { id: string }) => config({ id }),
      response_close: () => null,
    });
    menus = [];
    setMenuBackend(async (items) => {
      menus.push(items);
    });
    render(Sidebar);
    const ids = () => [...document.querySelectorAll<HTMLElement>('[data-testid="tree-row"]')].map((r) => r.dataset.id);
    await waitFor(() => expect(ids()).toContain(ID));
    await fireEvent.click(byTestId('expand-all')[0]);
    await waitFor(() => expect(ids()).toContain(FOLDER));
  }

  async function configureEntry(id: string): Promise<Extract<MenuEntry, { id: string }>> {
    const before = menus.length;
    await fireEvent.contextMenu(document.querySelector<HTMLElement>(`[data-testid="tree-row"][data-id="${id}"]`)!);
    await waitFor(() => expect(menus.length).toBe(before + 1));
    const entry = menus.at(-1)!.find((e) => 'id' in e && e.id === 'configure');
    expect(entry, `configure entry on ${id}`).toBeDefined();
    return entry as Extract<MenuEntry, { id: string }>;
  }

  it('AC-11.a collection and folder menus have a "Configure…" entry with a translated label (en, vi)', async () => {
    await mountSidebar();
    for (const id of [ID, FOLDER]) expect((await configureEntry(id)).label).toBe('Configure…');
    await mountSidebar('vi');
    for (const id of [ID, FOLDER]) expect((await configureEntry(id)).label.trim()).not.toBe('');
  });

  it('AC-11.a choosing "Configure…" opens item-config-dialog loading that item', async () => {
    for (const id of [ID, FOLDER]) {
      await mountSidebar();
      await (await configureEntry(id)).action();
      await waitFor(() => expect(byTestId('item-config-dialog')).toHaveLength(1));
      await waitFor(() => expect(calls('item_config_get').some((a) => arg(a, 'id') === id)).toBe(true));
    }
  });
});
