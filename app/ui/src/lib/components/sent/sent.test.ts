import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ResponseView_Serialize, SentHeader_Serialize } from '../../bindings';
import { setLang, t } from '../../i18n';
// Mounted the way the response viewer mounts this region: `<SentPanel {view} />`.
import SentPanel from './SentPanel.svelte';

vi.mock('../../commands', () => ({ executeCommand: vi.fn() }));
const { executeCommand } = await import('../../commands');

const FINAL_URL = 'https://localhost:8443/final?page=2&q=r%C3%A9sum%C3%A9';
const URL1 = 'https://localhost:8443/start?x=1';
const NOT_AFTER = Date.UTC(2027, 2, 15, 12) / 1000;

const AUTO = { kind: 'auto', id: null, name: null } as const;
const SENT_HEADERS: SentHeader_Serialize[] = [
  { name: 'Host', value: 'localhost:8443', origin: AUTO },
  { name: 'User-Agent', value: 'sendrook/0.1.0', origin: AUTO },
  { name: 'Accept', value: '*/*', origin: AUTO },
  { name: 'Content-Type', value: 'application/json', origin: AUTO },
  { name: 'Content-Length', value: '13', origin: AUTO },
];

function view(over: Partial<ResponseView_Serialize> = {}): ResponseView_Serialize {
  return {
    snapshot_id: '01HXSENTS00000000000000S1',
    previous_snapshot_id: null,
    history_id: null,
    source: { type: 'live' },
    status: 200,
    reason: 'OK',
    version: 'HTTP/1.1',
    url: FINAL_URL,
    headers: [['content-type', 'text/plain']],
    cookies: [],
    size: { headers: 40, wire: 2, body: 2 },
    timing: { dns: 10_000, connect: 20_000, tls: 30_000, ttfb: 40_000, download: 100_000, total: 200_000 },
    redirects: [{ status: 302, url: URL1 }],
    tls: {
      version: 'TLSv1.3',
      cipher: 'TLS13_AES_256_GCM_SHA384',
      alpn: null,
      peer_certs: [
        {
          subject: 'CN=localhost',
          issuer: 'CN=rcgen self signed cert',
          not_before: Date.UTC(2025, 0, 1) / 1000,
          not_after: NOT_AFTER,
          serial_hex: '01',
          sans: ['localhost'],
          sha256_hex: 'ab'.repeat(32),
        },
      ],
    },
    sent: { method: 'POST', url: FINAL_URL, version: 'HTTP/1.1', headers: SENT_HEADERS, body_size: 13 },
    encoding: null,
    body: { len: 2, mime: 'text/plain', is_text: true, wire_len: null },
    warnings: [],
    ...over,
  };
}


/** Finds `selector`, clicking tabs/disclosures of the panel when it is not shown yet. */
async function reveal(selector: string): Promise<HTMLElement> {
  const find = () => document.querySelector<HTMLElement>(selector);
  try {
    return await waitFor(() => find() ?? Promise.reject(new Error(`no ${selector}`)), { timeout: 500 });
  } catch {
    const toggles = [
      ...document.querySelectorAll<HTMLElement>('[role="tab"], [aria-controls], [aria-expanded="false"]'),
    ].filter((el) => !el.hasAttribute('data-testid'));
    for (const toggle of toggles) {
      if (!toggle.isConnected) continue;
      await fireEvent.click(toggle);
      try {
        return await waitFor(() => find() ?? Promise.reject(new Error(`no ${selector}`)), { timeout: 300 });
      } catch {
        // not behind this one
      }
    }
    throw new Error(`${selector} is not shown by the panel`);
  }
}

afterEach(() => {
  cleanup();
  vi.mocked(executeCommand).mockClear();
  setLang('en');
});

