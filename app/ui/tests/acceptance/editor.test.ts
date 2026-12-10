// Request editor: URL bar ⇄ params, cURL paste, key-value table, bulk text,
// header suggestions, automatic headers (AC-04.h, AC-05.h, AC-06.*).

import { fireEvent, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import {
  ID,
  MAC,
  arg,
  bootWorkspace,
  byTestId,
  callCount,
  calls,
  contextMenu,
  dataTransfer,
  emitEvent,
  kv,
  lastCall,
  openRequest,
  request,
  reveal,
  showAutoHeaders,
  tr,
  typeInto,
  defaultRequests,
  defaultWorld,
  type Json,
} from './harness';

function edits(kind: string): Json[] {
  return (calls('request_edit' as never) as Json[])
    .map((a) => a.edit)
    .filter((e) => e && kind in e)
    .map((e) => e[kind]);
}

function kvRow(key: string, section?: HTMLElement): HTMLElement {
  const root = section ?? document;
  const r = byTestId('kv-row', root).find((el) => el.dataset.key === key);
  if (!r) throw new Error(`kv-row ${key} not rendered`);
  return r;
}

/** A suggestion's label, without the usual-value hint some header names carry. */
function suggestLabel(el: HTMLElement): string | undefined {
  const hint = el.querySelector('.kbd')?.textContent ?? '';
  return el.textContent?.replace(hint, '').trim();
}

async function urlInput(): Promise<HTMLInputElement> {
  return (await screen.findByTestId('url-input')) as HTMLInputElement;
}

async function setUrl(value: string) {
  const input = await urlInput();
  await typeInto(input, value);
  await fireEvent.keyDown(input, { key: 'Enter' });
  await fireEvent.blur(input);
}

function paste(el: HTMLElement, text: string) {
  return fireEvent.paste(el, {
    clipboardData: { getData: (type: string) => (type.startsWith('text') ? text : ''), types: ['text/plain'] },
  });
}

describe('request editor', () => {
  it('ac04_h_url_bar_and_params_table_use_request_edit', async () => {
    const r = request(ID.list, 'List users', 'GET', 'https://api.x/users/:id', {
      path_params: [kv('id', '')],
    });
    await bootWorkspace({ requests: { ...defaultRequests(), [ID.list]: r } });
    await openRequest(ID.list, true);
    await setUrl('https://api.x/users/:id?page=2');
    await waitFor(() => expect(edits('Url')).toContain('https://api.x/users/:id?page=2'));
    await waitFor(async () => expect((await urlInput()).value).toBe('https://api.x/users/:id?page=2'));

    const page = await waitFor(() => kvRow('page'));
    await fireEvent.click(within(page).getByTestId('kv-toggle'));
    await waitFor(() => {
      const last = edits('Params').at(-1);
      expect(last).toEqual([expect.objectContaining({ key: 'page', value: '2', enabled: false })]);
    });
    await waitFor(async () => expect((await urlInput()).value).toBe('https://api.x/users/:id'));

    const pathRows = byTestId('path-param-row');
    expect(pathRows.map((p) => p.dataset.name)).toContain('id');
  });

  it('ac05_h_paste_curl_imports_other_text_edits_url', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    const input = await urlInput();
    const curl = `curl 'https://h/p?x=1' -X POST -H 'Content-Type: application/json' --data-raw '{"a":1}' -k`;
    await paste(input, `  ${curl}`);
    await waitFor(() => expect(lastCall('request_import_curl')).toMatchObject({ id: ID.list }));
    expect(String(arg(lastCall('request_import_curl'), 'text')).trim()).toBe(curl);
    expect(edits('Url').some((u: string) => u.startsWith('curl'))).toBe(false);

    const before = callCount('request_import_curl');
    await paste(input, 'https://h/other');
    await setUrl('https://h/other');
    await waitFor(() => expect(edits('Url')).toContain('https://h/other'));
    expect(callCount('request_import_curl')).toBe(before);
  });

  it('ac06_a_header_rows_toggle_describe_reorder', async () => {
    const r = request(ID.list, 'List users', 'GET', 'https://api.x/users', {
      headers: [kv('A', '1'), kv('B', '2'), kv('C', '3')],
    });
    await bootWorkspace({ requests: { ...defaultRequests(), [ID.list]: r } });
    await openRequest(ID.list, true);
    await reveal('kv-row');
    await waitFor(() => kvRow('B'));

    await fireEvent.click(within(kvRow('B')).getByTestId('kv-toggle'));
    await waitFor(() =>
      expect(edits('Headers').at(-1)).toEqual([
        expect.objectContaining({ key: 'A', value: '1', enabled: true }),
        expect.objectContaining({ key: 'B', value: '2', enabled: false }),
        expect.objectContaining({ key: 'C', value: '3', enabled: true }),
      ]),
    );

    // The description column appears once "Add description" is picked from the row's menu.
    expect(within(kvRow('A')).queryByTestId('kv-description')).toBeNull();
    await contextMenu(kvRow('A'), 'kv-describe');
    await typeInto(await waitFor(() => within(kvRow('A')).getByTestId('kv-description')), 'first');
    await fireEvent.blur(within(kvRow('A')).getByTestId('kv-description'));
    await waitFor(() =>
      expect(edits('Headers').at(-1)[0]).toEqual(expect.objectContaining({ key: 'A', description: 'first' })),
    );

    const dt = dataTransfer();
    await fireEvent.dragStart(within(kvRow('C')).getByTestId('kv-drag-handle'), { dataTransfer: dt });
    await fireEvent.dragOver(kvRow('A'), { dataTransfer: dt });
    await fireEvent.drop(kvRow('A'), { dataTransfer: dt });
    await waitFor(() =>
      expect(edits('Headers').at(-1).map((h: Json) => h.key)).toEqual(['C', 'A', 'B']),
    );
  });

  it('ac06_b_bulk_text_becomes_rows', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    // Params and headers are stacked, each with its own Table / Bulk edit switch: switch the same table back.
    const toggle = await reveal('bulk-toggle');
    await fireEvent.click(toggle);
    const text = await screen.findByTestId('bulk-text');
    await typeInto(text, 'A: 1\n// B: 2');
    await fireEvent.blur(text);
    await fireEvent.click(within(text.closest('[data-testid="kv-table"]') as HTMLElement).getByTestId('table-toggle'));
    await waitFor(() => expect(arg(lastCall('request_bulk_from_text'), 'text')).toBe('A: 1\n// B: 2'));
    await waitFor(() =>
      expect(
        edits('Headers')
          .concat(edits('Params'))
          .some(
            (rows: Json[]) =>
              rows.length === 2 &&
              rows[0].key === 'A' &&
              rows[0].value === '1' &&
              rows[0].enabled === true &&
              rows[1].key === 'B' &&
              rows[1].value === '2' &&
              rows[1].enabled === false,
          ),
      ).toBe(true),
    );
  });

  it('ac06_c_header_name_and_mime_suggestions', async () => {
    // The trailing "new row" is not a contract row; type into an existing header name instead.
    const r = request(ID.list, 'List users', 'GET', 'https://api.x/users', { headers: [kv('X-A', '1')] });
    await bootWorkspace({ requests: { ...defaultRequests(), [ID.list]: r } });
    await openRequest(ID.list, true);
    await reveal('kv-row');
    const [nameInput, valueInput] = Array.from(
      (await waitFor(() => kvRow('X-A'))).querySelectorAll<HTMLInputElement>('input:not([type=checkbox])'),
    );
    await typeInto(nameInput, 'Con');
    const names = await waitFor(() => {
      const items = byTestId('header-suggest-item');
      if (!items.length) throw new Error('no suggestions');
      return items.map(suggestLabel);
    });
    expect(names).toContain('Content-Type');
    const contentType = byTestId('header-suggest-item').find((i) => suggestLabel(i) === 'Content-Type')!;
    await fireEvent.mouseDown(contentType);
    await fireEvent.click(contentType);

    const row = await waitFor(() => kvRow('Content-Type'));
    const value =
      Array.from(row.querySelectorAll<HTMLInputElement>('input:not([type=checkbox])'))[1] ?? valueInput;
    await typeInto(value, 'app');
    await waitFor(() =>
      expect(byTestId('header-suggest-item').map(suggestLabel)).toContain('application/json'),
    );
  });

  it('ac06_d_auto_headers_shown_muted', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    await showAutoHeaders();
    await reveal('auto-header-row');
    const auto = (name: string) => byTestId('auto-header-row').find((r) => r.dataset.name === name);
    await waitFor(() => expect(auto('User-Agent')).toBeTruthy());
    expect(auto('User-Agent')!.textContent).toContain('sendrook/0.1.0');
    expect(auto('Accept')!.textContent).toContain('*/*');
    expect(auto('Host')).toBeTruthy();
    expect(lastCall('request_auto_headers')).toMatchObject({ id: ID.list });
  });

  it('ac06_e_toggle_auto_accept_edits_disabled_list', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    await showAutoHeaders();
    await reveal('auto-header-row');
    const accept = await waitFor(() => {
      const r = byTestId('auto-header-row').find((el) => el.dataset.name === 'Accept');
      if (!r) throw new Error('no Accept row');
      return r;
    });
    const toggle = within(accept).queryByTestId('kv-toggle') ?? accept.querySelector('input[type=checkbox], button')!;
    await fireEvent.click(toggle);
    await waitFor(() => expect(edits('DisabledAutoHeaders').at(-1)).toEqual(['Accept']));
  });

  it('ac06_f_overridden_auto_header_marked', async () => {
    const world = defaultWorld();
    world.autoHeaders = world.autoHeaders.map((h: Json) =>
      h.name === 'User-Agent' ? { ...h, overridden: true } : h,
    );
    world.requests[ID.list].headers = [kv('user-agent', 'x')];
    await bootWorkspace(world);
    await openRequest(ID.list, true);
    await showAutoHeaders();
    await reveal('auto-header-row');
    const ua = await waitFor(() => {
      const r = byTestId('auto-header-row').find((el) => el.dataset.name === 'User-Agent');
      if (!r) throw new Error('no UA row');
      return r;
    });
    expect(ua.hasAttribute('data-overridden')).toBe(true);
    const accept = byTestId('auto-header-row').find((el) => el.dataset.name === 'Accept')!;
    expect(accept.hasAttribute('data-overridden')).toBe(false);
  });

  it('send_button_commits_url_then_sends_and_cancels', async () => {
    const base = defaultRequests()[ID.list];
    const order: string[] = [];
    await bootWorkspace({
      handlers: {
        // The engine takes a moment to apply the edit: the send must wait for it, not race it.
        request_edit: async (a: Json) => {
          await new Promise((r) => setTimeout(r, 30));
          order.push(`saved ${a.edit.Url}`);
          return { request: { ...base, url: a.edit.Url ?? base.url }, dirty: true, conflict: null };
        },
        request_send: () => {
          order.push('send');
          return null;
        },
      },
    });
    await openRequest(ID.list, true);
    const button = await screen.findByTestId('send-button');
    expect(button.textContent).toContain(tr('en', 'editor-send'));
    expect(button.textContent).toContain(MAC ? '⌘↵' : 'Ctrl+↵');

    // Typed but not committed (no change / blur yet), as when the pointer goes straight to Send.
    const input = await urlInput();
    input.focus();
    await fireEvent.input(input, { target: { value: 'https://api.x/users?page=3' } });
    await fireEvent.click(button);
    await waitFor(() => expect(order).toEqual(['saved https://api.x/users?page=3', 'send']));
    expect(callCount('request_send')).toBe(1);
    const tab = arg(lastCall('request_send'), 'tab_id');

    emitEvent(`response://${tab}`, 'Started');
    await waitFor(() => expect(button.textContent).toContain(tr('en', 'editor-cancel')));
    expect(button.textContent).toContain('Esc');
    await fireEvent.click(button);
    await waitFor(() => expect(callCount('request_cancel')).toBe(1));
    expect(arg(lastCall('request_cancel'), 'tab_id')).toBe(tab);
    expect(callCount('request_send')).toBe(1);
  });
});
