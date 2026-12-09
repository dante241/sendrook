// "Sent" tab (final URL and headers) and "Timeline" tab (redirect chain, TLS card, proportional
// waterfall), each reached through the response section tabs (AC-11.*).

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { ID, bootWorkspace, byTestId, one, responseView, reveal, showResponse, timing } from './harness';

const NOT_AFTER = 1893456000; // 2030-01-01T00:00:00Z

function tlsInfo() {
  return {
    version: 'TLSv1.3',
    cipher: 'TLS13_AES_128_GCM_SHA256',
    alpn: 'http/1.1',
    peer_certs: [
      {
        subject: 'CN=localhost',
        issuer: 'CN=Sendrook Test CA',
        not_before: 1700000000,
        not_after: NOT_AFTER,
        serial_hex: '01',
        sans: ['localhost'],
        sha256_hex: 'ab',
      },
    ],
  };
}

function sentView(patch: Record<string, unknown> = {}) {
  return responseView({
    url: 'https://localhost:8443/final?x=1',
    redirects: [{ url: 'https://localhost:8443/start', status: 302 }],
    tls: tlsInfo(),
    sent: {
      method: 'POST',
      url: 'https://localhost:8443/final?x=1',
      version: 'HTTP/1.1',
      // M3 `SentHeader`s: each wire header carries its origin (AC-11.d).
      headers: [
        { name: 'Host', value: 'localhost:8443', origin: { kind: 'auto', id: null, name: null } },
        { name: 'User-Agent', value: 'sendrook/0.1.0', origin: { kind: 'auto', id: null, name: null } },
        { name: 'Content-Length', value: '5', origin: { kind: 'auto', id: null, name: null } },
      ],
      body_size: 5,
    },
    ...patch,
  });
}

async function sent(patch: Record<string, unknown> = {}) {
  await bootWorkspace();
  await showResponse(ID.list, sentView(patch));
  await reveal('sent-url');
}

function widthOf(phase: string): number {
  const bar = byTestId('waterfall-bar').find((b) => b.dataset.phase === phase);
  if (!bar) throw new Error(`waterfall-bar ${phase} missing`);
  const style = bar.getAttribute('style') ?? '';
  const m = style.match(/inline-size:\s*([\d.]+)%/);
  if (!m) throw new Error(`no inline-size in "${style}"`);
  return Number(m[1]);
}

describe('sent tab', () => {
  it('ac11_a_final_url_and_all_sent_headers', async () => {
    await sent();
    expect(one('sent-url')!.textContent).toContain('https://localhost:8443/final?x=1');
    const rows = byTestId('sent-header-row').map((r) => r.textContent ?? '');
    expect(rows.length).toBe(3);
    for (const name of ['Host', 'User-Agent', 'Content-Length']) {
      expect(rows.some((r) => r.includes(name))).toBe(true);
    }
  });

  it('ac11_b_redirect_chain', async () => {
    await sent();
    await reveal('redirect-row');
    const rows = byTestId('redirect-row');
    expect(rows.length).toBe(1);
    expect(rows[0].textContent).toContain('302');
    expect(rows[0].textContent).toContain('https://localhost:8443/start');
  });

  it('ac11_c_tls_details_with_localized_date', async () => {
    await sent();
    await reveal('tls-section');
    expect(one('tls-version')!.textContent).toContain('TLSv1.3');
    expect(one('tls-cipher')!.textContent?.trim()).not.toBe('');
    expect(one('cert-subject')!.textContent).toContain('localhost');
    expect(one('cert-issuer')!.textContent).toContain('Sendrook Test CA');
    const notAfter = one('cert-not-after')!.textContent ?? '';
    expect(notAfter).toContain('2030');
    expect(notAfter).not.toContain(String(NOT_AFTER));
  });

  it('ac11_d_waterfall_proportional', async () => {
    await sent({ timing: timing({ dns: 1000, connect: 2000, tls: 3000, ttfb: 4000, download: 10000, total: 20000 }) });
    await reveal('waterfall-bar');
    const w = Object.fromEntries(['dns', 'connect', 'tls', 'ttfb', 'download'].map((p) => [p, widthOf(p)]));
    expect(w.dns).toBeCloseTo(5, 0);
    expect(w.connect).toBeCloseTo(10, 0);
    expect(w.tls).toBeCloseTo(15, 0);
    expect(w.ttfb).toBeCloseTo(20, 0);
    expect(w.download).toBeCloseTo(50, 0);
    expect(Object.values(w).reduce((a, b) => a + b, 0)).toBeLessThanOrEqual(100.0001);
  });

  it('ac11_e_plain_http_hides_tls', async () => {
    await sent({ tls: null });
    await waitFor(() => expect(one('sent-url')).not.toBeNull());
    expect(one('tls-section')).toBeNull();
  });

  it('ac11_f_zero_phases_zero_width_no_nan', async () => {
    await sent({ tls: null, timing: timing({ dns: 0, connect: 0, tls: 0, ttfb: 0, download: 0, total: 0 }) });
    await reveal('waterfall-bar');
    for (const p of ['dns', 'connect', 'tls']) expect(widthOf(p)).toBe(0);
    expect(document.body.innerHTML).not.toContain('NaN');
  });
});

describe('timeline tab', () => {
  it('is a response tab of its own that shows the timeline panel, not the sent request', async () => {
    await sent();
    expect(one('timeline-panel')).toBeNull();
    const tab = one('resp-tab-timeline');
    expect(tab).not.toBeNull();
    await fireEvent.click(tab!);
    const panel = await waitFor(() => one('timeline-panel') ?? Promise.reject(new Error('no timeline-panel')));
    expect(byTestId('waterfall-bar', panel)).toHaveLength(5);
    expect(one('tls-section', panel)).not.toBeNull();
    expect(one('sent-panel')).toBeNull();
  });
});