describe('AC-10.f auth and cookie jar origins', () => {
  it('ac10_f_auth_and_cookie_jar_en', async () => {
    expect(await origins()).toEqual(['Auth · Users', 'Cookie jar']);
  });

  it('ac10_f_auth_and_cookie_jar_vi', async () => {
    const vi = Object.values(viSent)[0] ?? '';
    expect(vi).toMatch(/^sent-origin-auth\s*=/m);
    expect(vi).toMatch(/^sent-origin-cookie-jar\s*=/m);
    setLang('vi');
    const shown = await origins();
    expect(shown).toEqual([t('sent-origin-auth', { name: 'Users' }), t('sent-origin-cookie-jar')]);
    expect(shown[0]).toContain('Users');
  });

  const viSent = import.meta.glob<string>('../../../../../../locales/vi/sent.ftl', { query: '?raw', import: 'default', eager: true });
  const WIRE: SentHeader_Serialize[] = [
    { name: 'Authorization', value: 'Basic dTpw', origin: { kind: 'auth', id: '01HXSENTC00000000000000C1', name: 'Users' } },
    { name: 'Cookie', value: 'sid=1', origin: { kind: 'cookie_jar', id: null, name: null } },
  ];

  /** Origin label of each sent header row for WIRE. */
  async function origins(): Promise<string[]> {
    render(SentPanel, { view: view({ sent: { method: 'GET', url: FINAL_URL, version: 'HTTP/1.1', headers: WIRE, body_size: 0 } }) });
    await reveal('[data-testid="sent-header-row"]');
    const rows = await waitFor(() => {
      const found = [...document.querySelectorAll<HTMLElement>('[data-testid="sent-header-row"]')];
      expect(found).toHaveLength(WIRE.length);
      return found;
    });
    return rows.map((r) => (r.querySelector('[data-testid="sent-header-origin"]')?.textContent ?? '').trim());
  }
});

describe('sent request', () => {
  it('shows the final URL with its query and every header that was sent', async () => {
    render(SentPanel, { view: view() });
    expect((await reveal('[data-testid="sent-url"]')).textContent).toContain(FINAL_URL);

    await reveal('[data-testid="sent-header-row"]');
    const rows = [...document.querySelectorAll<HTMLElement>('[data-testid="sent-header-row"]')].map(
      (row) => row.textContent ?? '',
    );
    for (const { name, value } of SENT_HEADERS) {
      expect(
        rows.some((text) => text.includes(name) && text.includes(value)),
        `${name}: ${value}`,
      ).toBe(true);
    }
  });

  it('lays the headers out as a Header · Value · Origin table', async () => {
    render(SentPanel, { view: view() });
    const table = document.querySelector<HTMLTableElement>('table.tbl[data-table]')!;
    expect([...table.querySelectorAll('thead th')].map((th) => th.textContent?.trim())).toEqual([
      'Header (as sent)',
      'Value',
      'Origin',
    ]);
    const first = table.querySelector<HTMLTableRowElement>('[data-testid="sent-header-row"]')!;
    expect([...first.cells].map((c) => c.textContent?.trim())).toEqual(['Host', 'localhost:8443', 'Auto']);
  });

  it('leaves the timing and TLS to the Timeline tab', () => {
    render(SentPanel, { view: view() });
    expect(document.querySelector('[data-testid="waterfall-bar"]')).toBeNull();
    expect(document.querySelector('[data-testid="tls-section"]')).toBeNull();
    expect(document.querySelector('[data-testid="redirect-row"]')).toBeNull();
  });
});

describe('sent actions', () => {
  it('Copy as cURL and Code Snippet run the request commands', async () => {
    render(SentPanel, { view: view() });
    const curl = document.querySelector<HTMLButtonElement>('[data-testid="sent-copy-curl"]')!;
    const snippet = document.querySelector<HTMLButtonElement>('[data-testid="sent-snippet"]')!;
    expect(curl.textContent?.trim()).toBe('Copy as cURL');
    expect(snippet.textContent?.trim()).toBe('Code snippet…');
    await fireEvent.click(curl);
    expect(executeCommand).toHaveBeenCalledWith('copy-curl');
    await fireEvent.click(snippet);
    expect(executeCommand).toHaveBeenLastCalledWith('request-code');
    expect(executeCommand).toHaveBeenCalledTimes(2);
  });
});

