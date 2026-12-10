// Response viewer: badge/time/size, Pretty/Raw/Preview/Hex, headers + cookies,
// search, wrap/copy/save, paging for large bodies, cancel (AC-09.*, AC-10.e,
// AC-14.d, AC-17.e, AC-20.e).

import { fireEvent, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ID,
  arg,
  bootWorkspace,
  byTestId,
  callCount,
  contextMenu,
  clipboard,
  emitEvent,
  lastCall,
  one,
  openRequest,
  press,
  responseView,
  reveal,
  sendActive,
  showResponse,
  typeInto,
  userSettings,
} from './harness';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

beforeEach(() => {
  dialog.open.mockReset();
  dialog.save.mockReset();
});

const JSON_BODY = '{"users":[{"id": 1,"name":"a"},{"id":2,"name":"b"},{"id":  3,"name":"c"}]}';

/** 1.5 KB JSON body, 120 ms. */
function jsonView(patch: Record<string, unknown> = {}) {
  return responseView({
    bodyText: JSON_BODY,
    size: { headers: 120, wire: 1536, body: 1536 },
    body: { len: 1536, mime: 'application/json', is_text: true, wire_len: null },
    timing: { dns: 0, connect: 0, tls: 0, ttfb: 100000, download: 20000, total: 120000 },
    headers: [
      ['Content-Type', 'application/json'],
      ['Set-Cookie', 'sid=1; Path=/; HttpOnly'],
      ['Set-Cookie', 'theme=dark'],
    ],
    cookies: [
      { name: 'sid', value: '1', domain: null, path: '/', expires: null, max_age: null, secure: false, http_only: true, same_site: null },
      { name: 'theme', value: 'dark', domain: null, path: null, expires: null, max_age: null, secure: false, http_only: false, same_site: null },
    ],
    ...patch,
  });
}

async function viewer(patch: Record<string, unknown> = {}, world: Record<string, unknown> = {}) {
  await bootWorkspace({ responseBody: JSON_BODY, ...world });
  return showResponse(ID.list, jsonView(patch));
}

/** Picks `mode` in the "View as" pop-up. */
async function viewAs(mode: string) {
  await fireEvent.change(await screen.findByTestId('resp-view'), { target: { value: mode } });
}

