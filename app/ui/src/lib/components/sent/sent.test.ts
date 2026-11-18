import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import type { ResponseView_Serialize, SentHeader_Serialize, Timing } from '../../bindings';
import { setLang, t } from '../../i18n';
// Mounted the way the response viewer mounts this region: `<SentPanel {view} />`.
import SentPanel from './SentPanel.svelte';

const FINAL_URL = 'https://localhost:8443/final?page=2&q=r%C3%A9sum%C3%A9';
const URL1 = 'https://localhost:8443/start?x=1';
const NOT_AFTER = Date.UTC(2027, 2, 15, 12) / 1000;
const PHASES = ['dns', 'connect', 'tls', 'ttfb', 'download'] as const;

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

const PLAIN_TIMING: Timing = { dns: 0, connect: 0, tls: 0, ttfb: 5_000, download: 2_000, total: 7_000 };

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

const barSel = (phase: string) => `[data-testid="waterfall-bar"][data-phase="${phase}"]`;

type Size = { n: number; unit: string };

/** Size of the bar from its inline style: `inline-size`, `width` or `flex-basis`, in `%` or `px`. */
function width(bar: HTMLElement): Size {
  const style = bar.getAttribute('style') ?? '';
  const m = /(?:^|[;\s])(?:inline-size|width|flex-basis)\s*:\s*(-?[\d.]+)(%|px)?/.exec(style);
  expect(m, `bar style: ${style}`).not.toBeNull();
  return { n: Number(m![1]), unit: m![2] ?? 'px' };
}

async function widths(): Promise<Record<string, Size>> {
  const out: Record<string, Size> = {};
  for (const phase of PHASES) out[phase] = width(await reveal(barSel(phase)));
  return out;
}

/** Does `text` show 15 March 2027 in some form of `language` (numeric or with a month name)? */
function showsExpiry(text: string, language: string): boolean {
  if (!text.includes('2027')) return false;
  const rest = text.replace('2027', ' ');
  if (!/(^|\D)15(\D|$)/.test(rest)) return false;
  const date = new Date(NOT_AFTER * 1000);
  const names = (['long', 'short'] as const).map((month) =>
    new Intl.DateTimeFormat(language, { month }).format(date).toLowerCase(),
  );
  return /(^|\D)0?3(\D|$)/.test(rest) || names.some((name) => rest.toLowerCase().includes(name));
}

afterEach(() => {
  cleanup();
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

  it('shows the redirect chain as status and URL of each hop', async () => {
    render(SentPanel, { view: view() });
    await reveal('[data-testid="redirect-row"]');
    const rows = [...document.querySelectorAll<HTMLElement>('[data-testid="redirect-row"]')];
    expect(rows).toHaveLength(1);
    expect(rows[0].textContent).toContain('302');
    expect(rows[0].textContent).toContain(URL1);
  });
});

describe('TLS section', () => {
  it('shows version, cipher, subject, issuer and an expiry date written per language', async () => {
    const expiry: Record<string, string> = {};
    for (const language of ['en', 'vi']) {
      cleanup();
      setLang(language);
      render(SentPanel, { view: view() });
      expect((await reveal('[data-testid="tls-version"]')).textContent).toContain('TLSv1.3');
      expect((await reveal('[data-testid="tls-cipher"]')).textContent).toContain('TLS13_AES_256_GCM_SHA384');
      expect((await reveal('[data-testid="cert-subject"]')).textContent).toContain('localhost');
      expect((await reveal('[data-testid="cert-issuer"]')).textContent).toContain('CN=rcgen self signed cert');
      const notAfter = (await reveal('[data-testid="cert-not-after"]')).textContent ?? '';
      expect(showsExpiry(notAfter, language), `${language}: "${notAfter}"`).toBe(true);
      expect(notAfter).not.toContain(String(NOT_AFTER));
      expiry[language] = notAfter;
    }
    expect(expiry.vi).not.toBe(expiry.en);
  });

  it('is shown for a TLS response and not rendered when tls is null', async () => {
    render(SentPanel, { view: view() });
    await reveal('[data-testid="tls-section"]');
    cleanup();

    render(SentPanel, { view: view({ tls: null, timing: PLAIN_TIMING }) });
    await reveal('[data-testid="sent-url"]');
    await reveal(barSel('ttfb'));
    expect(document.querySelector('[data-testid="tls-section"]')).toBeNull();
  });
});

describe('timing waterfall', () => {
  it('sizes each phase bar in proportion to its duration, within the total', async () => {
    const v = view();
    render(SentPanel, { view: v });
    const w = await widths();
    const units = new Set(PHASES.map((phase) => w[phase].unit));
    expect(units.size).toBe(1);
    const scale = w.download.n / v.timing!.download;
    expect(scale).toBeGreaterThan(0);
    const tolerance = Math.max(1, w.download.n * 0.02);
    for (const phase of PHASES) {
      expect(Math.abs(w[phase].n - v.timing![phase] * scale), phase).toBeLessThanOrEqual(tolerance);
    }
    if (units.has('%')) {
      const sum = PHASES.reduce((acc, phase) => acc + w[phase].n, 0);
      expect(sum).toBeLessThanOrEqual(100 + 1e-6);
    }
  });

  it('draws zero-width bars for phases that took no time, with no NaN anywhere', async () => {
    const { container } = render(SentPanel, { view: view({ tls: null, timing: PLAIN_TIMING }) });
    const w = await widths();
    expect(w.dns.n).toBe(0);
    expect(w.connect.n).toBe(0);
    expect(w.tls.n).toBe(0);
    expect(w.ttfb.n).toBeGreaterThan(0);
    expect(w.download.n).toBeGreaterThan(0);
    expect(container.innerHTML).not.toContain('NaN');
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
    expect(origins(all)[0]).toBe('Automatic');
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
