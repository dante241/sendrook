// What was sent and what went wrong without blocking (AC-11.d, AC-06.e): every Sent header row names
// its origin from `view.sent.headers[i].origin` (frozen at send time, duplicates kept in wire order),
// and template warnings of a response that was still sent show translated in the response area.

import { waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import {
  ID,
  bootWorkspace,
  byTestId,
  callCount,
  defaultRequests,
  emitEvent,
  one,
  request,
  reveal,
  showResponse,
  tr,
  treeOf,
  type Json,
} from '../harness';
import { settle, trCode } from '../m2/helpers';
import { AUTH, USERS, lang, origin, sentHeader, viewWithSent, warning } from './helpers';

const HEADERS = [
  sentHeader('Host', 'api.x', origin('auto')),
  sentHeader('X-Team', 'core', USERS),
  sentHeader('Authorization', 'Bearer a', AUTH),
  sentHeader('X-Dup', '1', origin('request')),
  sentHeader('X-Dup', '2', origin('request')),
  sentHeader('User-Agent', 'sendrook/0.1.0', origin('auto')),
];

function expectedOrigins(language: 'en' | 'vi'): string[] {
  return [
    tr(language, 'sent-origin-auto'),
    tr(language, 'sent-origin-collection', { name: 'Users' }),
    tr(language, 'sent-origin-folder', { name: 'Xác thực' }),
    tr(language, 'sent-origin-request'),
    tr(language, 'sent-origin-request'),
    tr(language, 'sent-origin-auto'),
  ];
}

async function sentRows(patch: Json = {}): Promise<HTMLElement[]> {
  await bootWorkspace(patch);
  await showResponse(ID.login, viewWithSent(HEADERS));
  await reveal('sent-url');
  return waitFor(() => {
    const rows = byTestId('sent-header-row');
    if (rows.length !== HEADERS.length) throw new Error(`${rows.length} sent rows`);
    return rows;
  });
}

function origins(rows: HTMLElement[]): string[] {
  return rows.map((r) => (one('sent-header-origin', r)?.textContent ?? '').trim());
}

describe('AC-11.d Sent header origins', () => {
  it('AC-11.d each sent-header-row has a sent-header-origin cell from view.sent.headers[i].origin, duplicates in wire order', async () => {
    const rows = await sentRows();
    expect(rows.map((r) => r.textContent ?? '').map((t) => HEADERS.findIndex((h) => t.includes(h.name) && t.includes(h.value)))).toEqual([
      0, 1, 2, 3, 4, 5,
    ]);
    expect(origins(rows)).toEqual(expectedOrigins('en'));
    expect(origins(rows)[1]).toBe('Collection: Users');
  });

  it('AC-11.d origin labels follow vi', async () => {
    const rows = await sentRows(lang('vi'));
    expect(origins(rows)).toEqual(expectedOrigins('vi'));
  });

  it('AC-11.d renaming the collection after sending does not change the labels', async () => {
    const rows = await sentRows();
    const tree = treeOf(defaultRequests());
    tree.nodes[0].name = 'Customers';
    await emitEvent('workspace://changed', { tree, changed: [ID.users], removed: [], conflicts: [] });
    await settle(50);
    const now = byTestId('sent-header-row');
    expect(now).toHaveLength(rows.length);
    expect(origins(now)).toEqual(expectedOrigins('en'));
  });
});

describe('AC-06.e template warnings in the response', () => {
  const ARGS = { name: 'nope', field: 'url' };

  async function sendWithUndefined(patch: Json = {}, warnings: Json[] = [warning('template.undefined', ARGS)]) {
    const requests = { ...defaultRequests(), [ID.list]: request(ID.list, 'List users', 'GET', 'https://api.x/{{nope}}') };
    await bootWorkspace({ requests, ...patch });
    await showResponse(ID.list, viewWithSent([sentHeader('Host', 'api.x', origin('auto'))], { warnings }));
    expect(callCount('request_send')).toBe(1);
    expect(one('prompt-dialog')).toBeNull();
  }

  it('AC-06.e an undefined variable does not block sending; warnings show via tCode (en)', async () => {
    await sendWithUndefined();
    expect(one('status-badge')).not.toBeNull();
    const block = await reveal('response-warnings');
    expect(block.textContent).toContain(tr('en', 'viewer-warnings'));
    const items = byTestId('response-warning', block);
    expect(items).toHaveLength(1);
    expect(items[0].dataset.code).toBe('template.undefined');
    expect((items[0].textContent ?? '').trim()).toContain(trCode('en', 'template.undefined', ARGS));
  });

  it('AC-06.e warnings show via tCode (vi)', async () => {
    await sendWithUndefined(lang('vi'));
    const block = await reveal('response-warnings');
    expect(block.textContent).toContain(tr('vi', 'viewer-warnings'));
    const item = byTestId('response-warning', block)[0];
    expect((item.textContent ?? '').trim()).toContain(trCode('vi', 'template.undefined', ARGS));
  });

  it('AC-06.e no response-warnings block without warnings', async () => {
    await sendWithUndefined({}, []);
    await settle(50);
    expect(one('response-warnings')).toBeNull();
  });
});
