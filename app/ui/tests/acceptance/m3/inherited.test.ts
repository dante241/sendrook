// Container configuration and inherited headers (AC-11.a–c): the sidebar "Configure…" menu entry
// opening the Variables/Headers dialog with compare-and-swap save, the read-only inherited header
// rows of a request with translated origin and state, and Override/Disable through `request_edit`.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import {
  ID,
  arg,
  bootWorkspace,
  byTestId,
  callCount,
  defaultRequests,
  envSnapshot,
  errorInfo,
  kv,
  lastCall,
  menuItems,
  one,
  openMenu,
  openRequest,
  request,
  requestTab,
  row,
  toast,
  tr,
  variable,
  type Json,
  type MenuItem,
} from '../harness';
import { find, hasKey, settle, trCode } from '../m2/helpers';
import { AUTH, USERS, dialog, inherited, keyOfText, kvValue, lang, primaryButton, setValue } from './helpers';

function configureItem(items: MenuItem[]): MenuItem | undefined {
  return items.find((i) => i.id === 'configure' || i.id === 'ctx-configure');
}

async function configure(id: string): Promise<HTMLElement> {
  const { menu } = await openMenu(await row(id));
  const entry = configureItem(menuItems(menu));
  if (!entry) throw new Error(`no configure entry for ${id}`);
  await entry.action();
  return dialog('item-config-dialog');
}

/** The dialog's own Variables/Headers switch (not a KvTable's table/bulk toggle); M3B AC-10.d adds Auth after them. */
function segments(dlg: HTMLElement): HTMLButtonElement[] {
  const entries = (g: Element) => Array.from(g.querySelectorAll<HTMLButtonElement>('button, [role="tab"], [role="radio"]'));
  const group = Array.from(dlg.querySelectorAll<HTMLElement>('.segmented, [role="group"], [role="radiogroup"], [role="tablist"]')).find(
    (g) => !g.closest('[data-testid="kv-table"]') && entries(g).length >= 2,
  );
  if (!group) throw new Error('no Variables/Headers switch');
  return entries(group).slice(0, 2);
}

const CONFIG = {
  [ID.users]: { variables: [variable('team', 'core'), variable('pw', '', { prompt: true })], headers: [kv('X-Team', 'core')] },
};

describe('AC-11.a configure collections and folders', () => {
  it('AC-11.a collection and folder context menus have a translated "Configure…" entry', async () => {
    await bootWorkspace();
    expect(tr('en', 'sidebar-configure')).toBe('Configure…');
    for (const id of [ID.users, ID.auth]) {
      const { menu } = await openMenu(await row(id));
      const entry = configureItem(menuItems(menu));
      expect(entry, `configure on ${id}`).toBeDefined();
      expect(entry!.label).toBe(tr('en', 'sidebar-configure'));
    }
  });

  it('AC-11.a the dialog loads item_config_get and switches Variables/Headers, each a KvTable', async () => {
    await bootWorkspace({ itemConfigs: CONFIG, envSnapshot: envSnapshot({ revision: 5 }) });
    const dlg = await configure(ID.users);
    await waitFor(() => expect(callCount('item_config_get')).toBe(1));
    expect(arg(lastCall('item_config_get'), 'id')).toBe(ID.users);
    const [vars, headers] = segments(dlg);
    await fireEvent.click(vars);
    await waitFor(() => expect(kvValue(dlg, 'team').value).toBe('core'));
    const tables = new Set<Element>(byTestId('kv-table', dlg));
    await fireEvent.click(headers);
    await waitFor(() => expect(kvValue(dlg, 'X-Team').value).toBe('core'));
    for (const t of byTestId('kv-table', dlg)) tables.add(t);
    expect(tables.size).toBe(2);
  });

  it('AC-11.a Save sends exactly one item_config_set(id, variables, headers, expected_revision)', async () => {
    await bootWorkspace({ itemConfigs: CONFIG, envSnapshot: envSnapshot({ revision: 5 }) });
    const dlg = await configure(ID.users);
    await fireEvent.click(segments(dlg)[0]);
    const team = await waitFor(() => kvValue(dlg, 'team'));
    await setValue(team, 'platform');
    await settle();
    expect(callCount('item_config_set')).toBe(0);
    await fireEvent.click(primaryButton(dlg));
    await waitFor(() => expect(callCount('item_config_set')).toBe(1));
    await settle(50);
    expect(callCount('item_config_set')).toBe(1);
    const call = lastCall('item_config_set');
    expect(arg(call, 'id')).toBe(ID.users);
    expect(arg(call, 'expected_revision')).toBe(5);
    expect(call.variables).toEqual([
      expect.objectContaining({ key: 'team', value: 'platform' }),
      expect.objectContaining({ key: 'pw', prompt: true }),
    ]);
    expect(call.headers).toEqual([expect.objectContaining({ key: 'X-Team', value: 'core' })]);
  });

  it('AC-11.a a stale save shows a toast and reloads item_config_get', async () => {
    const ref: { world?: Json } = {};
    const booted = await bootWorkspace({
      itemConfigs: CONFIG,
      envSnapshot: envSnapshot({ revision: 5 }),
      handlers: {
        item_config_set: () => {
          ref.world.itemConfigs[ID.users] = { variables: [variable('team', 'fresh')], headers: [] };
          ref.world.envSnapshot = envSnapshot({ revision: 8 });
          throw errorInfo('vars.stale_revision');
        },
      },
    });
    ref.world = booted.world;
    const dlg = await configure(ID.users);
    await fireEvent.click(segments(dlg)[0]);
    await setValue(await waitFor(() => kvValue(dlg, 'team')), 'mine');
    await fireEvent.click(primaryButton(dlg));
    const t = await toast('vars.stale_revision');
    expect(t.textContent).toContain(trCode('en', 'vars.stale_revision'));
    await waitFor(() => expect(callCount('item_config_get')).toBeGreaterThanOrEqual(2));
    const now = await dialog('item-config-dialog');
    await waitFor(() => expect(kvValue(now, 'team').value).toBe('fresh'));
    expect(callCount('item_config_set')).toBe(1);
  });
});

