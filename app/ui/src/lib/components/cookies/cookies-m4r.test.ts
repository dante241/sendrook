// Cookies as a Sheet (AC-22.a/b/f/g, AC-09.d): one table Domain · Name · Value · Path · Expires · Flags
// filtered by `cookies-search` (domain or name, case aside), + / − in the bar under it, the selected
// cookie edited in a FormRow card, Import JSON… / Export… through the file dialogs, Clear All asked in an
// Alert, Done last in the foot.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang, t } from '../../i18n';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { CookieRow, CookieSnapshot } from '../../bindings';
import { cookies } from '../../stores/cookies';
import { notify } from '../../stores/notify';
import CookiesDialog from './CookiesDialog.svelte';

type Json = any;

const picker = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: picker.open, save: picker.save }));

const settle = (ms = 30) => new Promise((r) => setTimeout(r, ms));
const byTestId = (id: string, root: ParentNode = document) =>
  Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const one = (id: string, root: ParentNode = document) => byTestId(id, root)[0] ?? null;
const count = (cmd: string) => calls(cmd as Json).length;
const last = (cmd: string): Json => calls(cmd as Json).at(-1);

async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(id, root);
    if (!el) throw new Error(`${id} not rendered`);
    return el;
  });
}

function cookie(domain: string, name: string, value: string, patch: Partial<CookieRow> = {}): CookieRow {
  return {
    domain,
    path: '/',
    name,
    value,
    expires: null,
    secure: false,
    http_only: false,
    same_site: null,
    host_only: true,
    persistent: false,
    ...patch,
  } as CookieRow;
}

let snap: CookieSnapshot;

beforeEach(() => {
  setLang('en');
  snap = {
    revision: 7,
    cookies: [
      cookie('cdn.example', 'theme', 'dark'),
      cookie('api.shop.example', 'sid', 'a1', { secure: true, http_only: true, same_site: 'Lax' }),
      cookie('api.shop.example', 'CSRF', 'z'),
    ],
  } as CookieSnapshot;
  const same = (c: CookieRow, d: string, p: string, n: string) => c.domain === d && c.path === p && c.name === n;
  const bump = (rows: CookieRow[]) => (snap = { revision: snap.revision + 1, cookies: rows } as CookieSnapshot);
  mockCommands({
    cookie_list: () => snap,
    cookie_set: (a: Json) => bump([...snap.cookies.filter((c) => !same(c, a.row.domain, a.row.path, a.row.name)), a.row]),
    cookie_delete: (a: Json) => bump(snap.cookies.filter((c) => !same(c, a.domain, a.path, a.name))),
    cookie_clear: () => bump([]),
    cookies_import: () => {
      bump([...snap.cookies, cookie('new.example', 'fresh', '1')]);
      return 1;
    },
    cookies_export: () => null,
  } as Json);
  picker.open.mockReset();
  picker.save.mockReset();
  notify.clear();
});

afterEach(() => cleanup());

async function mount(onclose: () => void = () => {}) {
  await cookies.load();
  render(CookiesDialog, { props: { onclose } });
  const dlg = await find('cookies-dialog');
  await waitFor(() => expect(byTestId('cookie-row', dlg)).toHaveLength(snap.cookies.length));
  return dlg;
}

const names = (dlg: HTMLElement) =>
  (byTestId('cookie-row', dlg) as HTMLTableRowElement[]).map((r) => r.cells[1].textContent?.trim());

async function search(value: string) {
  const input = (await find('cookies-search')) as HTMLInputElement;
  await fireEvent.input(input, { target: { value } });
}