describe('selectable values', () => {
  it('the URL and every sent header row sit inside a selectable region', async () => {
    render(SentPanel, { view: view() });
    expect(document.querySelector('[data-testid="sent-panel"]')).not.toBeNull();
    const url = await reveal('[data-testid="sent-url"]');
    expect(url.closest('[data-selectable]')).not.toBeNull();

    await reveal('[data-testid="sent-header-row"]');
    const rows = [...document.querySelectorAll<HTMLElement>('[data-testid="sent-header-row"]')];
    expect(rows.length).toBeGreaterThan(0);
    for (const row of rows) expect(row.closest('[data-selectable]'), row.textContent ?? '').not.toBeNull();
  });
});

describe('AC-11.d header origins', () => {
  const USERS = { kind: 'collection', id: '01HXSENTC00000000000000C1', name: 'Users' } as const;
  const AUTH = { kind: 'folder', id: '01HXSENTF00000000000000F1', name: 'Xác thực' } as const;
  const OWN = { kind: 'request', id: null, name: null } as const;
  const WIRE: SentHeader_Serialize[] = [
    { name: 'Host', value: 'api.x', origin: AUTO },
    { name: 'X-Team', value: 'core', origin: USERS },
    { name: 'Authorization', value: 'Bearer a', origin: AUTH },
    { name: 'X-Dup', value: '1', origin: OWN },
    { name: 'X-Dup', value: '2', origin: OWN },
    { name: 'User-Agent', value: 'sendrook/0.1.0', origin: AUTO },
  ];

  /** The label each WIRE header must show in the current language. */
  const expected = () => [
    t('sent-origin-auto'),
    t('sent-origin-collection', { name: 'Users' }),
    t('sent-origin-folder', { name: 'Xác thực' }),
    t('sent-origin-request'),
    t('sent-origin-request'),
    t('sent-origin-auto'),
  ];

  async function rows(): Promise<HTMLElement[]> {
    render(SentPanel, { view: view({ sent: { method: 'GET', url: FINAL_URL, version: 'HTTP/1.1', headers: WIRE, body_size: 0 } }) });
    await reveal('[data-testid="sent-header-row"]');
    return waitFor(() => {
      const found = [...document.querySelectorAll<HTMLElement>('[data-testid="sent-header-row"]')];
      expect(found).toHaveLength(WIRE.length);
      return found;
    });
  }

  function origins(all: HTMLElement[]): string[] {
    return all.map((r) => {
      const cell = r.querySelector('[data-testid="sent-header-origin"]');
      expect(cell, r.textContent ?? '').not.toBeNull();
      return (cell!.textContent ?? '').trim();
    });
  }

  it('AC-11.d every sent-header-row has a sent-header-origin from sent.headers[i].origin, duplicates kept in wire order', async () => {
    const all = await rows();
    expect(all.map((r) => WIRE.findIndex((h) => (r.textContent ?? '').includes(`${h.value}`) && (r.textContent ?? '').includes(h.name)))).toEqual([
      0, 1, 2, 3, 4, 5,
    ]);
    expect(origins(all)).toEqual(expected());
    expect(origins(all)[1]).toBe('Collection: Users');
    expect(origins(all)[2]).toBe('Folder: Xác thực');
    expect(origins(all)[3]).toBe('Request');
    expect(origins(all)[0]).toBe('Auto');
  });

  it('AC-11.d origin labels follow vi and keep user names verbatim', async () => {
    setLang('vi');
    const all = await rows();
    const shown = origins(all);
    expect(shown).toEqual(expected());
    expect(shown[1]).toContain('Users');
    expect(shown[2]).toContain('Xác thực');
  });

  it('AC-11.d labels come from the sent view alone, so a later rename of the collection does not change them', async () => {
    // Nothing but the view knows these names: the panel has no workspace tree to look them up in.
    const all = await rows();
    expect(origins(all)[1]).toBe(t('sent-origin-collection', { name: 'Users' }));
    expect(origins(all)[1]).not.toContain(USERS.id);
  });
});