const INHERITED = [
  inherited('X-Team', 'core', USERS, 'active'),
  inherited('Authorization', 'Bearer a', AUTH, 'overridden'),
  inherited('X-Trace', '1', AUTH, 'suppressed'),
];

async function inheritedRows(patch: Json = {}): Promise<HTMLElement[]> {
  const requests = { ...defaultRequests(), [ID.login]: request(ID.login, 'Đăng nhập', 'POST', 'https://api.x/login', { headers: [kv('Accept', 'x')] }) };
  await bootWorkspace({ requests, inheritedHeaders: { [ID.login]: INHERITED }, ...patch });
  await openRequest(ID.login, true);
  await requestTab('headers');
  const area = await find('inherited-headers');
  return waitFor(() => {
    const rows = byTestId('inherited-header-row', area);
    if (rows.length !== INHERITED.length) throw new Error(`${rows.length} inherited rows`);
    return rows;
  });
}

function rowOf(rows: HTMLElement[], name: string): HTMLElement {
  const r = rows.find((el) => (el.textContent ?? '').includes(name));
  if (!r) throw new Error(`no inherited row ${name}`);
  return r;
}

function cell(r: HTMLElement, testid: string): string {
  return (one(testid, r)?.textContent ?? '').trim();
}

function originTitle(r: HTMLElement): string {
  return one('inherited-origin', r)?.getAttribute('title') ?? '';
}

describe('AC-11.b inherited headers', () => {
  it('AC-11.b each inherited-header-row shows name, value and the translated origin', async () => {
    const rows = await inheritedRows();
    expect(arg(lastCall('request_inherited_headers'), 'id')).toBe(ID.login);
    expect(rows.map((r) => INHERITED.findIndex((h) => (r.textContent ?? '').includes(h.name)))).toEqual([0, 1, 2]);
    for (const h of INHERITED) expect(rowOf(rows, h.name).textContent).toContain(h.value);
    // The From cell shows the source name as written; its tooltip names the kind of source.
    expect(cell(rowOf(rows, 'X-Team'), 'inherited-origin')).toBe('Users');
    expect(originTitle(rowOf(rows, 'X-Team'))).toBe('Collection: Users');
    expect(originTitle(rowOf(rows, 'Authorization'))).toBe(tr('en', 'sent-origin-folder', { name: 'Xác thực' }));
    expect(tr('en', 'sent-origin-folder', { name: 'Auth' })).toBe('Folder: Auth');
  });

  it('AC-11.b origins follow vi and keep user names verbatim', async () => {
    const rows = await inheritedRows(lang('vi'));
    expect(originTitle(rowOf(rows, 'X-Team'))).toBe(tr('vi', 'sent-origin-collection', { name: 'Users' }));
    expect(originTitle(rowOf(rows, 'X-Trace'))).toBe(tr('vi', 'sent-origin-folder', { name: 'Xác thực' }));
    expect(cell(rowOf(rows, 'X-Trace'), 'inherited-origin')).toBe('Xác thực');
  });

  it('AC-11.b inherited-state names overridden and suppressed in translated words', async () => {
    const rows = await inheritedRows();
    const overridden = cell(rowOf(rows, 'Authorization'), 'inherited-state');
    const suppressed = cell(rowOf(rows, 'X-Trace'), 'inherited-state');
    expect(overridden).not.toBe('');
    expect(suppressed).not.toBe('');
    expect(overridden).not.toBe(suppressed);
    for (const text of [overridden, suppressed]) {
      const key = keyOfText('en', text);
      expect(key, `"${text}" comes from a locale message`).toBeDefined();
      expect(hasKey('vi', key!)).toBe(true);
    }
  });
});

describe('AC-11.c override and disable', () => {
  it('AC-11.c inherited-override appends an enabled request header with the same name and value', async () => {
    const rows = await inheritedRows();
    await fireEvent.click(one('inherited-override', rowOf(rows, 'X-Team'))!);
    await waitFor(() => expect(lastCall('request_edit')?.edit?.Headers).toBeDefined());
    const headers = lastCall('request_edit').edit.Headers as Json[];
    expect(arg(lastCall('request_edit'), 'id')).toBe(ID.login);
    expect(headers[0]).toMatchObject({ key: 'Accept', value: 'x' });
    expect(headers).toContainEqual(expect.objectContaining({ key: 'X-Team', value: 'core', enabled: true }));
    expect(callCount('request_send')).toBe(0);
  });

  it('AC-11.c inherited-disable appends a disabled request header with the same name', async () => {
    const rows = await inheritedRows();
    await fireEvent.click(one('inherited-disable', rowOf(rows, 'X-Team'))!);
    await waitFor(() => expect(lastCall('request_edit')?.edit?.Headers).toBeDefined());
    const headers = lastCall('request_edit').edit.Headers as Json[];
    expect(headers[0]).toMatchObject({ key: 'Accept', value: 'x' });
    expect(headers).toContainEqual(expect.objectContaining({ key: 'X-Team', enabled: false }));
    expect(callCount('request_send')).toBe(0);
  });
});
