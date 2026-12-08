// Secret values in the GUI after a send (AC-04.e): the Sent tab shows the real wire request the engine
// answered (values of secret variables included), held in memory only, never in web storage. The
// masking of console, previews, DTOs and errors is the engine's (cargo tests).

import { waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { ID, byTestId, reveal, showResponse } from '../harness';
import { sentHeader, viewWithSent } from '../m3/helpers';
import { bootM3b, webStorage } from './helpers';

const SECRET = 's3cr3tvalue';

async function sentRows(): Promise<HTMLElement[]> {
  await bootM3b();
  const headers = [sentHeader('X-Custom', SECRET, { kind: 'request', id: null, name: null })];
  await showResponse(
    ID.login,
    viewWithSent(headers, { sent: { method: 'GET', url: `https://api.x/users?q=${SECRET}`, version: 'HTTP/1.1', headers, body_size: 0 } }),
  );
  await reveal('sent-url');
  return waitFor(() => {
    const rows = byTestId('sent-header-row');
    if (rows.length !== 1) throw new Error(`${rows.length} sent rows`);
    return rows;
  });
}

describe('AC-04.e Sent tab shows the real wire', () => {
  it('ac04_e_sent_tab_shows_secret_value_sent', async () => {
    const [row] = await sentRows();
    const cells = Array.from(row.querySelectorAll('th, td')).map((c) => (c.textContent ?? '').trim());
    expect(cells.slice(0, 2)).toEqual(['X-Custom', SECRET]);
    expect(byTestId('sent-url')[0].textContent).toContain(`q=${SECRET}`);
  });

  it('ac04_e_sent_wire_kept_in_memory_only', async () => {
    await sentRows();
    expect(webStorage()).not.toContain(SECRET);
  });
});