describe('response viewer', () => {
  it('ac09_a_badge_time_size_en', async () => {
    await viewer();
    const badge = await screen.findByTestId('status-badge');
    expect(badge.classList.contains('ok')).toBe(true);
    expect(badge.textContent?.trim()).toBe('200 OK');
    expect((await screen.findByTestId('resp-time')).textContent?.trim()).toBe('120 ms');
    expect((await screen.findByTestId('resp-size')).textContent?.trim()).toBe('1.5 KB');
  });

  it('ac09_a_size_vi_uses_decimal_comma', async () => {
    await viewer({}, { settings: userSettings({ language: 'vi' }) });
    await waitFor(async () => expect((await screen.findByTestId('resp-size')).textContent?.trim()).toBe('1,5 KB'));
  });

  it('ac17_e_intl_formatting_follows_language', async () => {
    await viewer({}, { settings: userSettings({ language: 'vi' }) });
    await waitFor(async () => expect((await screen.findByTestId('resp-size')).textContent?.trim()).toBe('1,5 KB'));
    expect((await screen.findByTestId('resp-time')).textContent?.trim()).toBe('120 ms');
  });

  it('ac09_b_pretty_tree_with_line_numbers_raw_is_original', async () => {
    await viewer();
    await viewAs('pretty');
    await waitFor(() => {
      const text = document.body.textContent ?? '';
      expect(text).toContain('users');
      expect(text).toContain('"name"');
    });
    await viewAs('raw');
    await waitFor(() => {
      const text = (document.body.textContent ?? '').replace(/\s+/g, ' ');
      expect(text).toContain('{"users":[{"id": 1,"name":"a"}');
    });
  });

  it('ac09_c_headers_list_both_set_cookie_lines', async () => {
    await viewer();
    await reveal('resp-headers-row');
    const setCookie = byTestId('resp-headers-row').filter((r) => /set-cookie/i.test(r.textContent ?? ''));
    expect(setCookie.length).toBe(2);
  });

  it('ac09_d_cookies_tab_lists_parsed_cookie', async () => {
    await viewer();
    await reveal('cookie-row');
    const sid = byTestId('cookie-row').find((r) => (r.textContent ?? '').includes('sid'));
    expect(sid).toBeTruthy();
    expect(sid!.textContent).toContain('1');
    expect(sid!.textContent).toContain('/');
  });

  it('ac09_e_regex_search_highlights_matches', async () => {
    await viewer();
    // Mod+F first: `reveal` would click through the response sections and leave the body view.
    press('f', { mod: true });
    const input = await screen.findByTestId('resp-search');
    const regex = await screen.findByTestId('resp-search-regex');
    if (!(regex as HTMLInputElement).checked && regex.getAttribute('aria-checked') !== 'true') {
      await fireEvent.click(regex);
    }
    await typeInto(input, '"id":\\s*\\d+');
    await fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(byTestId('search-hit').length).toBe(3));
  });

  it('ac09_e_mod_f_opens_search', async () => {
    await viewer();
    press('f', { mod: true });
    await waitFor(() => expect(one('resp-search')).not.toBeNull());
  });

  it('ac09_f_wrap_copy_save', async () => {
    await viewer();
    // Wrapping is in the body's context menu (the bar has no wrap button).
    expect(one('resp-wrap')).toBeNull();
    const wrapped = () => one('response-body')?.hasAttribute('data-wrap') === true;
    const before = wrapped();
    await contextMenu(await reveal('response-body'), 'viewer-wrap');
    await waitFor(() => expect(wrapped()).toBe(!before));

    await fireEvent.click(await screen.findByTestId('resp-copy'));
    await waitFor(() => expect(clipboard.writeText).toHaveBeenCalled());
    expect(String(clipboard.writeText.mock.calls.at(-1)?.[0])).toContain('"id": 1');

    dialog.save.mockResolvedValue('/tmp/out.json');
    await fireEvent.click(await screen.findByTestId('resp-save'));
    await waitFor(() => expect(callCount('response_save')).toBe(1));
    expect(lastCall('response_save')).toMatchObject({ path: '/tmp/out.json' });
  });

  it('ac09_g_preview_html_sandboxed', async () => {
    await viewer({ body: { len: 20, mime: 'text/html', is_text: true, wire_len: null }, headers: [['Content-Type', 'text/html']] }, { responseBody: '<h1>hi</h1>' });
    await viewAs('preview');
    const frame = (await screen.findByTestId('preview-frame')) as HTMLIFrameElement;
    expect(frame.tagName).toBe('IFRAME');
    expect(frame.hasAttribute('sandbox')).toBe(true);
    expect(frame.getAttribute('sandbox') ?? '').not.toContain('allow-scripts');
  });

  it('ac09_g_preview_image_uses_blob_url', async () => {
    await viewer({ body: { len: 6, mime: 'image/png', is_text: false, wire_len: null }, headers: [['Content-Type', 'image/png']] });
    await viewAs('preview');
    const img = (await screen.findByTestId('preview-img')) as HTMLImageElement;
    expect(img.tagName).toBe('IMG');
    expect(img.getAttribute('src')).toMatch(/^blob:/);
  });

  it('ac09_g_octet_stream_shows_hex', async () => {
    await viewer(
      { body: { len: 6, mime: 'application/octet-stream', is_text: false, wire_len: null }, headers: [['Content-Type', 'application/octet-stream']] },
      { handlers: { response_bytes: () => btoa('\x89PNG\r\n') } },
    );
    expect(((await screen.findByTestId('resp-view')) as HTMLSelectElement).value).toBe('hex');
    await waitFor(() => expect(lastCall('response_bytes')).toBeTruthy());
    await waitFor(() => expect((document.body.textContent ?? '').toLowerCase()).toMatch(/89\s?50\s?4e\s?47/));
  });

  it('ac09_h_status_classes_and_empty_body', async () => {
    await viewer({ status: 404, reason: 'Not Found' });
    expect((await screen.findByTestId('status-badge')).classList.contains('warn')).toBe(true);

    await viewer({ status: 302, reason: 'Found' });
    expect((await screen.findByTestId('status-badge')).classList.contains('ok')).toBe(true);

    await viewer({ body: { len: 0, mime: null, is_text: true, wire_len: null }, size: { headers: 10, wire: 0, body: 0 } }, { responseBody: '' });
    await screen.findByTestId('resp-body-empty');
  });

  it('ac10_e_million_lines_render_under_200_rows', async () => {
    const huge = 60 * 1024 * 1024;
    await bootWorkspace({
      handlers: {
        response_text: (a: any) => ({
          start: a.start,
          lines: Array.from({ length: Math.min(a.count, 1000) }, (_, i) => `line ${a.start + i}`),
          total_lines: 1_000_000,
        }),
      },
    });
    await showResponse(ID.list, jsonView({ body: { len: huge, mime: 'application/json', is_text: true, wire_len: null }, size: { headers: 1, wire: huge, body: huge } }));
    await screen.findByTestId('resp-paged');
    await waitFor(() => expect(byTestId('virtual-row').length).toBeGreaterThan(0));
    expect(byTestId('virtual-row').length).toBeLessThan(200);
    for (const c of [lastCall('response_text')]) expect(Number(c.count)).toBeLessThanOrEqual(1000);
  });

  it('ac20_e_body_over_display_limit_is_paged', async () => {
    const size = 1.5 * 1024 * 1024;
    await bootWorkspace({ settings: userSettings({ display_limit_bytes: 1048576 }) });
    await showResponse(ID.list, jsonView({ body: { len: size, mime: 'application/json', is_text: true, wire_len: null }, size: { headers: 1, wire: size, body: size } }));
    const paged = await screen.findByTestId('resp-paged');
    expect(paged.querySelector('.cm-editor')).toBeNull();
    await waitFor(() => expect(byTestId('virtual-row').length).toBeGreaterThan(0));
  });

  it('ac14_d_escape_cancels_send_and_shows_cancelled', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    const tab = await sendActive();
    emitEvent(`response://${tab}`, 'Started');
    press('Escape');
    await waitFor(() => expect(callCount('request_cancel')).toBe(1));
    expect(arg(lastCall('request_cancel'), 'tab_id')).toBe(tab);
    emitEvent(`response://${tab}`, 'Cancelled');
    await screen.findByTestId('resp-cancelled');
    expect(byTestId('error-card').length).toBe(0);
  });
});