describe('Cookies sheet', () => {
  it('is a Sheet with the six columns, + / − in a bottom bar, file buttons first and Done last in the foot', async () => {
    const dlg = await mount();
    expect(dlg.getAttribute('role')).toBe('dialog');
    expect(dlg.classList.contains('sheet')).toBe(true);
    const heads = Array.from(dlg.querySelectorAll('table.tbl thead th')).map((th) => th.textContent?.trim());
    expect(heads).toEqual(['Domain', 'Name', 'Value', 'Path', 'Expires', 'Flags']);
    const bar = dlg.querySelector('.bar.bot')!;
    expect(bar.contains(one('cookie-add'))).toBe(true);
    expect(bar.contains(one('cookie-remove'))).toBe(true);
    expect(one('cookies-count', dlg)!.textContent).toBe('3 cookies · 2 domains');
    const foot = Array.from(dlg.querySelectorAll<HTMLButtonElement>('.sheet-foot button'));
    expect(foot.map((b) => b.dataset.testid)).toEqual(['cookies-import', 'cookies-export', 'cookies-clear-all', 'cookies-done']);
    expect(foot.map((b) => b.textContent?.trim())).toEqual(['Import JSON…', 'Export…', 'Clear All…', 'Done']);
    expect(foot[2].classList.contains('danger')).toBe(true);
    expect(foot[3].classList.contains('def')).toBe(true);
  });

  it('lists rows sorted by domain and shows flags in words', async () => {
    const dlg = await mount();
    expect(names(dlg)).toEqual(['CSRF', 'sid', 'theme']);
    const sid = (byTestId('cookie-row', dlg) as HTMLTableRowElement[])[1];
    expect(sid.cells[5].textContent).toContain('Secure');
    expect(sid.cells[5].textContent).toContain('HttpOnly');
    expect(sid.cells[5].textContent).toBe('Secure, HttpOnly, Lax');
    expect(sid.cells[4].textContent).toBe('Session');
  });

  it('filters by domain or by name, case aside, and back to all when cleared', async () => {
    const dlg = await mount();
    const lists = count('cookie_list');
    await search('CDN');
    await waitFor(() => expect(names(dlg)).toEqual(['theme']));
    await search('csrf');
    await waitFor(() => expect(names(dlg)).toEqual(['CSRF']));
    await search('shop');
    await waitFor(() => expect(names(dlg)).toEqual(['CSRF', 'sid']));
    await search('');
    await waitFor(() => expect(names(dlg)).toEqual(['CSRF', 'sid', 'theme']));
    expect(count('cookie_list'), 'filtering is local, no reload').toBe(lists);
  });

  it('a search without match shows no row and the no-match Empty', async () => {
    const dlg = await mount();
    await search('zzz');
    await waitFor(() => expect(byTestId('cookie-row', dlg)).toHaveLength(0));
    const empty = one('cookies-empty', dlg)!;
    expect(empty.classList.contains('empty')).toBe(true);
    expect(empty.textContent).toBe(t('cookies-no-match'));
    expect((one('cookie-remove', dlg) as HTMLButtonElement).disabled).toBe(true);
  });

  it('selects the first row, a click moves the selection and − removes the selected cookie', async () => {
    const dlg = await mount();
    const rows = () => byTestId('cookie-row', dlg);
    expect(rows()[0].classList.contains('on')).toBe(true);
    await fireEvent.click(rows()[2]);
    expect(rows()[2].classList.contains('on')).toBe(true);
    expect(rows()[0].classList.contains('on')).toBe(false);
    expect(((await find('cookie-value', dlg)) as HTMLInputElement).value).toBe('dark');
    await fireEvent.click(one('cookie-remove', dlg)!);
    await waitFor(() => expect(count('cookie_delete')).toBe(1));
    expect(last('cookie_delete')).toMatchObject({ domain: 'cdn.example', path: '/', name: 'theme', expectedRevision: 7 });
    await waitFor(() => expect(names(dlg)).toEqual(['CSRF', 'sid']));
  });

  it('arrow keys on the table move the selection', async () => {
    const dlg = await mount();
    const table = await find('cookies-table', dlg);
    await fireEvent.keyDown(table, { key: 'ArrowDown' });
    expect(byTestId('cookie-row', dlg)[1].classList.contains('on')).toBe(true);
    await fireEvent.keyDown(table, { key: 'ArrowUp' });
    await fireEvent.keyDown(table, { key: 'ArrowUp' });
    expect(byTestId('cookie-row', dlg)[0].classList.contains('on')).toBe(true);
  });

  it('the edit card sends a changed value and a flag of the selected cookie', async () => {
    const dlg = await mount();
    await fireEvent.click(byTestId('cookie-row', dlg)[1]);
    const card = await find('cookie-editor', dlg);
    expect(card.classList.contains('box')).toBe(true);
    expect(card.querySelectorAll('.frow').length).toBe(2);
    const value = one('cookie-value', card) as HTMLInputElement;
    await fireEvent.change(value, { target: { value: 'b2' } });
    await waitFor(() => expect(count('cookie_set')).toBe(1));
    expect(last('cookie_set').row).toMatchObject({ domain: 'api.shop.example', name: 'sid', value: 'b2', secure: true });
    const secure = (await find('cookie-secure', dlg)) as HTMLInputElement;
    expect(secure.checked).toBe(true);
    await fireEvent.click(secure);
    await waitFor(() => expect(count('cookie_set')).toBe(2));
    expect(last('cookie_set').row).toMatchObject({ name: 'sid', value: 'b2', secure: false, http_only: true });
  });

  it('+ opens the add card; Save sends the new cookie once and selects it', async () => {
    const dlg = await mount();
    await fireEvent.click(one('cookie-add', dlg)!);
    const card = await find('cookie-new', dlg);
    const save = one('cookie-save', card) as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    const [domain, path, name, value] = Array.from(card.querySelectorAll<HTMLInputElement>('input'));
    expect(document.activeElement).toBe(domain);
    expect(path.value).toBe('/');
    await fireEvent.input(domain, { target: { value: 'new.test' } });
    await fireEvent.input(name, { target: { value: 'token' } });
    await fireEvent.input(value, { target: { value: 'abc' } });
    await fireEvent.click(save);
    await waitFor(() => expect(count('cookie_set')).toBe(1));
    expect(last('cookie_set').row).toMatchObject({ domain: 'new.test', path: '/', name: 'token', value: 'abc' });
    await waitFor(() => expect(names(dlg)).toEqual(['CSRF', 'sid', 'theme', 'token']));
    expect(one('cookie-new', dlg)).toBeNull();
    expect(byTestId('cookie-row', dlg)[3].classList.contains('on')).toBe(true);
  });

  it('Clear All asks in an Alert: Cancel clears nothing, confirming clears all once', async () => {
    const dlg = await mount();
    await fireEvent.click(one('cookies-clear-all', dlg)!);
    const alert = await find('cookies-clear-alert');
    expect(alert.getAttribute('role')).toBe('alertdialog');
    expect(alert.textContent).toContain(t('cookies-clear-body'));
    await fireEvent.click(one('cookies-clear-cancel', alert)!);
    await waitFor(() => expect(one('cookies-clear-alert')).toBeNull());
    await settle();
    expect(count('cookie_clear')).toBe(0);
    await fireEvent.click(one('cookies-clear-all', dlg)!);
    await fireEvent.click(one('cookies-clear-confirm', await find('cookies-clear-alert'))!);
    await waitFor(() => expect(count('cookie_clear')).toBe(1));
    expect(last('cookie_clear')).toMatchObject({ domain: null, expectedRevision: 7 });
    await waitFor(() => expect(byTestId('cookie-row', dlg)).toHaveLength(0));
    expect(one('cookies-empty', dlg)!.textContent).toBe(t('cookies-empty'));
    expect((one('cookies-clear-all', dlg) as HTMLButtonElement).disabled).toBe(true);
  });

  it('Import JSON… reads the picked file into the jar and says how many; a cancelled pick sends nothing', async () => {
    const dlg = await mount();
    picker.open.mockResolvedValueOnce(null);
    await fireEvent.click(one('cookies-import', dlg)!);
    await settle();
    expect(count('cookies_import')).toBe(0);

    picker.open.mockResolvedValueOnce('/tmp/jar.json');
    await fireEvent.click(one('cookies-import', dlg)!);
    await waitFor(() => expect(count('cookies_import')).toBe(1));
    expect(last('cookies_import')).toEqual({ path: '/tmp/jar.json' });
    expect(picker.open.mock.calls.at(-1)![0]).toMatchObject({ multiple: false, directory: false, filters: [{ extensions: ['json'] }] });
    await waitFor(() => expect(names(dlg)).toContain('fresh'));
    await waitFor(() => expect(get(notify.current)).toMatchObject({ key: 'cookies-imported', args: { count: 1 } }));
  });

  it('Export… writes the jar where the user saves; off when the jar is empty', async () => {
    const dlg = await mount();
    picker.save.mockResolvedValueOnce(null);
    await fireEvent.click(one('cookies-export', dlg)!);
    await settle();
    expect(count('cookies_export')).toBe(0);

    picker.save.mockResolvedValueOnce('/tmp/out.json');
    await fireEvent.click(one('cookies-export', dlg)!);
    await waitFor(() => expect(count('cookies_export')).toBe(1));
    expect(last('cookies_export')).toEqual({ path: '/tmp/out.json' });
    expect(picker.save.mock.calls.at(-1)![0]).toMatchObject({ defaultPath: 'cookies.json', filters: [{ extensions: ['json'] }] });
    await waitFor(() => expect(get(notify.current)).toMatchObject({ key: 'cookies-exported', args: { count: 3 } }));

    snap = { revision: snap.revision + 1, cookies: [] } as CookieSnapshot;
    await cookies.load();
    await waitFor(() => expect((one('cookies-export', dlg) as HTMLButtonElement).disabled).toBe(true));
  });

  it('Escape and Done close the sheet', async () => {
    const onclose = vi.fn();
    const dlg = await mount(onclose);
    await fireEvent.keyDown(dlg, { key: 'Escape' });
    expect(onclose).toHaveBeenCalledTimes(1);
    await fireEvent.click(one('cookies-done', dlg)!);
    expect(onclose).toHaveBeenCalledTimes(2);
  });
});
