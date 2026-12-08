// Cookie jar in the GUI (AC-16.a–d): the `cookies-open` button beside Send and palette command (needs
// a workspace), the Cookies dialog grouped by sorted domain with compare-and-swap edit / delete / clear
// (clear asks first), reload on `cookies://changed` and on `cookies.stale_revision`. Visual
// consistency (AC-16.d) is [manual].

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { COMMAND_IDS, availability, executeCommand } from '../../../src/lib/commands';
import { ID, arg, byTestId, callCount, emitEvent, lastCall, one, openRequest, toast, userSettings, type Json } from '../harness';
import { activate, find, openPalette, paletteInput, query, settle, trCode, waitOption } from '../m2/helpers';
import { confirmTopDialog, dialog, openDialogCount, setValue } from '../m3/helpers';
import { bootM3b, cookie, expectLocaleParity, messagesIn, visibleText } from './helpers';

const JAR = {
  revision: 4,
  cookies: [
    cookie('b.test', 'sid', 'bbb', {
      secure: true,
      http_only: true,
      persistent: true,
      expires: '2030-05-06T07:08:09Z',
    }),
    cookie('a.test', 'theme', 'dark', { path: '/app' }),
    cookie('a.test', 'lang', 'vi'),
  ],
};

async function cookiesDialog(jar: Json = JAR, extra: Json = {}): Promise<HTMLElement> {
  await bootM3b({ cookies: structuredClone(jar), extra });
  await executeCommand('cookies-open' as never);
  const dlg = await dialog('cookies-dialog');
  await waitFor(() => expect(byTestId('cookie-row', dlg).length).toBe(jar.cookies.length));
  return dlg;
}

function rowOf(dlg: HTMLElement, name: string): HTMLElement {
  const r = byTestId('cookie-row', dlg).find((el) => visibleText(el).includes(name));
  if (!r) throw new Error(`no cookie-row ${name}`);
  return r;
}

function domainOf(dlg: HTMLElement, domain: string): HTMLElement {
  const d = byTestId('cookie-domain', dlg).find((el) => (el.textContent ?? '').includes(domain));
  if (!d) throw new Error(`no cookie-domain ${domain}`);
  return d;
}

/** `testid` inside `scope`, else the first one in the dialog after `scope`. */
function control(dlg: HTMLElement, scope: HTMLElement, testid: string): HTMLElement {
  const inside = one(testid, scope);
  if (inside) return inside;
  const after = byTestId(testid, dlg).find((el) => scope.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING);
  if (!after) throw new Error(`no ${testid} for scope`);
  return after;
}

function before(a: Element, b: Element): boolean {
  return Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
}

describe('AC-16.a opening the dialog', () => {
  it('ac16_a_cookies_button_beside_send', async () => {
    await bootM3b({ cookies: JAR });
    await openRequest(ID.list, true);
    const send = await find('send-button');
    const open = await find('cookies-open');
    // Beside Send: both live in the same toolbar (siblings or one wrapper apart).
    const shared = send.parentElement!.contains(open) || send.parentElement!.parentElement!.contains(open);
    expect(shared).toBe(true);
    await fireEvent.click(open);
    await dialog('cookies-dialog');
    await waitFor(() => expect(callCount('cookie_list')).toBeGreaterThan(0));
  });

  it('ac16_a_palette_command_opens_dialog', async () => {
    expect(COMMAND_IDS as readonly string[]).toContain('cookies-open');
    await bootM3b({ cookies: JAR });
    expect(availability('cookies-open' as never).enabled).toBe(true);
    await openPalette();
    await query('>');
    const option = await waitOption('cookies-open');
    expect(option.getAttribute('aria-disabled')).not.toBe('true');
    await activate(option);
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    await dialog('cookies-dialog');
  });

  it('ac16_a_disabled_without_workspace', async () => {
    await bootM3b(
      {
        cookies: JAR,
        world: { settings: userSettings({ recent_workspaces: [] }) },
      },
      { workspace: false },
    );
    await waitFor(() => expect(availability('cookies-open' as never).enabled).toBe(false));
    await openPalette();
    await query('>');
    const option = await waitOption('cookies-open');
    expect(option.getAttribute('aria-disabled')).toBe('true');
    await executeCommand('cookies-open' as never);
    await settle(50);
    expect(one('cookies-dialog')).toBeNull();
    expect(callCount('cookie_list')).toBe(0);
  });
});

