// Settings › Privacy › Trusted workspaces, in the settings window booted through `?view=settings`:
// two columns (name + muted mono root in one cell, trusted date), row selection, one Revoke Trust
// button under the table saving the list without the selected entry, `settings://changed`, the empty
// state, the stale-revision error card + reload, and the `settings-trusted-*` strings.
//
// | Clause  | Tests |
// | AC-31.a | ac31_a_two_columns_name_root_and_date |
// | AC-31.b | ac31_b_select_then_revoke_saves_without_it |
// | AC-31.c | ac31_c_settings_changed_adds_a_row |
// | AC-31.d | ac31_d_empty_state, ac31_d_stale_revision_card_and_reload |
// | AC-28.b | ac28_b_trusted_keys_en_vi_parity |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { mockWindows } from '@tauri-apps/api/mocks';
import { describe, expect, it } from 'vitest';
import { appInfo, errorInfo, themeCatalog, tr, userSettings, type Json } from '../harness';
import { bootEntry, find, load, text } from '../m4r/helpers';
import { keys, source } from './helpers';

const entry = (id: string, root: string, ms: number) => ({ id, root, trusted_unix_ms: ms });
const SHOP = entry('01HXACCEPTTRUST0000000SHOP', '/Users/demo/Projects/storefront', Date.UTC(2025, 2, 14, 12));
const PAY = entry('01HXACCEPTTRUST00000000PAY', '/Users/demo/work/payments-api', Date.UTC(2024, 10, 2, 12));
const DOCS = entry('01HXACCEPTTRUST0000000DOCS', '/srv/repos/docs-site', Date.UTC(2026, 0, 20, 12));

interface World {
  trusted: Json[];
  revision: number;
  stale: boolean;
}

let ipc: Json;

const all = (id: string, root: ParentNode = document) => Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));

async function privacy(trusted: Json[], stale = false): Promise<World> {
  const w: World = { trusted, revision: 3, stale };
  const settings = () => userSettings({ onboarding_seen: true, trusted_workspaces: w.trusted });
  await bootEntry('?view=settings', async () => {
    ipc = await load<Json>('test/ipc-mock.ts');
    mockWindows('settings');
    ipc.mockCommands({
      app_info: () => appInfo(),
      window_has_main: () => true,
      theme_list: () => themeCatalog(),
      settings_get: () => ({ settings: settings(), revision: w.revision }),
      settings_set: (a: Json) => {
        if (w.stale && a.settings.trusted_workspaces.length < w.trusted.length) {
          w.revision = 7;
          throw errorInfo('settings.stale_revision', {});
        }
        w.trusted = a.settings.trusted_workspaces;
        w.revision += 1;
        return { settings: settings(), revision: w.revision };
      },
    });
  });
  const nav = await waitFor(() => {
    const el = Array.from(document.querySelectorAll<HTMLElement>('nav a, nav button, nav [role="tab"], nav li')).find((e) => text(e) === 'Privacy');
    if (!el) throw new Error('no Privacy nav item');
    return el;
  });
  await fireEvent.click(nav);
  await waitFor(() => expect(all('settings-trusted-table').length + all('settings-trusted-empty').length).toBeGreaterThan(0), { timeout: 3000 });
  return w;
}

const rows = () => all('settings-trusted-row');
const rowOf = (e: Json) => rows().find((r) => text(r).includes(e.root));
const revoke = () => all('settings-trusted-revoke')[0] as HTMLButtonElement;
const cells = (r: HTMLElement) => Array.from(r.querySelectorAll<HTMLElement>('td, [role="cell"], [role="gridcell"]'));

describe('trusted workspaces', () => {
  it('ac31_a_two_columns_name_root_and_date', async () => {
    await privacy([SHOP, PAY]);
    const table = await find('settings-trusted-table');
    const heads = Array.from(table.querySelectorAll('th, [role="columnheader"]')).map((h) => text(h));
    expect(heads).toEqual(['Trusted workspaces (scripts may run)', 'Trusted']);
    await waitFor(() => expect(rows()).toHaveLength(2));
    for (const [e, name, year] of [
      [SHOP, 'storefront', '2025'],
      [PAY, 'payments-api', '2024'],
    ] as const) {
      const [first, second, ...more] = cells(rowOf(e)!);
      expect(more).toHaveLength(0);
      expect(text(first)).toContain(name);
      const root = Array.from(first.querySelectorAll<HTMLElement>('*')).find((el) => text(el) === e.root);
      expect(root?.classList.contains('mono') && root.classList.contains('dim')).toBe(true);
      expect(text(second)).toContain(year);
    }
  });

  it('ac31_b_select_then_revoke_saves_without_it', async () => {
    await privacy([SHOP, PAY, DOCS]);
    await waitFor(() => expect(rows()).toHaveLength(3));
    expect(all('settings-trusted-revoke')).toHaveLength(1);
    expect(revoke().disabled).toBe(true);
    await fireEvent.click(rowOf(PAY)!);
    await waitFor(() => expect(rowOf(PAY)!.getAttribute('aria-selected')).toBe('true'));
    expect(revoke().disabled).toBe(false);
    await fireEvent.click(revoke());
    await waitFor(() => expect(ipc.calls('settings_set')).toHaveLength(1));
    const sent = ipc.calls('settings_set')[0];
    expect(sent.expectedRevision).toBe(3);
    expect(sent.settings.trusted_workspaces).toEqual([SHOP, DOCS]);
    await waitFor(() => expect(rowOf(PAY)).toBeUndefined());
  });

  it('ac31_c_settings_changed_adds_a_row', async () => {
    await privacy([SHOP]);
    await waitFor(() => expect(rows()).toHaveLength(1));
    await ipc.emitEvent('settings://changed', {
      settings: userSettings({ onboarding_seen: true, trusted_workspaces: [SHOP, DOCS] }),
      revision: 9,
    });
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(text(rowOf(DOCS)!)).toContain('docs-site');
  });

  it('ac31_d_empty_state', async () => {
    await privacy([]);
    await find('settings-trusted-empty');
    expect(rows()).toHaveLength(0);
  });

  it('ac31_d_stale_revision_card_and_reload', async () => {
    await privacy([SHOP, PAY], true);
    await waitFor(() => expect(rows()).toHaveLength(2));
    const gets = ipc.calls('settings_get').length;
    await fireEvent.click(rowOf(SHOP)!);
    await waitFor(() => expect(revoke().disabled).toBe(false));
    await fireEvent.click(revoke());
    const alert = await waitFor(() => {
      const a = document.querySelector<HTMLElement>('[role="alert"]');
      if (!a) throw new Error('no alert');
      return a;
    });
    expect(text(alert)).toContain(tr('en', 'settings-stale_revision'));
    await waitFor(() => expect(ipc.calls('settings_get').length).toBeGreaterThan(gets));
  });

  it('ac28_b_trusted_keys_en_vi_parity', () => {
    const en = keys('en').filter((k) => k.startsWith('settings-trusted-'));
    const vi = keys('vi').filter((k) => k.startsWith('settings-trusted-'));
    expect(en.length).toBeGreaterThan(0);
    expect(new Set(vi)).toEqual(new Set(en));
    for (const k of en) {
      expect(source('en', k)).not.toContain('\u2014');
      expect(source('vi', k)).not.toContain('\u2014');
    }
  });
});
