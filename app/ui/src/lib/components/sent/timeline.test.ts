import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import type { ResponseView_Serialize, SentHeader_Serialize, Timing } from '../../bindings';
import { setLang, t } from '../../i18n';
// Mounted the way the response viewer mounts the Timeline tab: `<TimelinePanel response={view} />`.
import TimelinePanel from './TimelinePanel.svelte';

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

describe('timeline panel', () => {
  it('is its own panel with no sent request in it', async () => {
    render(TimelinePanel, { response: view() });
    expect(document.querySelector('[data-testid="timeline-panel"]')).not.toBeNull();
    expect(document.querySelector('[data-testid="sent-url"]')).toBeNull();
    expect(document.querySelector('[data-testid="sent-header-row"]')).toBeNull();
  });

  it('labels each phase and the total with its duration in ms', async () => {
    render(TimelinePanel, { response: view() });
    const text = document.querySelector('[data-testid="timeline-panel"]')!.textContent ?? '';
    for (const phase of PHASES) expect(text, phase).toContain(t(`sent-phase-${phase}`));
    expect(text).toContain(t('sent-phase-total'));
    expect(text).toContain('200 ms');
    expect(text).toContain('100 ms');
  });

  it('puts TLS, certificate, redirects and the connection as rows of one card', async () => {
    render(TimelinePanel, { response: view() });
    const card = document.querySelector<HTMLElement>('[data-testid="timeline-details"]')!;
    expect(card.classList.contains('box')).toBe(true);
    const rows = [...card.querySelectorAll<HTMLElement>(':scope > .frow')];
    expect(rows.map((r) => r.querySelector('.l')?.textContent?.trim())).toEqual([
      t('sent-tls'),
      t('sent-certificate'),
      t('sent-issuer-expires'),
      t('sent-redirects'),
      t('sent-connection'),
    ]);
    expect(rows[0].textContent).toContain('TLSv1.3 · TLS13_AES_256_GCM_SHA384');
    expect(rows[4].querySelector('[data-testid="connection-version"]')?.textContent).toBe('HTTP/1.1');
  });

  it('shows the redirect chain as status and URL of each hop, ending at the final URL', async () => {
    render(TimelinePanel, { response: view() });
    await reveal('[data-testid="redirect-row"]');
    const rows = [...document.querySelectorAll<HTMLElement>('[data-testid="redirect-row"]')];
    expect(rows).toHaveLength(1);
    expect(rows[0].textContent).toContain('302');
    expect(rows[0].textContent).toContain(URL1);
    expect(rows[0].closest('ol')!.lastElementChild!.textContent).toBe(FINAL_URL);
  });

  it('a plain response without redirects has no card, and one without timing says so', async () => {
    render(TimelinePanel, { response: view({ tls: null, redirects: [], timing: PLAIN_TIMING }) });
    expect(document.querySelectorAll('[data-testid="waterfall-bar"]')).toHaveLength(PHASES.length);
    expect(document.querySelector('[data-testid="timeline-details"]')).toBeNull();
    cleanup();

    render(TimelinePanel, { response: view({ tls: null, redirects: [], timing: null }) });
    expect(document.querySelector('[data-testid="waterfall-bar"]')).toBeNull();
    expect(document.querySelector('[data-testid="timeline-panel"] .empty')?.textContent).toContain(t('sent-timeline-empty'));
  });
});

describe('TLS section', () => {
  it('shows version, cipher, subject, issuer and an expiry date written per language', async () => {
    const expiry: Record<string, string> = {};
    for (const language of ['en', 'vi']) {
      cleanup();
      setLang(language);
      render(TimelinePanel, { response: view() });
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
    render(TimelinePanel, { response: view() });
    await reveal('[data-testid="tls-section"]');
    cleanup();

    render(TimelinePanel, { response: view({ tls: null, timing: PLAIN_TIMING }) });
    await reveal(barSel('ttfb'));
    expect(document.querySelector('[data-testid="tls-section"]')).toBeNull();
  });
});

describe('timing waterfall', () => {
  it('sizes each phase bar in proportion to its duration, within the total', async () => {
    const v = view();
    render(TimelinePanel, { response: v });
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
    const { container } = render(TimelinePanel, { response: view({ tls: null, timing: PLAIN_TIMING }) });
    const w = await widths();
    expect(w.dns.n).toBe(0);
    expect(w.connect.n).toBe(0);
    expect(w.tls.n).toBe(0);
    expect(w.ttfb.n).toBeGreaterThan(0);
    expect(w.download.n).toBeGreaterThan(0);
    expect(container.innerHTML).not.toContain('NaN');
  });
});