describe('AC-16.b listing and editing', () => {
  it('ac16_b_rows_grouped_by_sorted_domain', async () => {
    const dlg = await cookiesDialog();
    const domains = byTestId('cookie-domain', dlg).map((d) => (d.textContent ?? '').trim());
    expect(domains.length).toBe(2);
    expect(domains[0]).toContain('a.test');
    expect(domains[1]).toContain('b.test');
    const a = domainOf(dlg, 'a.test');
    const b = domainOf(dlg, 'b.test');
    for (const name of ['theme', 'lang']) {
      const r = rowOf(dlg, name);
      expect(before(a, r) || a.contains(r)).toBe(true);
      expect(before(r, b)).toBe(true);
    }
    const sid = rowOf(dlg, 'sid');
    expect(before(b, sid) || b.contains(sid)).toBe(true);

    const theme = visibleText(rowOf(dlg, 'theme'));
    for (const part of ['theme', 'dark', '/app']) expect(theme).toContain(part);
    const sidText = visibleText(sid);
    for (const part of ['sid', 'bbb', '2030']) expect(sidText).toContain(part);
    // Flags (Secure / HttpOnly / persistent) are shown in words the plain cookie does not carry.
    const plain = new Set(messagesIn('en', visibleText(rowOf(dlg, 'lang'))));
    expect(messagesIn('en', sidText).filter((id) => !plain.has(id)).length).toBeGreaterThan(0);
  });

  it('ac16_b_edit_value_cookie_set_once', async () => {
    const dlg = await cookiesDialog();
    const r = rowOf(dlg, 'theme');
    const value = control(dlg, r, 'cookie-value') as HTMLInputElement;
    await setValue(value, 'light');
    const save = one('cookie-save', r) ?? one('cookie-save', dlg);
    if (save) await fireEvent.click(save);
    await waitFor(() => expect(callCount('cookie_set')).toBe(1));
    await settle(50);
    expect(callCount('cookie_set')).toBe(1);
    const call = lastCall('cookie_set');
    expect(arg(call, 'expected_revision')).toBe(4);
    expect(call.row).toMatchObject({
      domain: 'a.test',
      path: '/app',
      name: 'theme',
      value: 'light',
    });
  });

  it('ac16_b_delete', async () => {
    const dlg = await cookiesDialog();
    await fireEvent.click(control(dlg, rowOf(dlg, 'lang'), 'cookie-delete'));
    await waitFor(() => expect(callCount('cookie_delete')).toBe(1));
    const call = lastCall('cookie_delete');
    expect(call).toMatchObject({ domain: 'a.test', path: '/', name: 'lang' });
    expect(arg(call, 'expected_revision')).toBe(4);
  });

  it('ac16_b_clear_domain_confirm', async () => {
    const dlg = await cookiesDialog();
    const dialogs = openDialogCount();
    await fireEvent.click(control(dlg, domainOf(dlg, 'b.test'), 'cookie-clear-domain'));
    await settle(50);
    expect(callCount('cookie_clear')).toBe(0);
    await confirmTopDialog(dialogs);
    await waitFor(() => expect(callCount('cookie_clear')).toBe(1));
    expect(lastCall('cookie_clear').domain).toBe('b.test');
    expect(arg(lastCall('cookie_clear'), 'expected_revision')).toBe(4);
  });

  it('ac16_b_clear_all_confirm', async () => {
    const dlg = await cookiesDialog();
    const dialogs = openDialogCount();
    await fireEvent.click(await find('cookie-clear-all', dlg));
    await settle(50);
    expect(callCount('cookie_clear')).toBe(0);
    await confirmTopDialog(dialogs);
    await waitFor(() => expect(callCount('cookie_clear')).toBe(1));
    expect(lastCall('cookie_clear').domain ?? null).toBeNull();
    expect(arg(lastCall('cookie_clear'), 'expected_revision')).toBe(4);
  });

  it('ac16_b_clear_cancel_clears_nothing', async () => {
    const dlg = await cookiesDialog();
    await fireEvent.click(await find('cookie-clear-all', dlg));
    await fireEvent.click(await find('confirm-cancel'));
    await settle(50);
    expect(callCount('cookie_clear')).toBe(0);
    expect(one('confirm-dialog')).toBeNull();
    expect(byTestId('cookie-row', dlg).length).toBeGreaterThan(0);
  });
});

describe('AC-16.c reloads', () => {
  it('ac16_c_changed_event_reloads', async () => {
    const dlg = await cookiesDialog();
    const lists = callCount('cookie_list');
    await emitEvent('cookies://changed', { revision: 5 });
    await waitFor(() => expect(callCount('cookie_list')).toBeGreaterThan(lists));
    expect(one('cookies-dialog')).toBe(dlg);
  });

  it('ac16_c_stale_revision_toast_reload', async () => {
    const fresh = {
      revision: 9,
      cookies: [cookie('a.test', 'theme', 'fresh', { path: '/app' })],
    };
    let served = JAR;
    const dlg = await cookiesDialog(JAR, {
      cookie_list: () => served,
      cookie_set: () => {
        served = fresh;
        throw {
          code: 'cookies.stale_revision',
          message: 'cookies.stale_revision message',
          detail: {},
        };
      },
    });
    const lists = callCount('cookie_list');
    await setValue(control(dlg, rowOf(dlg, 'theme'), 'cookie-value') as HTMLInputElement, 'mine');
    const save = one('cookie-save', rowOf(dlg, 'theme')) ?? one('cookie-save', dlg);
    if (save) await fireEvent.click(save);
    const t = await toast('cookies.stale_revision');
    expect(trCode('en', 'cookies.stale_revision')).not.toBe('cookies.stale_revision');
    expect(t.textContent).toContain(trCode('en', 'cookies.stale_revision'));
    await waitFor(() => expect(callCount('cookie_list')).toBeGreaterThan(lists));
    await waitFor(() => expect(byTestId('cookie-row', dlg).length).toBe(1));
    expect(visibleText(dlg)).toContain('fresh');
    expect(callCount('cookie_set')).toBe(1);
  });
});

describe('AC-16.d strings', () => {
  it('ac16_d_cookies_strings_en_vi', () => {
    expectLocaleParity('cookies.ftl');
  });
});
